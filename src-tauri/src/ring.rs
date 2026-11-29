//! The ring of formats at the cursor: drag files and hold the ring's key (Ctrl by default; it may come
//! during the drag) and a ring of the formats every file can become opens right at the cursor; a drop on
//! a sector converts. The behaviour follows Filee (MIT); the code is LuxMorph's own (after Lux's ring).
//!
//! - Two low-level hooks (mouse, keyboard) on their own thread with a message loop. They only listen
//!   (every event goes on to `CallNextHookEx`) and do nothing heavy: a few atomics and a channel send,
//!   so Windows never drops them for a timeout. The work is on a second thread.
//! - The window (`ring`, ring.html) is made once and stays shown (`SW_SHOWNOACTIVATE`,
//!   `WS_EX_NOACTIVATE`: taking the focus would break Explorer's drag), «hidden» as an EMPTY window
//!   region: no pixel, no click, but WebView2 keeps the page awake and painting. A really hidden window
//!   has Chromium pause the page, and its first frame after showing comes late.
//! - The drop target is ours (`catcher`), registered on the window and every child of its WebView2 each
//!   time it shows: wry registers its own only on the children that exist when the window is made.
//! - Right after showing, the cursor is nudged 1 px and back (SendInput): OLE checks the drop target on a
//!   mouse move, so the files come at once even if the hand is still.
//! - Never left standing: hidden 250 ms after the button goes up unless something was dropped; 1.5 s
//!   with no files over it; when the key goes before the files come; on Esc; and 1.5 s after an
//!   unanswered drop. Every step is in the log (`ring:`).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "ring";
/// To the page: `{phase: "arm" | "flip" | "esc"}`.
pub const EVENT: &str = "luxmorph://ring";
/// To the page: `{phase: "enter" | "over" | "leave" | "drop", paths, x, y}` (CSS px of the window).
pub const EVENT_DRAG: &str = "luxmorph://ring-drag";
/// The window's side, CSS px: the ring r 130 around its centre.
const SIDE: f64 = 320.0;
/// After the button goes up without a drop on the ring: this long for the drop event, then hide.
const UP_GRACE: Duration = Duration::from_millis(250);
/// Shown and no files over it this long (a text drag, a selection with the key): hide.
const NO_FILES: Duration = Duration::from_millis(1500);

/// The ring is on, and its key (0 Ctrl, 1 Alt, 2 Shift).
static ON: AtomicBool = AtomicBool::new(true);
static KEY: AtomicU8 = AtomicU8::new(0);
// the hooks' state (written by the hook thread, read anywhere)
static DOWN: AtomicBool = AtomicBool::new(false);
static DOWN_X: AtomicI32 = AtomicI32::new(0);
static DOWN_Y: AtomicI32 = AtomicI32::new(0);
static DRAG_W: AtomicI32 = AtomicI32::new(4);
static DRAG_H: AtomicI32 = AtomicI32::new(4);
/// The ring was asked for in this press of the button.
static FIRED: AtomicBool = AtomicBool::new(false);
static GONE_SENT: AtomicBool = AtomicBool::new(false);
// the window's state
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Each showing; the timers check they still belong to it.
static SHOW_SEQ: AtomicU64 = AtomicU64::new(0);
/// The drag is over the ring with files.
static ENTERED: AtomicBool = AtomicBool::new(false);
/// Files were dropped on the window: the page decides (a sector, or nothing).
static DROPPED: AtomicBool = AtomicBool::new(false);
/// A conversion runs: the small circle of progress stays whatever the mouse does.
static WORKING: AtomicBool = AtomicBool::new(false);
/// The result shows (done, partly, an error): the page closes it itself.
static RESULT: AtomicBool = AtomicBool::new(false);

/// When the hook saw the drag with the key (the log's «+N ms»).
static SHOW_T: Mutex<Option<Instant>> = Mutex::new(None);

fn since() -> u128 {
    SHOW_T.lock().ok().and_then(|t| *t).map_or(0, |t| t.elapsed().as_millis())
}

static TX: OnceLock<mpsc::Sender<Ev>> = OnceLock::new();

#[derive(Debug, Clone, Copy)]
enum Ev {
    /// Dragging with the key held, at this physical point.
    Show(i32, i32),
    /// The button went up.
    Up,
    /// The key went up before the drag reached the ring.
    KeyGone,
    Flip,
    Esc,
}

/// The ring's keys as a set, from the setting («ctrl», «alt+shift»…): Ctrl 1, Alt 2, Shift 4; none = Ctrl.
pub fn key_code(word: &str) -> u8 {
    let mask = word.split('+').fold(0u8, |m, w| {
        m | match w.trim() {
            "ctrl" => 1,
            "alt" => 2,
            "shift" => 4,
            _ => 0,
        }
    });
    if mask == 0 { 1 } else { mask }
}

/// «Ctrl+Shift» for the log.
pub fn key_label(mask: u8) -> String {
    [(1, "Ctrl"), (2, "Alt"), (4, "Shift")].iter().filter(|(b, _)| mask & b != 0).map(|(_, n)| *n).collect::<Vec<_>>().join("+")
}

/// Exactly the ring's keys are held (one more of the three is another combination: Explorer's
/// Ctrl+Shift makes a shortcut, say), so a key that is not the ring's never opens it.
pub fn keys_match(mask: u8, ctrl: bool, alt: bool, shift: bool) -> bool {
    u8::from(ctrl) | (u8::from(alt) << 1) | (u8::from(shift) << 2) == mask
}

/// On or off and the key; the window is made the first time it is on.
pub fn configure(app: &AppHandle, on: bool, key: &str) {
    let k = key_code(key);
    ON.store(on, Ordering::SeqCst);
    KEY.store(k, Ordering::SeqCst);
    log::info!("ring: {} (key {})", if on { "on" } else { "off" }, key_label(k));
    if on {
        ensure_window(app);
    } else {
        hide(app, "turned off");
    }
}

/// The hooks and the worker; once, at start.
pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<Ev>();
    if TX.set(tx).is_err() {
        return;
    }
    let worker = app.clone();
    if let Err(err) = std::thread::Builder::new().name("luxmorph-ring".into()).spawn(move || {
        for ev in rx {
            handle(&worker, ev);
        }
    }) {
        log::error!("ring: cannot start the worker: {err}");
        return;
    }
    #[cfg(windows)]
    if let Err(err) = std::thread::Builder::new().name("luxmorph-ring-hook".into()).spawn(hooks::run) {
        log::error!("ring: cannot start the hooks: {err}");
    }
}

fn send(ev: Ev) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(ev);
    }
}

fn after(ms: Duration, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("luxmorph-ring-timer".into()).spawn(move || {
        std::thread::sleep(ms);
        f();
    });
}

fn handle(app: &AppHandle, ev: Ev) {
    match ev {
        Ev::Show(x, y) => {
            if WORKING.load(Ordering::SeqCst) || !ON.load(Ordering::SeqCst) {
                return;
            }
            if let Ok(mut t) = SHOW_T.lock() {
                *t = Some(Instant::now());
            }
            if own_window_under(app, x, y) {
                log::info!("ring: the drag is over LuxMorph's own window; no ring");
                return;
            }
            // the program the drag started in (settings → «Programs»)
            let from = crate::apps::exe_at(DOWN_X.load(Ordering::SeqCst), DOWN_Y.load(Ordering::SeqCst));
            let name = from.as_deref().unwrap_or("an unknown program");
            if !crate::apps::allowed_now(from.as_deref()) {
                log::info!("ring: not in {name} (settings, programs)");
                return;
            }
            log::info!("ring: dragging with the key at ({x}, {y}) from {name}");
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || show_at(&handle, x, y));
        }
        Ev::Up => {
            log::info!("ring: button up");
            let app = app.clone();
            let seq = SHOW_SEQ.load(Ordering::SeqCst);
            after(UP_GRACE, move || {
                if !busy() && !DROPPED.load(Ordering::SeqCst) {
                    hide(&app, "button up, nothing dropped");
                    return;
                }
                // dropped: the page answers with `work` / `closed`; if it never does, the window goes anyway
                after(NO_FILES, move || {
                    if SHOW_SEQ.load(Ordering::SeqCst) == seq && !busy() && !DOWN.load(Ordering::SeqCst) {
                        hide(&app, "the drop was not taken");
                    }
                });
            });
        }
        Ev::KeyGone => {
            if !ENTERED.load(Ordering::SeqCst) && !busy() {
                hide(app, "key released before the files came");
            }
        }
        Ev::Flip => emit(app, "flip"),
        Ev::Esc => {
            if !busy() {
                emit(app, "esc");
                hide(app, "Esc");
            }
        }
    }
}

/// A drag that starts inside LuxMorph's own window (its list) is not the ring's business.
fn own_window_under(app: &AppHandle, x: i32, y: i32) -> bool {
    let Some(w) = app.get_webview_window(crate::MAIN) else { return false };
    if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) || !w.is_focused().unwrap_or(false) {
        return false;
    }
    match (w.outer_position(), w.outer_size()) {
        (Ok(p), Ok(s)) => x >= p.x && y >= p.y && x < p.x + s.width as i32 && y < p.y + s.height as i32,
        _ => false,
    }
}

/// A conversion runs or its result shows: only the page closes the window then.
fn busy() -> bool {
    WORKING.load(Ordering::SeqCst) || RESULT.load(Ordering::SeqCst)
}

fn emit(app: &AppHandle, phase: &str) {
    if let Err(err) = app.emit_to(LABEL, EVENT, serde_json::json!({ "phase": phase })) {
        log::warn!("ring: cannot emit {phase}: {err}");
    }
}

fn ensure_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("ring.html".into()))
        .title("LuxMorph ring")
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        .visible(false)
        // our own drop target (`catcher`), not wry's
        .disable_drag_drop_handler()
        .inner_size(SIDE, SIDE)
        .build();
    match built {
        Ok(win) => {
            no_activate(&win);
            no_webview_drops(&win);
            log::info!("ring: window made");
            // shown at once with an empty region: the page loads and stays awake (see the header)
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || park(&handle));
            Some(win)
        }
        Err(err) => {
            log::warn!("ring: cannot make the window: {err}");
            None
        }
    }
}

/// WebView2 takes no drops of its own: tauri leaves its `AllowExternalDrop` on when its own handler is
/// off, and then Chromium's drop target on its window sometimes took the drag instead of ours, and the
/// ring never got the files (the owner, 29.11: «бывает, что вообще не появляется»).
fn no_webview_drops(win: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        let done = win.with_webview(|w| {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller4;
            use windows::core::Interface;
            match w.controller().cast::<ICoreWebView2Controller4>() {
                // SAFETY: our webview's live controller, on the main thread (with_webview runs there).
                Ok(c) => match unsafe { c.SetAllowExternalDrop(false) } {
                    Ok(()) => log::info!("ring: WebView2 takes no drops of its own"),
                    Err(err) => log::warn!("ring: WebView2 still takes drops: {err}"),
                },
                Err(err) => log::warn!("ring: an old WebView2 (no Controller4): {err}"),
            }
        });
        if let Err(err) = done {
            log::warn!("ring: cannot reach the WebView2: {err}");
        }
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// What is under the cursor, for the log when no files came: the window's class and whose it is.
fn under_cursor() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId, WindowFromPoint};
        let Some((x, y)) = cursor::at() else { return "?".into() };
        // SAFETY: plain window queries into our own buffers.
        unsafe {
            let h = WindowFromPoint(POINT { x, y });
            if h.is_invalid() {
                return "no window".into();
            }
            let mut buf = [0u16; 80];
            let n = GetClassNameW(h, &mut buf) as usize;
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let whose = if pid == std::process::id() { "ours".to_owned() } else { crate::apps::exe_at(x, y).unwrap_or_else(|| format!("pid {pid}")) };
            let top = GetAncestor(h, GA_ROOT);
            format!("{} of {whose}{}", String::from_utf16_lossy(&buf[..n]), if top == h { "" } else { " (a child)" })
        }
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

/// `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`: clicks and drops reach it, the focus never moves.
fn no_activate(win: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
        // SAFETY: our own live window.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
        }
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// Where the window stands: centred on the point, moved inside the monitor so the whole ring shows.
pub fn place(x: i32, y: i32, side: i32, monitor: Option<(i32, i32, i32, i32)>) -> (i32, i32) {
    let (mut left, mut top) = (x - side / 2, y - side / 2);
    if let Some((mx, my, mw, mh)) = monitor {
        left = left.clamp(mx, (mx + mw - side).max(mx));
        top = top.clamp(my, (my + mh - side).max(my));
    }
    (left, top)
}

/// The window centred on the point, topmost, shown without taking the focus; the page arms itself
/// (nothing drawn until files come in); our drop target on it and its WebView2.
fn show_at(app: &AppHandle, x: i32, y: i32) {
    if !DOWN.load(Ordering::SeqCst) {
        log::info!("ring: the button was already up; no ring");
        return;
    }
    let Some(win) = ensure_window(app) else { return };
    let monitor = app.monitor_from_point(f64::from(x), f64::from(y)).ok().flatten();
    let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
    let side = (SIDE * scale).round() as i32;
    let (left, top) = place(x, y, side, monitor.as_ref().map(|m| (m.position().x, m.position().y, m.size().width as i32, m.size().height as i32)));
    let seq = SHOW_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    for flag in [&ENTERED, &DROPPED, &WORKING, &RESULT] {
        flag.store(false, Ordering::SeqCst);
    }
    emit(app, "arm");
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        use windows::Win32::Graphics::Gdi::SetWindowRgn;
        use windows::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetWindowPos, ShowWindow};
        // SAFETY: our own live window. Twice: moving to a monitor of another scale resizes it in between.
        // The whole window takes the drag (a sector is chosen by its angle up to the window's edge).
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), left, top, side, side, SWP_NOACTIVATE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), left, top, side, side, SWP_NOACTIVATE);
            SetWindowRgn(hwnd, None, true);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        catcher::shield_show(hwnd, left, top, side);
        let n = catcher::register(app, hwnd, scale, true);
        log::info!("ring: shown at ({left}, {top}) {side} px, drop target on {n} windows, +{} ms", since());
        nudge();
    }
    #[cfg(not(windows))]
    {
        let _ = win.set_position(tauri::PhysicalPosition::new(left, top));
        let _ = win.show();
    }
    SHOWN.store(true, Ordering::SeqCst);
    // a child WebView2 made since: the drop target again soon (and twice more), each with a nudge (the
    // drag source may start its drag a little after the key showed the ring)
    for ms in [60, 250, 600] {
        let again = app.clone();
        after(Duration::from_millis(ms), move || {
            let app = again.clone();
            let _ = again.run_on_main_thread(move || {
                #[cfg(windows)]
                if SHOW_SEQ.load(Ordering::SeqCst) == seq
                    && SHOWN.load(Ordering::SeqCst)
                    && !ENTERED.load(Ordering::SeqCst)
                    && let Some(w) = app.get_webview_window(LABEL)
                    && let Ok(hwnd) = w.hwnd()
                {
                    let n = catcher::register(&app, hwnd, scale, false);
                    log::info!("ring: no files yet: drop target on {n} new windows, under the cursor {}, +{} ms", under_cursor(), since());
                    nudge();
                }
                #[cfg(not(windows))]
                let _ = app;
            });
        });
    }
    // no files over it in time (a text drag, a selection with the key): it never stays standing
    let watch = app.clone();
    after(NO_FILES, move || {
        if SHOW_SEQ.load(Ordering::SeqCst) == seq && SHOWN.load(Ordering::SeqCst) && !ENTERED.load(Ordering::SeqCst) && !DROPPED.load(Ordering::SeqCst) && !busy() {
            log::info!("ring: under the cursor at the end: {}", under_cursor());
            hide(&watch, "no files came in 1.5 s");
        }
    });
}

/// «Hides» the window: an empty region (no pixel, no click), the page kept awake; says why in the log.
pub fn hide(app: &AppHandle, why: &str) {
    let was = SHOWN.swap(false, Ordering::SeqCst);
    #[cfg(windows)]
    catcher::shield_hide();
    for flag in [&ENTERED, &DROPPED, &WORKING, &RESULT] {
        flag.store(false, Ordering::SeqCst);
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            // SAFETY: our own live window; SetWindowRgn may be called from any thread.
            unsafe { empty_region(hwnd) };
        }
        #[cfg(not(windows))]
        let _ = w.hide();
    }
    if was {
        log::info!("ring: hidden ({why})");
    }
}

/// No area at all: nothing drawn, no click or drop taken anywhere.
#[cfg(windows)]
unsafe fn empty_region(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn};
    // SAFETY: the caller's live window; the system owns the region once it is set.
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if !rgn.is_invalid() && SetWindowRgn(hwnd, Some(rgn), true) == 0 {
            let _ = DeleteObject(HGDIOBJ(rgn.0));
        }
    }
}

/// The window made: shown at once, topmost, with an empty region, on the primary monitor's corner.
fn park(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(LABEL)
        && let Ok(hwnd) = w.hwnd()
    {
        use windows::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos, ShowWindow};
        // SAFETY: our own live window, on its own thread.
        unsafe {
            empty_region(hwnd);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        log::info!("ring: window parked (shown, empty region)");
        let again = app.clone();
        after(Duration::from_millis(2000), move || {
            let app = again.clone();
            let _ = again.run_on_main_thread(move || {
                if !SHOWN.load(Ordering::SeqCst)
                    && let Some(w) = app.get_webview_window(LABEL)
                    && let Ok(hwnd) = w.hwnd()
                {
                    let scale = w.scale_factor().unwrap_or(1.0);
                    let n = catcher::register(&app, hwnd, scale, true);
                    log::info!("ring: drop target ready on {n} windows");
                }
            });
        });
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// How long the cursor stays 1 px aside. The drag source must take that move before the way back comes:
/// sent together, Windows merged the two into one move to where the cursor already was, OLE saw no move
/// at all, and the ring waited for the hand to move (the owner, 29.11: «очень долго появляется»).
const NUDGE_BACK: Duration = Duration::from_millis(30);

/// The cursor 1 px aside, and back a moment later: OLE looks for the drop target under the cursor only
/// on a mouse move, so the ring gets the files while the hand holds still.
fn nudge() {
    #[cfg(windows)]
    {
        let Some((x, y)) = cursor::at() else { return };
        cursor::move_to(x + cursor::aside(x), y);
        after(NUDGE_BACK, move || {
            // the hand moved meanwhile: the cursor stays where it went
            if let Some((cx, cy)) = cursor::at()
                && (cx - x).abs() <= 2
                && (cy - y).abs() <= 2
            {
                cursor::move_to(x, y);
            }
        });
    }
}

/// A point on the virtual desktop as `SendInput`'s absolute coordinate (0–65535), rounded.
pub fn absolute(px: i32, origin: i32, size: i32) -> i32 {
    let span = i64::from(size.max(2) - 1);
    ((i64::from(px - origin) * 65535 + span / 2) / span).clamp(0, 65535) as i32
}

#[cfg(windows)]
mod cursor {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

    pub fn at() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        // SAFETY: a plain query into our own POINT.
        unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
    }

    /// Right, or left at the right edge of the desktop.
    pub fn aside(x: i32) -> i32 {
        // SAFETY: plain metric queries.
        let (vx, vw) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN)) };
        if x + 1 < vx + vw { 1 } else { -1 }
    }

    pub fn move_to(x: i32, y: i32) {
        // SAFETY: plain Win32 calls; the input lives through the call.
        unsafe {
            let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let mi = MOUSEINPUT {
                dx: super::absolute(x, vx, vw),
                dy: super::absolute(y, vy, vh),
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            };
            let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
            SendInput(&[input], size_of::<INPUT>() as i32);
        }
    }
}

/// The page's state: `entered`, `left`, `work` (the progress circle), `done` (a result shows), `closed`.
pub fn set_state(app: &AppHandle, state: &str) {
    match state {
        "entered" => ENTERED.store(true, Ordering::SeqCst),
        "left" => ENTERED.store(false, Ordering::SeqCst),
        "work" => {
            WORKING.store(true, Ordering::SeqCst);
            log::info!("ring: working");
        }
        "done" => {
            WORKING.store(false, Ordering::SeqCst);
            RESULT.store(true, Ordering::SeqCst);
        }
        "closed" => hide(app, "the page closed it"),
        _ => {}
    }
}

/// A line from the page (its steps and its errors) into the log.
pub fn page_log(level: &str, text: &str) {
    let text: String = text.chars().take(400).collect();
    if level == "error" {
        log::warn!("ring page: {text}, +{} ms", since());
    } else {
        log::info!("ring page: {text}, +{} ms", since());
    }
}

/// The window's area as the page draws (it shows and takes the mouse only there): a rounded box
/// (x, y, w, h) with corner radius r, CSS px of the window; r ≥ h / 2 makes a pill, w = h = 2r a disc.
pub fn set_region(app: &AppHandle, x: f64, y: f64, w: f64, h: f64, r: f64) {
    if !SHOWN.load(Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window(LABEL)
        && let Ok(hwnd) = win.hwnd()
    {
        use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn};
        let s = win.scale_factor().unwrap_or(1.0);
        let p = |v: f64| (v.max(0.0) * s).round() as i32;
        let (x1, y1) = (p(x), p(y));
        let (x2, y2) = (x1 + p(w).max(8), y1 + p(h).max(8));
        let d = p(r * 2.0);
        // SAFETY: our own live window; the system owns the region once it is set.
        unsafe {
            let rgn = CreateRoundRectRgn(x1, y1, x2 + 1, y2 + 1, d, d);
            if !rgn.is_invalid() && SetWindowRgn(hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(rgn.0));
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (app, x, y, w, h, r);
}

// ---------------------------------------------------------------- our drop target

#[cfg(windows)]
mod catcher {
    use super::*;
    use std::cell::{Cell, RefCell};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, POINTL, WPARAM};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
    use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop};
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
    use windows::core::{BOOL, Ref, implement};

    thread_local! {
        /// The current target (the main thread's; RegisterDragDrop holds its own reference too).
        static TARGET: RefCell<Option<IDropTarget>> = const { RefCell::new(None) };
    }

    #[implement(IDropTarget)]
    struct Catcher {
        app: AppHandle,
        top: HWND,
        scale: f64,
        files: Cell<bool>,
    }

    impl Catcher {
        /// A screen point as CSS px of the window.
        fn at(&self, pt: &POINTL) -> (f64, f64) {
            let mut p = POINT { x: pt.x, y: pt.y };
            // SAFETY: our own live window.
            let _ = unsafe { ScreenToClient(self.top, &mut p) };
            (f64::from(p.x) / self.scale, f64::from(p.y) / self.scale)
        }

        fn tell(&self, phase: &str, paths: &[String], pt: Option<&POINTL>) {
            let (x, y) = pt.map_or((0.0, 0.0), |p| self.at(p));
            let payload = serde_json::json!({ "phase": phase, "paths": paths, "x": x, "y": y });
            if let Err(err) = self.app.emit_to(LABEL, EVENT_DRAG, payload) {
                log::warn!("ring: cannot emit drag {phase}: {err}");
            }
        }
    }

    /// The files of a drag (CF_HDROP), at most 100; none for text, links, a browser's pictures.
    fn paths_of(data: Option<&IDataObject>) -> Vec<String> {
        let Some(data) = data else { return Vec::new() };
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        // SAFETY: the data object of a live drag; the medium is released after reading.
        unsafe {
            let Ok(mut medium) = data.GetData(&fmt) else { return Vec::new() };
            let drop = HDROP(medium.u.hGlobal.0);
            let n = DragQueryFileW(drop, u32::MAX, None).min(100);
            let mut out = Vec::with_capacity(n as usize);
            for i in 0..n {
                let len = DragQueryFileW(drop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                let got = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                if got > 0 {
                    out.push(String::from_utf16_lossy(&buf[..got]));
                }
            }
            ReleaseStgMedium(&mut medium);
            out
        }
    }

    impl IDropTarget_Impl for Catcher_Impl {
        fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
            let paths = paths_of(data.as_ref());
            self.files.set(!paths.is_empty());
            if paths.is_empty() {
                log::info!("ring: drag-enter without files");
            } else {
                ENTERED.store(true, Ordering::SeqCst);
                log::info!("ring: drag-enter, {} files, +{} ms", paths.len(), since());
                self.tell("enter", &paths, Some(pt));
            }
            if !effect.is_null() {
                // SAFETY: OLE's out parameter.
                unsafe { *effect = if self.files.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
            }
            Ok(())
        }

        fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
            if self.files.get() {
                self.tell("over", &[], Some(pt));
            }
            if !effect.is_null() {
                // SAFETY: OLE's out parameter.
                unsafe { *effect = if self.files.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
            }
            Ok(())
        }

        fn DragLeave(&self) -> windows::core::Result<()> {
            if self.files.replace(false) {
                ENTERED.store(false, Ordering::SeqCst);
                self.tell("leave", &[], None);
            }
            Ok(())
        }

        fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
            let paths = paths_of(data.as_ref());
            self.files.set(false);
            if !paths.is_empty() {
                DROPPED.store(true, Ordering::SeqCst);
                let (x, y) = self.at(pt);
                log::info!("ring: drop, {} files at ({x:.0}, {y:.0}), +{} ms", paths.len(), since());
                self.tell("drop", &paths, Some(pt));
            }
            shield_hide();
            if !effect.is_null() {
                // SAFETY: OLE's out parameter.
                unsafe { *effect = if paths.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY } };
            }
            Ok(())
        }
    }

    /// Our drop target on the window and every child of it (WebView2's). The main thread (OLE is
    /// initialised there). Returns how many windows took it.
    /// - `replace`: whatever is registered is revoked first: only when no drag can be over the window
    ///   (parked with an empty region, or the very moment it shows).
    /// - otherwise only windows with no target at all get ours: a target someone else holds (Chromium's)
    ///   is never revoked in the middle of a drag, or its drag picture would be left standing.
    pub fn register(app: &AppHandle, top: HWND, scale: f64, replace: bool) -> usize {
        let target: IDropTarget = Catcher { app: app.clone(), top, scale, files: Cell::new(false) }.into();
        let mut list = vec![top];
        unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: lparam is the Vec below, alive for the call.
            unsafe { (*(lparam.0 as *mut Vec<HWND>)).push(hwnd) };
            BOOL(1)
        }
        // SAFETY: our own live window; the callback only collects handles.
        let _ = unsafe { EnumChildWindows(Some(top), Some(each), LPARAM(&mut list as *mut Vec<HWND> as isize)) };
        let shield = HWND(SHIELD.load(Ordering::SeqCst) as *mut _);
        if !shield.is_invalid() {
            list.push(shield);
        }
        let mut n = 0;
        for hwnd in list {
            // SAFETY: our own windows, on the thread that owns them.
            unsafe {
                if replace {
                    let _ = RevokeDragDrop(hwnd);
                }
                match RegisterDragDrop(hwnd, &target) {
                    Ok(()) => n += 1,
                    Err(err) => log::debug!("ring: no drop target on a child: {err}"),
                }
            }
        }
        TARGET.with(|t| *t.borrow_mut() = Some(target));
        n
    }

    /// The shield: a plain window of ours over the ring while a drag is on, the one OLE finds under the
    /// cursor. Without it OLE found WebView2's render window, which lives in WebView2's own process: our
    /// target cannot be put on it, Chromium's (refusing) one was there, and the ring got no files (the
    /// log of 29.11: «under the cursor Chrome_RenderWidgetHostHWND», every key, now and then). Layered at
    /// alpha 1 of 255: nothing to see, yet it takes the drag; owned by the ring, so always above it.
    static SHIELD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    unsafe extern "system" fn shield_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, HTCLIENT, MA_NOACTIVATE, WM_MOUSEACTIVATE, WM_NCHITTEST};
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_NCHITTEST => LRESULT(HTCLIENT as isize),
            // SAFETY: the default handling of our own window's message.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    /// The shield over the ring at (left, top), `side` px, shown without the focus; made the first time
    /// (on the main thread, as the ring).
    pub fn shield_show(owner: HWND, left: i32, top: i32, side: i32) {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, HWND_TOPMOST, LWA_ALPHA, RegisterClassExW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        use windows::core::w;
        let mut hwnd = HWND(SHIELD.load(Ordering::SeqCst) as *mut _);
        // SAFETY: plain Win32 calls on the main thread; the class and the window are ours.
        unsafe {
            if hwnd.is_invalid() {
                let Ok(module) = GetModuleHandleW(None) else { return };
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(shield_proc),
                    hInstance: module.into(),
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    lpszClassName: w!("LuxMorphRingShield"),
                    ..Default::default()
                };
                RegisterClassExW(&class);
                match CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                    w!("LuxMorphRingShield"),
                    w!(""),
                    WS_POPUP,
                    left,
                    top,
                    side,
                    side,
                    Some(owner),
                    None,
                    Some(module.into()),
                    None,
                ) {
                    Ok(h) => {
                        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
                        SHIELD.store(h.0 as isize, Ordering::SeqCst);
                        hwnd = h;
                        log::info!("ring: shield made");
                    }
                    Err(err) => {
                        log::warn!("ring: no shield ({err}); drops go to the ring itself");
                        return;
                    }
                }
            }
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), left, top, side, side, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// The shield goes (from any thread): the ring under it takes clicks again.
    pub fn shield_hide() {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync};
        let hwnd = HWND(SHIELD.load(Ordering::SeqCst) as *mut _);
        if !hwnd.is_invalid() {
            // SAFETY: our own window; the async call never waits for its thread.
            let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
        }
    }
}

// ---------------------------------------------------------------- the hooks

/// Moved past the system's drag threshold from where the button went down.
fn past_threshold(x: i32, y: i32) -> bool {
    (x - DOWN_X.load(Ordering::Relaxed)).abs() > DRAG_W.load(Ordering::Relaxed) || (y - DOWN_Y.load(Ordering::Relaxed)).abs() > DRAG_H.load(Ordering::Relaxed)
}

#[cfg(windows)]
mod hooks {
    use super::*;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, GetSystemMetrics, HC_ACTION, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, SM_CXDRAG, SM_CYDRAG, SetWindowsHookExW,
        TranslateMessage, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    };

    const VK_TAB: u32 = 0x09;
    const VK_ESCAPE: u32 = 0x1B;

    pub fn run() {
        // SAFETY: plain Win32 calls on this thread; the hooks live as long as its message loop.
        unsafe {
            DRAG_W.store(GetSystemMetrics(SM_CXDRAG).max(1), Ordering::Relaxed);
            DRAG_H.store(GetSystemMetrics(SM_CYDRAG).max(1), Ordering::Relaxed);
            if let Err(err) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0) {
                log::warn!("ring: no mouse hook: {err}");
                return;
            }
            if let Err(err) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0) {
                log::warn!("ring: no keyboard hook (Tab and Esc will not reach the ring): {err}");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn held(vk: i32) -> bool {
        // SAFETY: a plain query of the key's state.
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && ON.load(Ordering::Relaxed) {
            // SAFETY: for HC_ACTION, lparam points at the event's MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let (x, y) = (info.pt.x, info.pt.y);
            match wparam.0 as u32 {
                WM_LBUTTONDOWN => {
                    DOWN.store(true, Ordering::Relaxed);
                    DOWN_X.store(x, Ordering::Relaxed);
                    DOWN_Y.store(y, Ordering::Relaxed);
                    FIRED.store(false, Ordering::Relaxed);
                    GONE_SENT.store(false, Ordering::Relaxed);
                }
                WM_MOUSEMOVE if DOWN.load(Ordering::Relaxed) => {
                    // VK_CONTROL, VK_MENU, VK_SHIFT
                    let key = keys_match(KEY.load(Ordering::Relaxed), held(0x11), held(0x12), held(0x10));
                    if !FIRED.load(Ordering::Relaxed) {
                        if key && past_threshold(x, y) {
                            FIRED.store(true, Ordering::Relaxed);
                            send(Ev::Show(x, y));
                        }
                    } else if !key && !GONE_SENT.load(Ordering::Relaxed) && SHOWN.load(Ordering::Relaxed) && !ENTERED.load(Ordering::Relaxed) {
                        GONE_SENT.store(true, Ordering::Relaxed);
                        send(Ev::KeyGone);
                    }
                }
                WM_LBUTTONUP => {
                    DOWN.store(false, Ordering::Relaxed);
                    if FIRED.swap(false, Ordering::Relaxed) {
                        send(Ev::Up);
                    }
                }
                // the wheel or the right button during the drag turn the ring over
                WM_MOUSEWHEEL | WM_RBUTTONDOWN if SHOWN.load(Ordering::Relaxed) && ENTERED.load(Ordering::Relaxed) => send(Ev::Flip),
                _ => {}
            }
        }
        // SAFETY: always pass the event on: the hook only listens.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    unsafe extern "system" fn keys(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && SHOWN.load(Ordering::Relaxed) && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
            // SAFETY: for HC_ACTION, lparam points at the event's KBDLLHOOKSTRUCT.
            let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            match info.vkCode {
                VK_TAB if ENTERED.load(Ordering::Relaxed) => send(Ev::Flip),
                VK_ESCAPE => send(Ev::Esc),
                _ => {}
            }
        }
        // SAFETY: always pass the event on: the hook only listens.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_is_the_systems() {
        DRAG_W.store(4, Ordering::Relaxed);
        DRAG_H.store(4, Ordering::Relaxed);
        DOWN_X.store(100, Ordering::Relaxed);
        DOWN_Y.store(100, Ordering::Relaxed);
        assert!(!past_threshold(103, 104));
        assert!(past_threshold(105, 100));
        assert!(past_threshold(100, 95));
    }

    #[test]
    fn the_key() {
        assert_eq!((key_code("ctrl"), key_code("alt"), key_code("shift"), key_code("nope")), (1, 2, 4, 1));
        assert_eq!((key_code("ctrl+shift"), key_code("ctrl+alt+shift")), (5, 7));
        assert_eq!((key_label(1), key_label(6), key_label(7)), ("Ctrl".into(), "Alt+Shift".into(), "Ctrl+Alt+Shift".into()));
        assert!(keys_match(4, false, false, true), "Shift alone");
        assert!(!keys_match(4, true, false, true), "Ctrl+Shift is not the ring's Shift");
        assert!(keys_match(3, true, true, false), "Ctrl+Alt");
        assert!(!keys_match(3, true, false, false), "only Ctrl of Ctrl+Alt");
    }

    #[test]
    fn the_ring_stays_on_the_monitor() {
        let m = Some((0, 0, 1920, 1080));
        assert_eq!(place(960, 540, 320, m), (800, 380), "centred on the cursor");
        assert_eq!(place(10, 10, 320, m), (0, 0), "pushed in from the corner");
        assert_eq!(place(1915, 1075, 320, m), (1600, 760));
        assert_eq!(place(-1000, 300, 320, Some((-1920, 0, 1920, 1080))), (-1160, 140), "a monitor on the left");
        assert_eq!(place(5, 5, 320, None), (-155, -155));
    }

    #[test]
    fn the_nudge_lands_on_the_pixel() {
        for (origin, size) in [(0, 1920), (0, 2560), (-1920, 3840), (0, 5760), (-2560, 6400)] {
            assert_eq!(absolute(origin, origin, size), 0);
            assert_eq!(absolute(origin + size - 1, origin, size), 65535);
            for px in (origin..origin + size).step_by(7) {
                let a = absolute(px, origin, size);
                // Windows maps 0–65535 back over the desktop's pixels
                let back = origin + ((i64::from(a) * i64::from(size - 1) + 32767) / 65535) as i32;
                assert_eq!(back, px, "{px} on {size} px from {origin}");
            }
        }
        assert_eq!(absolute(-5, 0, 1920), 0, "clamped");
    }
}
