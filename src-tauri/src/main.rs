//! LuxMorph: a file converter for Windows. Pictures, video, sound, PDF and Office documents into the
//! format you need, in a batch, offline. It lives in the tray; its window takes files dropped on it,
//! and the ring at the cursor converts files dragged with a key held (Ctrl by default).
//!
//! `LuxMorph.exe [files…]` opens the window (with the files); `LuxMorph.exe --autostart` (how Windows
//! starts it) goes straight to the tray. A second launch hands its files to the running copy.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod convert;
mod ffmpeg;
mod files;
mod formats;
mod hotkeys;
mod i18n;
mod office;
mod paths;
mod pdf;
mod ring;
mod settings;
mod tray;
mod update;
mod win;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::convert::{Converter, Recent};
use crate::hotkeys::Hotkeys;
use crate::settings::{Settings, Store};

/// The converter window.
pub const MAIN: &str = "main";
/// To the window: the settings changed elsewhere (the tray).
const EVENT_SETTINGS: &str = "luxmorph://settings";
/// To the window: files to add (the ring's «Open in LuxMorph», a second launch).
const EVENT_FILES: &str = "luxmorph://files";
/// To the window: show the settings.
const EVENT_SHOW_SETTINGS: &str = "luxmorph://show-settings";
/// The licences of what LuxMorph carries (PDFium and its parts, the fonts), made by build.rs.
const THIRD_PARTY: &str = include_str!(concat!(env!("OUT_DIR"), "/third-party.txt"));

/// Files waiting for the window to take them.
#[derive(Default)]
pub struct Pending(Mutex<Vec<String>>);

/// This start follows an update: the window opens on its settings (the new version shows there).
static UPDATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The release the last check found newer than this build (what «Update» installs).
#[derive(Default)]
pub struct Found(Mutex<Option<update::Release>>);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // started by an update: the old copy is exiting; it must be gone before the single-instance lock
    let updated = update::after_update_pid(&args);
    if let Some(pid) = updated {
        update::wait_exit(pid, std::time::Duration::from_secs(20));
    }
    let quiet = args.iter().any(|a| a == "--autostart" || a == "--tray");
    let given: Vec<String> = args.iter().filter(|a| !a.starts_with("--") && Path::new(a).is_file()).cloned().collect();
    let handoff = given.clone();
    let Some(instance) = win::single_instance(move || {
        if !handoff.is_empty() {
            let _ = std::fs::create_dir_all(paths::local_dir());
            let _ = std::fs::write(paths::handoff_file(), serde_json::to_string(&handoff).unwrap_or_default());
        }
    }) else {
        // the running copy opens its window (with the files)
        return;
    };
    let store = Store::load(paths::settings_file());
    i18n::set(i18n::Lang::resolve(&store.get().lang));
    let first_run = store.first_run;
    let converter = Arc::new(Converter::new(Some(paths::recent_file())));

    let app = tauri::Builder::default()
        .plugin(log_plugin())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(store)
        .manage(Hotkeys::default())
        .manage(converter)
        .manage(Pending::default())
        .manage(Found::default())
        .invoke_handler(tauri::generate_handler![
            app_view,
            app_quit,
            settings_set,
            settings_pick_folder,
            settings_keys_pause,
            ffmpeg_check,
            ffmpeg_install,
            ffmpeg_pick,
            files_pick,
            files_take,
            file_info,
            convert_formats,
            convert_run,
            convert_cancel,
            recent_list,
            recent_forget,
            reveal_path,
            open_path,
            licenses_open,
            apps_running,
            apps_pick,
            update_check,
            update_install,
            ring_state,
            ring_region,
            ring_log,
            ring_open,
        ])
        // the list's small pictures, made on a thread (never through the IPC as base64)
        .register_asynchronous_uri_scheme_protocol(files::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let query = request.uri().query().unwrap_or("").to_owned();
            std::thread::spawn(move || {
                let (path, side) = files::query(&query);
                let engine = app.state::<Arc<Converter>>().engine(&app.state::<Store>().get().ffmpeg);
                let png = if path.is_empty() { None } else { files::thumb(&path, side, &engine) };
                let resp = match png {
                    Some(bytes) => tauri::http::Response::builder().header("Content-Type", "image/png").header("Cache-Control", "max-age=600").body(bytes),
                    None => tauri::http::Response::builder().status(404).body(Vec::new()),
                };
                if let Ok(r) = resp {
                    responder.respond(r);
                }
            });
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                // the window closed while recording a key: the key must not stay off
                tauri::WindowEvent::Destroyed if window.label() == MAIN => {
                    let hotkeys = app.state::<Hotkeys>();
                    if hotkeys.is_paused() {
                        hotkeys.pause(app, false, &app.state::<Store>().get().key_open);
                    }
                }
                // back from a winget install or a folder: FFmpeg may be there now
                tauri::WindowEvent::Focused(true) if window.label() == MAIN => {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        let conv = app.state::<Arc<Converter>>();
                        let s = app.state::<Store>().get();
                        if !conv.engine(&s.ffmpeg).caps.ffmpeg() {
                            let e = conv.refresh(&s.ffmpeg);
                            if e.caps.ffmpeg() {
                                let _ = app.emit_to(MAIN, EVENT_SETTINGS, ());
                            }
                        }
                    });
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            log::info!("LuxMorph {} starting", handle.package_info().version);
            let store = handle.state::<Store>();
            if let Some(note) = &store.note {
                log::warn!("{note}");
            }
            if first_run {
                // the file appears with the defaults, so it is there to look at
                let _ = store.put(store.get());
            }
            let s = store.get();
            tray::create(&handle)?;
            handle.state::<Hotkeys>().apply(&handle, &s.key_open);
            if s.autostart
                && let Err(err) = win::set_autostart(true)
            {
                log::warn!("cannot refresh the autostart entry: {err}");
            }
            // FFmpeg, PDFium and Office looked up once, off the main thread
            let probe = handle.clone();
            std::thread::spawn(move || {
                let custom = probe.state::<Store>().get().ffmpeg;
                probe.state::<Arc<Converter>>().refresh(&custom);
            });
            ring::start(handle.clone());
            ring::configure(&handle, s.ring, &s.ring_key);
            apps::configure(&s);
            #[cfg(windows)]
            apps::start(handle.clone());
            if !apps::everywhere() {
                std::thread::spawn(apps::recheck);
            }
            let poked = handle.clone();
            instance.listen(move || {
                let files = take_handoff();
                let app = poked.clone();
                let _ = poked.run_on_main_thread(move || open_main(&app, files));
            });
            // an update's leftovers beside the exe (the old copy has exited by now)
            if let Ok(exe) = std::env::current_exe() {
                std::thread::spawn(move || update::sweep(&exe));
            }
            if updated.is_some() {
                log::info!("update: now {}", handle.package_info().version);
                UPDATED.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            if !quiet || !given.is_empty() || updated.is_some() {
                open_main(&handle, given.clone());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building LuxMorph");

    app.run(|_app, event| {
        // closing the window keeps LuxMorph in the tray; only «Quit» ends it (an explicit exit code)
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            api.prevent_exit();
        }
    });
}

/// `%APPDATA%\LuxMorph\logs\luxmorph.log`, 3 × 1 MB.
fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_log::{Builder, RotationStrategy, Target, TargetKind, TimezoneStrategy};
    Builder::new()
        .clear_targets()
        .targets([Target::new(TargetKind::Stdout), Target::new(TargetKind::Folder { path: paths::logs_dir(), file_name: Some("luxmorph".into()) })])
        .level(log::LevelFilter::Info)
        .max_file_size(1_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(3))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .build()
}

/// The files a second launch left, taken once.
fn take_handoff() -> Vec<String> {
    let path = paths::handoff_file();
    let files = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    files
}

/// Shows the converter window (made the first time; it shows itself once drawn), with `files` added.
pub fn open_main<R: Runtime>(app: &AppHandle<R>, files: Vec<String>) {
    if !files.is_empty() {
        if let Ok(mut p) = app.state::<Pending>().0.lock() {
            p.extend(files);
        }
        let _ = app.emit_to(MAIN, EVENT_FILES, ());
    }
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let page = if UPDATED.swap(false, std::sync::atomic::Ordering::SeqCst) { "index.html?tab=settings" } else { "index.html" };
    let built = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App(page.into()))
        .title("LuxMorph")
        .inner_size(1180.0, 720.0)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .shadow(true)
        .center()
        .visible(false)
        .build();
    match built {
        Ok(w) => square_corners(&w),
        Err(err) => log::warn!("cannot open the window: {err}"),
    }
}

/// The window on its settings.
pub fn open_settings<R: Runtime>(app: &AppHandle<R>) {
    open_main(app, Vec::new());
    let _ = app.emit_to(MAIN, EVENT_SHOW_SETTINGS, ());
}

/// Windows 11 rounds every window; LuxMorph's stays square, as the Lux hub.
fn square_corners<R: Runtime>(w: &WebviewWindow<R>) {
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        use windows::Win32::Graphics::Dwm::{DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute};
        let pref = DWMWCP_DONOTROUND;
        // SAFETY: our own live window; the value is a 4-byte enum as the attribute expects.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast(), size_of_val(&pref) as u32) };
    }
    #[cfg(not(windows))]
    let _ = w;
}

// ---------------------------------------------------------------- what the window shows

#[derive(Serialize)]
struct EngineView {
    ffmpeg: bool,
    ffmpeg_path: String,
    ffmpeg_version: String,
    ffprobe: bool,
    winget: bool,
    pdf: bool,
    office: Vec<&'static str>,
}

#[derive(Serialize)]
struct View {
    settings: Settings,
    /// The interface language now (`ru` | `en`), `auto` resolved.
    lang: &'static str,
    version: String,
    /// The output folder the way Explorer names it, and in full (empty when not chosen).
    out_label: String,
    out_path: String,
    /// The open key: None = not set, false = taken by another program.
    key_ok: Option<bool>,
    engine: EngineView,
    busy: bool,
}

fn view<R: Runtime>(app: &AppHandle<R>) -> View {
    let settings = app.state::<Store>().get();
    let conv = app.state::<Arc<Converter>>();
    let e = conv.engine(&settings.ffmpeg);
    let out = PathBuf::from(&settings.out_dir);
    View {
        lang: i18n::current().code(),
        version: app.package_info().version.to_string(),
        out_label: if settings.out_dir.is_empty() { String::new() } else { win::human_path(&out, &win::known_folders()) },
        out_path: settings.out_dir.clone(),
        key_ok: app.state::<Hotkeys>().status(),
        engine: EngineView {
            ffmpeg: e.caps.ffmpeg(),
            ffmpeg_path: e.tools.as_ref().map(|t| t.ffmpeg.to_string_lossy().into_owned()).unwrap_or_default(),
            ffmpeg_version: e.ffmpeg_version.clone(),
            ffprobe: e.tools.as_ref().is_some_and(|t| t.ffprobe.is_some()),
            winget: win::winget().is_some(),
            pdf: e.caps.pdf,
            office: e.caps.office.iter().map(|o| o.name()).collect(),
        },
        busy: conv.busy(),
        settings,
    }
}

/// Saves the new settings and applies what changed: the key, the Run key, the language, the ring, FFmpeg.
fn apply<R: Runtime>(app: &AppHandle<R>, new: Settings) -> Result<(), String> {
    let store = app.state::<Store>();
    let old = store.get();
    if new.autostart != old.autostart {
        win::set_autostart(new.autostart)?;
    }
    store.put(new.clone())?;
    if new.key_open != old.key_open {
        app.state::<Hotkeys>().apply(app, &new.key_open);
    }
    if new.lang != old.lang {
        i18n::set(i18n::Lang::resolve(&new.lang));
        tray::relabel(app);
    }
    if new.ring != old.ring {
        tray::set_ring(app, new.ring);
    }
    if new.ffmpeg != old.ffmpeg {
        app.state::<Arc<Converter>>().refresh(&new.ffmpeg);
    }
    if new.apps_mode != old.apps_mode || new.apps != old.apps {
        apps::configure(&new);
        log::info!("programs: {} {:?}", new.apps_mode, new.apps);
        // the program in front now (off this thread: the key is registered through the main thread)
        std::thread::spawn(apps::recheck);
    }
    Ok(())
}

/// A patch from anywhere (the window, the tray): saved, applied, the ring told, the window told.
pub fn change(app: &AppHandle, patch: &Value) -> Result<(), String> {
    let new = settings::merge(&app.state::<Store>().get(), patch)?;
    let ring_changed = {
        let old = app.state::<Store>().get();
        old.ring != new.ring || old.ring_key != new.ring_key
    };
    apply(app, new.clone())?;
    if ring_changed {
        ring::configure(app, new.ring, &new.ring_key);
    }
    let _ = app.emit_to(MAIN, EVENT_SETTINGS, ());
    Ok(())
}

/// The folder a batch goes to: the chosen one when «To a folder» is on, else next to each file.
fn out_dir_of(s: &Settings) -> Option<PathBuf> {
    (s.out == "folder" && !s.out_dir.is_empty()).then(|| PathBuf::from(&s.out_dir))
}

fn owner_hwnd(window: &WebviewWindow) -> Option<isize> {
    #[cfg(windows)]
    {
        window.hwnd().ok().map(|h| h.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

/// Runs a modal Windows dialog on the main thread (COM's STA) and waits for it off the IPC thread.
async fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- commands: the window

/// Async: the first call may still be looking for FFmpeg (a few hundred ms off the main thread).
#[tauri::command]
async fn app_view(app: AppHandle) -> View {
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || view(&a)).await.unwrap_or_else(|_| view(&app))
}

#[tauri::command]
fn app_quit(app: AppHandle) {
    log::info!("quit from the window");
    app.exit(0);
}

/// `patch`: the fields to change, e.g. `{"quality": 70}` or `{"to": {"audio": "ogg"}}`. Async: turning
/// the ring on makes its window, and a window must not be made from a sync command (it would wait for
/// the main thread the command is holding).
#[tauri::command]
async fn settings_set(app: AppHandle, patch: Value) -> Result<View, String> {
    change(&app, &patch)?;
    Ok(view(&app))
}

/// «Choose» the output folder: Windows' folder dialog. `None` = cancelled.
#[tauri::command]
async fn settings_pick_folder(app: AppHandle, window: WebviewWindow) -> Result<Option<View>, String> {
    #[cfg(windows)]
    {
        let s = app.state::<Store>().get();
        let start = if s.out_dir.is_empty() { win::Known::Documents.path().unwrap_or_default() } else { PathBuf::from(&s.out_dir) };
        let owner = owner_hwnd(&window);
        let picked = on_main(&app, move || win::pick_folder(owner.map(|h| windows::Win32::Foundation::HWND(h as *mut _)), &start)).await??;
        let Some(dir) = picked else { return Ok(None) };
        change(&app, &serde_json::json!({ "out": "folder", "out_dir": dir }))?;
        Ok(Some(view(&app)))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, window);
        Err("Windows only".into())
    }
}

/// The window is recording a new combination: the key is off until it is done.
#[tauri::command]
fn settings_keys_pause(app: AppHandle, paused: bool) -> Option<bool> {
    let key = app.state::<Store>().get().key_open;
    app.state::<Hotkeys>().pause(&app, paused, &key);
    app.state::<Hotkeys>().status()
}

/// «Check again»: FFmpeg, PDFium and Office looked up anew.
#[tauri::command]
async fn ffmpeg_check(app: AppHandle) -> View {
    let custom = app.state::<Store>().get().ffmpeg;
    let a = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || a.state::<Arc<Converter>>().refresh(&custom)).await;
    view(&app)
}

/// «Install FFmpeg»: winget in a console window of its own.
#[tauri::command]
fn ffmpeg_install() -> Result<(), String> {
    log::info!("installing FFmpeg with winget");
    win::install_ffmpeg()
}

/// «Point to ffmpeg.exe»: Windows' file dialog. `None` = cancelled.
#[tauri::command]
async fn ffmpeg_pick(app: AppHandle, window: WebviewWindow) -> Result<Option<View>, String> {
    #[cfg(windows)]
    {
        let owner = owner_hwnd(&window);
        let filter = vec![("ffmpeg.exe".to_owned(), "ffmpeg.exe".to_owned())];
        let picked = on_main(&app, move || win::pick_files(owner.map(|h| windows::Win32::Foundation::HWND(h as *mut _)), None, &filter, false)).await??;
        let Some(exe) = picked.into_iter().next() else { return Ok(None) };
        if !ffmpeg::find(&exe).is_some_and(|t| t.ffmpeg == Path::new(&exe)) {
            return Err(i18n::t("Это не FFmpeg: файл не ответил на -version", "Not FFmpeg: the file did not answer -version").into());
        }
        let a = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || change(&a, &serde_json::json!({ "ffmpeg": exe }))).await;
        Ok(Some(view(&app)))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, window);
        Err("Windows only".into())
    }
}

/// «Check for updates» (or the quiet check when the settings open): GitHub's latest release against
/// this build.
#[tauri::command]
async fn update_check(app: AppHandle) -> Result<update::Check, String> {
    let current = app.package_info().version.to_string();
    let found = tauri::async_runtime::spawn_blocking(update::latest).await.map_err(|e| e.to_string())?;
    let release = found.inspect_err(|err| log::info!("update: no answer: {err}"))?;
    let check = update::compare(&current, &release);
    log::info!("update: GitHub has {}, this is {current}{}", check.latest, if check.newer { ", newer there" } else { "" });
    if let Ok(mut f) = app.state::<Found>().0.lock() {
        *f = check.newer.then_some(release);
    }
    Ok(check)
}

/// «Update»: the release found by the check is downloaded, checked, put in place, and LuxMorph starts
/// again from it. Progress as `luxmorph://update` events.
#[tauri::command]
async fn update_install(app: AppHandle) -> Result<(), String> {
    let Some(release) = app.state::<Found>().0.lock().ok().and_then(|f| f.clone()) else {
        return Err(i18n::t("Сначала проверь обновления", "Check for updates first").into());
    };
    let a = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        log::info!("update: downloading {} ({} bytes)", release.asset, release.size);
        let tell = |v: serde_json::Value| {
            let _ = a.emit_to(MAIN, update::EVENT, v);
        };
        let dl = update::download(&release, &exe, &mut |p| tell(serde_json::json!({ "phase": "download", "percent": p })))?;
        tell(serde_json::json!({ "phase": "verify" }));
        update::swap(&exe, &dl)?;
        update::note_version(&exe, &release.version);
        log::info!("update: {} in place", release.version);
        Ok(exe)
    })
    .await
    .map_err(|e| e.to_string())?;
    let exe = match done {
        Ok(exe) => exe,
        Err(err) => {
            log::warn!("update: {err}");
            return Err(err);
        }
    };
    let _ = app.emit_to(MAIN, update::EVENT, serde_json::json!({ "phase": "restart" }));
    std::process::Command::new(&exe)
        .args([update::AFTER_UPDATE, &std::process::id().to_string()])
        .spawn()
        .map_err(|e| format!("{} ({e})", i18n::t("Новая версия не запустилась", "The new version did not start")))?;
    log::info!("update: the new version starts, this one exits");
    app.exit(0);
    Ok(())
}

/// «Programs → Add»: the programs with a window open now.
#[tauri::command]
async fn apps_running() -> Vec<apps::Running> {
    tauri::async_runtime::spawn_blocking(apps::running).await.unwrap_or_default()
}

/// «Programs → Choose .exe»: Windows' «Open» dialog; the program joins the list. `None` = cancelled.
#[tauri::command]
async fn apps_pick(app: AppHandle, window: WebviewWindow) -> Result<Option<View>, String> {
    #[cfg(windows)]
    {
        let owner = owner_hwnd(&window);
        let filter = vec![(i18n::t("Программы", "Programs").to_owned(), "*.exe".to_owned())];
        let picked = on_main(&app, move || win::pick_files(owner.map(|h| windows::Win32::Foundation::HWND(h as *mut _)), None, &filter, false)).await??;
        let Some(exe) = picked.into_iter().next() else { return Ok(None) };
        let mut list = app.state::<Store>().get().apps;
        list.push(apps::exe_name(&exe));
        let a = app.clone();
        tauri::async_runtime::spawn_blocking(move || change(&a, &serde_json::json!({ "apps": list }))).await.map_err(|e| e.to_string())??;
        Ok(Some(view(&app)))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, window);
        Err("Windows only".into())
    }
}

/// Ctrl+O: Windows' «Open» dialog for the files LuxMorph converts.
#[tauri::command]
async fn files_pick(app: AppHandle, window: WebviewWindow) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        let owner = owner_hwnd(&window);
        let all: Vec<String> = formats::Kind::ALL.iter().flat_map(|k| k.exts().iter().map(|e| format!("*.{e}"))).collect();
        let filter = vec![(i18n::t("Поддерживаемые файлы", "Supported files").to_owned(), all.join(";")), (i18n::t("Все файлы", "All files").to_owned(), "*.*".to_owned())];
        on_main(&app, move || win::pick_files(owner.map(|h| windows::Win32::Foundation::HWND(h as *mut _)), None, &filter, true)).await?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, window);
        Err("Windows only".into())
    }
}

/// The files waiting for the window (the ring's «Open in LuxMorph», a second launch), taken once.
#[tauri::command]
fn files_take(app: AppHandle) -> Vec<String> {
    app.state::<Pending>().0.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
}

/// What the list shows about each file (size, picture size or length, pages).
#[tauri::command]
async fn file_info(app: AppHandle, paths: Vec<String>) -> Vec<files::Info> {
    let custom = app.state::<Store>().get().ffmpeg;
    let engine = app.state::<Arc<Converter>>().engine(&custom);
    tauri::async_runtime::spawn_blocking(move || paths.iter().map(|p| files::info(p, &engine)).collect()).await.unwrap_or_default()
}

// ---------------------------------------------------------------- commands: the converter (window and ring)

/// What every one of `paths` can become; the ring also gets the output folder's name and «busy».
#[tauri::command]
async fn convert_formats(app: AppHandle, paths: Vec<String>) -> Result<Value, String> {
    let s = app.state::<Store>().get();
    let conv = app.state::<Arc<Converter>>().inner().clone();
    let mut v = tauri::async_runtime::spawn_blocking(move || conv.formats(&paths, &s.ffmpeg)).await.map_err(|e| e.to_string())??;
    let s = app.state::<Store>().get();
    v["out_dir"] = Value::String(out_dir_of(&s).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    v["lang"] = Value::String(i18n::current().code().into());
    Ok(v)
}

/// A batch; `quality` and `out_dir` default to the settings (the ring sends neither).
#[tauri::command]
fn convert_run(app: AppHandle, paths: Vec<String>, to: String, quality: Option<u32>, out_dir: Option<String>) -> Result<Value, String> {
    let s = app.state::<Store>().get();
    let q = quality.unwrap_or(s.quality);
    let dir = match out_dir {
        Some(d) if !d.is_empty() => Some(PathBuf::from(d)),
        Some(_) => None,
        None => out_dir_of(&s),
    };
    log::info!("convert: {} files → {to} (quality {q}{})", paths.len(), dir.as_ref().map(|d| format!(", into {}", d.display())).unwrap_or_default());
    app.state::<Arc<Converter>>().run(&app, &paths, &to, q, dir, &s.ffmpeg)
}

#[tauri::command]
fn convert_cancel(app: AppHandle, job: String) -> bool {
    app.state::<Arc<Converter>>().cancel(&job)
}

#[tauri::command]
fn recent_list(app: AppHandle) -> Vec<Recent> {
    app.state::<Arc<Converter>>().recent()
}

/// Takes one result off «Recent» (the file stays).
#[tauri::command]
fn recent_forget(app: AppHandle, dst: String) -> Vec<Recent> {
    let items = app.state::<Arc<Converter>>().forget(&dst);
    let _ = app.emit(convert::EVENT_RECENT, serde_json::json!({ "items": items }));
    items
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    win::reveal(Path::new(&path))
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    win::open_path(Path::new(&path))
}

/// The licences of PDFium and the fonts, as a text file opened in the person's editor.
#[tauri::command]
fn licenses_open() -> Result<(), String> {
    let path = paths::local_dir().join("THIRD-PARTY-LICENSES.txt");
    std::fs::create_dir_all(paths::local_dir()).map_err(|e| e.to_string())?;
    std::fs::write(&path, THIRD_PARTY).map_err(|e| e.to_string())?;
    win::open_path(&path)
}

// ---------------------------------------------------------------- commands: the ring

#[tauri::command]
fn ring_state(app: AppHandle, state: String) {
    ring::set_state(&app, &state);
}

#[tauri::command]
fn ring_region(app: AppHandle, x: f64, y: f64, w: f64, h: f64, r: f64) {
    ring::set_region(&app, x, y, w, h, r);
}

#[tauri::command]
fn ring_log(level: String, text: String) {
    ring::page_log(&level, &text);
}

/// The ring's «Open in LuxMorph» (or an error's «try again»): the window with these files. Async, for
/// the same reason as `settings_set`; the window is made on the main thread.
#[tauri::command]
async fn ring_open(app: AppHandle, paths: Vec<String>) {
    ring::hide(&app, "opened in the window");
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || open_main(&handle, paths));
}

/// What the shell's tests share: a mock LuxMorph (tauri's mock runtime, no window) and a turn lock for
/// the tests that touch process-wide state (the interface language).
#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard};

    use crate::convert::{Converter, Engine};
    use crate::hotkeys::Hotkeys;
    use crate::settings::Store;

    static TURN: Mutex<()> = Mutex::new(());

    pub fn serial() -> MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A fresh folder under the system temp.
    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luxmorph-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Settings in `dir\settings.json`, an engine with PDFium only.
    pub fn app(dir: &Path) -> tauri::App<tauri::test::MockRuntime> {
        let store = Store::load(dir.join("settings.json"));
        let engine = Engine { caps: crate::formats::Caps { encoders: None, pdf: true, office: Default::default() }, tools: None, ffmpeg_version: String::new() };
        tauri::test::mock_builder()
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .manage(store)
            .manage(Hotkeys::default())
            .manage(Arc::new(Converter::with_engine(engine, Some(dir.join("recent.json")))))
            .manage(crate::Pending::default())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("a mock app")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `AppManifest::commands` in build.rs, a command left out of that list (or granted to no window)
    /// is refused by the real app («not allowed by ACL»), which tests calling the functions never see
    /// (LuxShot met it, 29.11). Every handler is declared and granted.
    #[test]
    fn every_command_is_declared_and_granted() {
        let main = include_str!("main.rs");
        let start = main.find("generate_handler![").unwrap() + "generate_handler![".len();
        let mut handlers: Vec<&str> = main[start..start + main[start..].find(']').unwrap()].split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        let build = include_str!("../build.rs");
        let list = &build[build.find("COMMANDS").unwrap()..];
        let list = &list[list.find('[').unwrap()..list.find("];").unwrap()];
        let mut declared: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        handlers.sort_unstable();
        declared.sort_unstable();
        assert_eq!(handlers, declared, "generate_handler! and build.rs list the same commands");
        let caps = [include_str!("../capabilities/main.json"), include_str!("../capabilities/ring.json")].concat();
        for c in handlers {
            let permission = format!("\"allow-{}\"", c.replace('_', "-"));
            assert!(caps.contains(&permission), "{c} is granted to no window ({permission})");
        }
    }

    #[test]
    fn settings_change_saves_and_shows() {
        let _turn = testing::serial();
        let dir = testing::temp_dir("view");
        let app = testing::app(&dir);
        let h = app.handle();
        let patch = serde_json::json!({"quality": 64, "out": "folder", "out_dir": dir.join("out").to_string_lossy(), "lang": "en", "to": {"image": "webp"}});
        let new = settings::merge(&h.state::<Store>().get(), &patch).unwrap();
        apply(h, new).unwrap();
        let v = view(h);
        assert_eq!((v.lang, v.settings.quality, v.settings.to.image.as_str()), ("en", 64, "webp"));
        assert_eq!(PathBuf::from(&v.out_path), dir.join("out"));
        assert_eq!(v.version, h.package_info().version.to_string());
        assert!(v.engine.pdf && !v.engine.ffmpeg, "the mock engine has PDFium only");
        assert_eq!(out_dir_of(&v.settings), Some(dir.join("out")));
        let on_disk = settings::parse(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(on_disk, v.settings, "the file holds what the window shows");
        let near = settings::merge(&v.settings, &serde_json::json!({"out": "near"})).unwrap();
        assert_eq!(out_dir_of(&near), None, "«next to the file» ignores the folder");
        let new = settings::merge(&h.state::<Store>().get(), &serde_json::json!({"lang": "ru"})).unwrap();
        apply(h, new).unwrap();
        assert_eq!(view(h).lang, "ru");
        i18n::set(i18n::Lang::En);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_open_key_registers_pauses_and_reports() {
        let _turn = testing::serial();
        let dir = testing::temp_dir("keys");
        let app = testing::app(&dir);
        let h = app.handle();
        let hk = h.state::<Hotkeys>();
        // a combination nobody uses, so the test takes nothing from the person's keyboard
        hk.apply(h, "Ctrl+Alt+Shift+F24");
        assert_eq!(hk.status(), Some(true));
        hk.pause(h, true, "Ctrl+Alt+Shift+F24");
        assert!(hk.is_paused());
        hk.pause(h, false, "Ctrl+Alt+Shift+F24");
        assert_eq!(hk.status(), Some(true), "registered again");
        hk.apply(h, "");
        assert_eq!(hk.status(), None, "no key, nothing reported");
        hk.apply(h, "Ctrl+Alt+Nope");
        assert_eq!(hk.status(), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_wait_for_the_window() {
        let _turn = testing::serial();
        let dir = testing::temp_dir("pending");
        let app = testing::app(&dir);
        let h = app.handle();
        if let Ok(mut p) = h.state::<Pending>().0.lock() {
            p.push("C:\\a.png".into());
        }
        let taken: Vec<String> = h.state::<Pending>().0.lock().map(|mut p| std::mem::take(&mut *p)).unwrap();
        assert_eq!(taken, ["C:\\a.png"]);
        assert!(h.state::<Pending>().0.lock().unwrap().is_empty(), "taken once");
        assert!(THIRD_PARTY.contains("PDFium") || THIRD_PARTY.contains("pdfium"), "the licences are inside");
        assert!(THIRD_PARTY.contains("SIL OPEN FONT LICENSE"), "the fonts' licence too");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
