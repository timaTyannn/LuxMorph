//! Small pieces of Windows: known folders, the folder and «Save as» dialogs, opening a folder in
//! Explorer, starting with Windows (the `Run` key), one running copy, the local time for file names.

use std::path::{Path, PathBuf};

/// The local time as «2026-11-28 14.32.05» (file names sort by it; no «:» in Windows names).
pub fn stamp() -> String {
    #[cfg(windows)]
    {
        // SAFETY: a plain call filling a SYSTEMTIME.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format_stamp(t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        s.to_string()
    }
}

pub fn format_stamp(y: u16, mo: u16, d: u16, h: u16, mi: u16, s: u16) -> String {
    format!("{y:04}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}")
}

// ------------------------------------------------------------------ known folders

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    Pictures,
    Documents,
    Downloads,
    Desktop,
    Videos,
}

impl Known {
    pub const ALL: [Known; 5] = [Known::Pictures, Known::Documents, Known::Downloads, Known::Desktop, Known::Videos];

    /// The folder's name as Explorer shows it, in the interface language.
    pub fn label(self) -> &'static str {
        use crate::i18n::t;
        match self {
            Known::Pictures => t("Изображения", "Pictures"),
            Known::Documents => t("Документы", "Documents"),
            Known::Downloads => t("Загрузки", "Downloads"),
            Known::Desktop => t("Рабочий стол", "Desktop"),
            Known::Videos => t("Видео", "Videos"),
        }
    }

    pub fn path(self) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
            let id = match self {
                Known::Pictures => &FOLDERID_Pictures,
                Known::Documents => &FOLDERID_Documents,
                Known::Downloads => &FOLDERID_Downloads,
                Known::Desktop => &FOLDERID_Desktop,
                Known::Videos => &FOLDERID_Videos,
            };
            // SAFETY: the returned string is freed with CoTaskMemFree after copying.
            unsafe {
                let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
                let s = p.to_string().ok();
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                s.map(PathBuf::from)
            }
        }
        #[cfg(not(windows))]
        None
    }
}

/// A path the way people say it: «Изображения\LuxMorph» for a known folder, the path itself otherwise.
pub fn human_path(path: &Path, known: &[(PathBuf, &str)]) -> String {
    for (base, label) in known {
        if let Ok(rest) = path.strip_prefix(base) {
            let rest = rest.to_string_lossy();
            return if rest.is_empty() { (*label).to_owned() } else { format!("{label}\\{rest}") };
        }
    }
    path.to_string_lossy().into_owned()
}

/// The known folders that exist here, for [`human_path`].
pub fn known_folders() -> Vec<(PathBuf, &'static str)> {
    Known::ALL.iter().filter_map(|k| k.path().map(|p| (p, k.label()))).collect()
}

// ------------------------------------------------------------------ dialogs and Explorer

/// Windows' folder dialog, modal to `owner`, starting at `start`. `None` = cancelled.
#[cfg(windows)]
pub fn pick_folder(owner: Option<windows::Win32::Foundation::HWND>, start: &Path) -> Result<Option<String>, String> {
    use windows::Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH},
    };
    use windows::core::HSTRING;
    // SAFETY: COM on the UI thread (an STA); the dialog is modal to `owner`.
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let opts = dlg.GetOptions().map_err(|e| e.to_string())?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).map_err(|e| e.to_string())?;
        if start.is_dir()
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None)
        {
            let _ = dlg.SetFolder(&item);
        }
        if dlg.Show(owner).is_err() {
            return Ok(None);
        }
        let item = dlg.GetResult().map_err(|e| e.to_string())?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|e| e.to_string())?;
        let out = p.to_string().map_err(|e| e.to_string())?;
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        Ok(Some(out))
    }
}

/// Windows' «Open» dialog: several files (or one, `multi` false), with a filter. Empty = cancelled.
#[cfg(windows)]
pub fn pick_files(owner: Option<windows::Win32::Foundation::HWND>, start: Option<&Path>, filter: &[(String, String)], multi: bool) -> Result<Vec<String>, String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
    use windows::core::{HSTRING, PCWSTR};
    let names: Vec<(HSTRING, HSTRING)> = filter.iter().map(|(n, s)| (HSTRING::from(n.as_str()), HSTRING::from(s.as_str()))).collect();
    let specs: Vec<COMDLG_FILTERSPEC> = names.iter().map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
    // SAFETY: COM on the UI thread; the strings outlive the calls that read them.
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let opts = dlg.GetOptions().map_err(|e| e.to_string())?;
        let extra = if multi { FOS_ALLOWMULTISELECT } else { Default::default() };
        dlg.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | extra).map_err(|e| e.to_string())?;
        if !specs.is_empty() {
            let _ = dlg.SetFileTypes(&specs);
        }
        if let Some(start) = start.filter(|s| s.is_dir())
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None)
        {
            let _ = dlg.SetFolder(&item);
        }
        if dlg.Show(owner).is_err() {
            return Ok(Vec::new());
        }
        let items = dlg.GetResults().map_err(|e| e.to_string())?;
        let n = items.GetCount().map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let item = items.GetItemAt(i).map_err(|e| e.to_string())?;
            let p = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|e| e.to_string())?;
            if let Ok(s) = p.to_string() {
                out.push(s);
            }
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        }
        Ok(out)
    }
}

/// Explorer with the file selected in its folder.
pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if !path.exists() {
            return Err(crate::i18n::t("Файла уже нет", "The file is gone").to_owned());
        }
        // explorer parses its own command line: the path in quotes after «/select,»
        std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn().map(drop).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Windows only".into())
    }
}

/// Opens a file in the program Windows has for it.
pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        use windows::core::{HSTRING, w};
        // SAFETY: a plain call with owned strings; > 32 means success.
        let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL) };
        if r.0 as isize > 32 { Ok(()) } else { Err(crate::i18n::t("Не открылось", "Could not open it").to_owned()) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Windows only".into())
    }
}

/// winget, the Windows package manager, is here (it is on Windows 10 1809+ and 11 through App Installer).
pub fn winget() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let p = local.join("Microsoft").join("WindowsApps").join("winget.exe");
    p.exists().then_some(p)
}

/// A console window of its own running `winget install Gyan.FFmpeg`: the person sees winget, its
/// agreement question and its end; LuxMorph looks for FFmpeg again when its window gets the focus.
pub fn install_ffmpeg() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let winget = winget().ok_or_else(|| crate::i18n::t("Нет winget: поставь «Установщик приложений» из Microsoft Store", "No winget: install «App Installer» from the Microsoft Store").to_owned())?;
        let title = crate::i18n::t("LuxMorph: установка FFmpeg", "LuxMorph: installing FFmpeg");
        let line = format!("start \"{title}\" cmd /k \"\"{}\" install --id Gyan.FFmpeg -e --source winget\"", winget.display());
        std::process::Command::new("cmd.exe").raw_arg(format!("/c {line}")).creation_flags(0x0800_0000).spawn().map(drop).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    Err("Windows only".into())
}

// ------------------------------------------------------------------ start with Windows

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "LuxMorph";

/// The command the `Run` key holds: this exe, quoted, started quietly into the tray.
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" --autostart", exe.display())
}

/// Turns «start with Windows» on (writing this exe's path) or off.
#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW};
    use windows::core::HSTRING;
    let mut key = HKEY::default();
    // SAFETY: the key is opened, used and closed here; the data outlives the calls.
    unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(RUN_KEY), None, KEY_SET_VALUE, &mut key).ok().map_err(|e| e.to_string())?;
        let result = if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let wide: Vec<u16> = autostart_command(&exe).encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
            RegSetValueExW(key, &HSTRING::from(RUN_VALUE), None, REG_SZ, Some(bytes)).ok()
        } else {
            let r = RegDeleteValueW(key, &HSTRING::from(RUN_VALUE));
            // already gone is fine
            if r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND { Ok(()) } else { r.ok() }
        };
        let _ = RegCloseKey(key);
        result.map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
pub fn set_autostart(_on: bool) -> Result<(), String> {
    Err("Windows only".into())
}

// ------------------------------------------------------------------ one running copy

/// Held for the app's lifetime: the named mutex that says «LuxMorph is running» and the event a
/// second launch sets to bring the settings up.
pub struct Instance {
    #[cfg(windows)]
    event: isize,
}

/// `Some` for the first copy. A second copy runs `before_poke` (it leaves its files for the first one),
/// pokes the first one (it opens its window) and gets `None`.
#[cfg(windows)]
pub fn single_instance(before_poke: impl FnOnce()) -> Option<Instance> {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    use windows::core::w;
    // SAFETY: named kernel objects; the handles stay open for the process's life on purpose.
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\LuxMorph.Running"));
        if mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            before_poke();
            if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, w!("Local\\LuxMorph.Show")) {
                let _ = SetEvent(ev);
            }
            return None;
        }
        let event = CreateEventW(None, false, false, w!("Local\\LuxMorph.Show")).map(|h| h.0 as isize).unwrap_or(0);
        Some(Instance { event })
    }
}

#[cfg(not(windows))]
pub fn single_instance(_before_poke: impl FnOnce()) -> Option<Instance> {
    Some(Instance {})
}

impl Instance {
    /// Calls `on_show` (on a thread of its own) each time a second copy is launched.
    pub fn listen(self, on_show: impl Fn() + Send + 'static) {
        #[cfg(windows)]
        {
            if self.event == 0 {
                return;
            }
            let raw = self.event;
            let spawned = std::thread::Builder::new().name("luxmorph-instance".into()).spawn(move || {
                use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
                use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
                let ev = HANDLE(raw as *mut _);
                loop {
                    // SAFETY: the event handle is never closed while the process runs.
                    if unsafe { WaitForSingleObject(ev, INFINITE) } != WAIT_OBJECT_0 {
                        break;
                    }
                    on_show();
                }
            });
            if let Err(err) = spawned {
                log::warn!("cannot watch for second launches: {err}");
            }
        }
        #[cfg(not(windows))]
        let _ = on_show;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_sort_and_have_no_colons() {
        assert_eq!(format_stamp(2026, 11, 28, 9, 5, 7), "2026-11-28 09.05.07");
        assert!(!format_stamp(2026, 1, 2, 3, 4, 5).contains(':'));
    }

    #[test]
    fn known_folders_read_like_explorer() {
        let known = vec![(PathBuf::from("C:\\Users\\u\\Pictures"), "Изображения"), (PathBuf::from("C:\\Users\\u\\Videos"), "Видео")];
        assert_eq!(human_path(Path::new("C:\\Users\\u\\Pictures\\LuxMorph"), &known), "Изображения\\LuxMorph");
        assert_eq!(human_path(Path::new("C:\\Users\\u\\Videos"), &known), "Видео");
        assert_eq!(human_path(Path::new("D:\\Shots"), &known), "D:\\Shots");
    }

    #[test]
    fn known_folders_exist_and_have_names() {
        // read-only: where Windows keeps «Pictures» and the rest
        let pictures = Known::Pictures.path().expect("Pictures");
        assert!(pictures.is_absolute());
        for k in Known::ALL {
            assert!(!k.label().is_empty());
        }
        assert!(known_folders().iter().any(|(p, _)| *p == pictures));
        let s = stamp();
        assert_eq!(s.len(), 19, "{s}");
        assert!(s.chars().enumerate().all(|(i, c)| match i {
            4 | 7 => c == '-',
            10 => c == ' ',
            13 | 16 => c == '.',
            _ => c.is_ascii_digit(),
        }), "{s}");
    }

    #[test]
    fn autostart_runs_quietly() {
        assert_eq!(autostart_command(Path::new("C:\\Apps\\LuxMorph.exe")), "\"C:\\Apps\\LuxMorph.exe\" --autostart");
    }
}
