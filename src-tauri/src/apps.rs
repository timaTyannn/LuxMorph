//! «Programs»: where LuxMorph's keys work. The settings say `all`, `except` (everywhere but the listed
//! programs) or `only` (just in them); the list holds exe names («photoshop.exe»).
//!
//! - The ring asks for the program the drag started in (the window under the press).
//! - The window's key follows the program in front: while it is one the key must not work in, the key
//!   is let go (so the program gets the keystroke itself) and taken back when it leaves.

use std::sync::RwLock;

use crate::settings::Settings;

/// The rule now in force (kept here so the hooks never wait for the settings file's lock).
static RULE: RwLock<(String, Vec<String>)> = RwLock::new((String::new(), Vec::new()));

/// Whether the keys work in program `exe` (None: one LuxMorph could not look into, an elevated one).
/// LuxMorph itself always counts as allowed.
pub fn allowed(mode: &str, apps: &[String], exe: Option<&str>) -> bool {
    if exe.is_some_and(|e| e.eq_ignore_ascii_case(&own_exe())) {
        return true;
    }
    let listed = exe.is_some_and(|e| apps.iter().any(|a| a.eq_ignore_ascii_case(e)));
    match mode {
        "except" => !listed,
        "only" => listed,
        _ => true,
    }
}

/// The settings' rule becomes the one in force.
pub fn configure(s: &Settings) {
    if let Ok(mut r) = RULE.write() {
        *r = (s.apps_mode.clone(), s.apps.clone());
    }
}

/// The rule in force for `exe`.
pub fn allowed_now(exe: Option<&str>) -> bool {
    RULE.read().map(|r| allowed(&r.0, &r.1, exe)).unwrap_or(true)
}

/// Every program can have the keys: nothing to look up.
pub fn everywhere() -> bool {
    RULE.read().map(|r| r.0 != "except" && r.0 != "only").unwrap_or(true)
}

/// «C:\Program Files\Adobe\Photoshop.exe» → «photoshop.exe».
pub fn exe_name(path: &str) -> String {
    path.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("").trim().to_lowercase()
}

fn own_exe() -> String {
    std::env::current_exe().ok().map(|p| exe_name(&p.to_string_lossy())).unwrap_or_else(|| "luxmorph.exe".into())
}

/// A program with a window open now (for «Add»): its exe and one of its window titles.
#[derive(Clone, Debug, serde::Serialize, PartialEq, Eq)]
pub struct Running {
    pub exe: String,
    pub title: String,
}

#[cfg(windows)]
pub use imp::{exe_at, running, start};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    use tauri::{AppHandle, Manager};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EnumChildWindows, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongPtrW,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, MSG, TranslateMessage, WINEVENT_OUTOFCONTEXT, WS_EX_TOOLWINDOW, WindowFromPoint,
    };
    use windows::core::{BOOL, PWSTR};

    static APP: OnceLock<AppHandle> = OnceLock::new();
    /// The window's key is let go for the program in front.
    static HELD_BACK: AtomicBool = AtomicBool::new(false);
    static LAST: Mutex<Option<String>> = Mutex::new(None);

    fn pid_of(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: a plain query into our own u32.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        pid
    }

    /// The exe of the program that owns `hwnd`, lower-case; None when Windows does not tell (elevated).
    /// A Store app's window belongs to ApplicationFrameHost.exe: the app is the process of its first
    /// child window of another process (as LuxShot does, 29.11).
    pub fn exe_of(hwnd: HWND) -> Option<String> {
        let pid = pid_of(hwnd);
        let exe = exe_of_pid(pid)?;
        if exe != "applicationframehost.exe" {
            return Some(exe);
        }
        Some(app_inside(hwnd, pid).and_then(exe_of_pid).unwrap_or(exe))
    }

    /// The process of the first child window that is not the frame's own.
    fn app_inside(frame: HWND, frame_pid: u32) -> Option<u32> {
        struct Find {
            frame_pid: u32,
            found: Option<u32>,
        }
        unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
            // SAFETY: `data` is the `Find` below, alive for the whole enumeration.
            let find = unsafe { &mut *(data.0 as *mut Find) };
            let pid = pid_of(hwnd);
            if pid != 0 && pid != find.frame_pid {
                find.found = Some(pid);
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut find = Find { frame_pid, found: None };
        // SAFETY: the callback only reads windows and writes `find`, which outlives the call.
        let _ = unsafe { EnumChildWindows(Some(frame), Some(each), LPARAM(&mut find as *mut Find as isize)) };
        find.found
    }

    fn exe_of_pid(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: limited query rights only; the process handle is closed before leaving.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            ok.then(|| exe_name(&String::from_utf16_lossy(&buf[..len as usize])))
        }
    }

    /// The program whose window is under a screen point (the ring: where the drag started).
    pub fn exe_at(x: i32, y: i32) -> Option<String> {
        // SAFETY: plain window queries.
        let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        if root.is_invalid() { None } else { exe_of(root) }
    }

    /// The programs with a window on the desktop now, by exe, without LuxMorph; sorted.
    pub fn running() -> Vec<Running> {
        unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: lparam is the Vec below, alive for the call; the rest are plain queries.
            unsafe {
                let list = &mut *(lparam.0 as *mut Vec<HWND>);
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
                if IsWindowVisible(hwnd).as_bool()
                    && GetWindow(hwnd, GW_OWNER).map_or(true, |o| o.is_invalid())
                    && ex & WS_EX_TOOLWINDOW.0 == 0
                    && cloaked == 0
                    && GetWindowTextLengthW(hwnd) > 0
                {
                    list.push(hwnd);
                }
            }
            BOOL(1)
        }
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: the callback only collects handles into the Vec.
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut windows as *mut Vec<HWND> as isize)) };
        let own = own_exe();
        let mut out: Vec<Running> = Vec::new();
        for hwnd in windows {
            let Some(exe) = exe_of(hwnd) else { continue };
            if exe == own || out.iter().any(|r| r.exe == exe) {
                continue;
            }
            let mut buf = [0u16; 256];
            // SAFETY: our buffer, its length given.
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
            out.push(Running { exe, title: String::from_utf16_lossy(&buf[..n]) });
        }
        out.sort_by(|a, b| a.exe.cmp(&b.exe));
        out
    }

    /// Watches the program in front (a WinEvent hook on its own thread) for the window's key.
    pub fn start(app: AppHandle) {
        if APP.set(app).is_err() {
            return;
        }
        if let Err(err) = std::thread::Builder::new().name("luxmorph-apps".into()).spawn(|| {
            // SAFETY: the hook lives as long as this thread's message loop.
            unsafe {
                let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
                if hook.is_invalid() {
                    log::warn!("apps: cannot watch the program in front; the window's key works everywhere");
                    return;
                }
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }) {
            log::warn!("apps: no watcher thread: {err}");
        }
    }

    unsafe extern "system" fn front_changed(_hook: HWINEVENTHOOK, _event: u32, hwnd: HWND, _object: i32, _child: i32, _thread: u32, _time: u32) {
        follow(hwnd);
    }

    /// The program in front decides whether the window's key is held back.
    fn follow(hwnd: HWND) {
        let Some(app) = APP.get() else { return };
        let exe = exe_of(hwnd);
        let hold = !allowed_now(exe.as_deref());
        if let Ok(mut last) = LAST.lock() {
            *last = exe.clone();
        }
        if HELD_BACK.swap(hold, Ordering::SeqCst) != hold {
            log::info!("apps: the window's key {} for {}", if hold { "let go" } else { "taken back" }, exe.as_deref().unwrap_or("an unknown program"));
            let key = app.state::<crate::settings::Store>().get().key_open;
            app.state::<crate::hotkeys::Hotkeys>().hold_back(app, hold, &key);
        }
    }

    /// The rule changed: the program in front now is looked at again.
    pub fn recheck() {
        // SAFETY: a plain query.
        let hwnd = unsafe { GetForegroundWindow() };
        follow(hwnd);
    }
}

#[cfg(windows)]
pub use imp::recheck;

#[cfg(not(windows))]
pub fn recheck() {}

#[cfg(not(windows))]
pub fn exe_at(_x: i32, _y: i32) -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn running() -> Vec<Running> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_rule() {
        let apps = list(&["photoshop.exe", "cs2.exe"]);
        assert!(allowed("all", &apps, Some("photoshop.exe")));
        assert!(!allowed("except", &apps, Some("Photoshop.EXE")), "names in any case");
        assert!(allowed("except", &apps, Some("explorer.exe")));
        assert!(allowed("only", &apps, Some("cs2.exe")));
        assert!(!allowed("only", &apps, Some("explorer.exe")));
        assert!(allowed("except", &apps, None), "an unknown program is not on the list");
        assert!(!allowed("only", &apps, None));
        assert!(allowed("only", &[], Some(&own_exe())), "LuxMorph itself always");
    }

    #[test]
    fn exe_names() {
        assert_eq!(exe_name(r#""C:\Program Files\Adobe\Photoshop.exe""#), "photoshop.exe");
        assert_eq!(exe_name("D:/games/cs2.exe "), "cs2.exe");
        assert_eq!(exe_name("Telegram.exe"), "telegram.exe");
    }
}
