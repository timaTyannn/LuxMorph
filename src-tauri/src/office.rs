//! Documents through Microsoft Office, by COM automation (late bound, as a script would):
//! Word → PDF / DOCX (and a PDF → DOCX: Word converts it), Excel → PDF, PowerPoint → PDF.
//!
//! An instance of its own, hidden. An Office program the person already has open is never closed:
//! only a process that appeared for LuxMorph is quit at the end, or killed when a call hangs (a dialog
//! nobody sees) or the job is cancelled. Everything here runs on the job's own COM (STA) thread.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::formats::{Kind, Office};
use crate::i18n::t;

/// A protected file fails at once instead of asking for its password.
const WRONG_PASSWORD: &str = "luxmorph-no-password";

impl Office {
    pub fn progid(self) -> &'static str {
        match self {
            Office::Word => "Word.Application",
            Office::Excel => "Excel.Application",
            Office::PowerPoint => "PowerPoint.Application",
        }
    }

    pub fn exe(self) -> &'static str {
        match self {
            Office::Word => "winword.exe",
            Office::Excel => "excel.exe",
            Office::PowerPoint => "powerpnt.exe",
        }
    }
}

/// The Office programs registered on this PC.
pub fn installed() -> BTreeSet<Office> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW};
        use windows::core::HSTRING;
        Office::ALL
            .into_iter()
            .filter(|o| {
                let mut key = HKEY::default();
                // SAFETY: the key is opened and closed here.
                unsafe {
                    let ok = RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(format!("{}\\CurVer", o.progid())), None, KEY_READ, &mut key).is_ok();
                    if ok {
                        let _ = RegCloseKey(key);
                    }
                    ok
                }
            })
            .collect()
    }
    #[cfg(not(windows))]
    BTreeSet::new()
}

/// A short line for an Office failure.
pub fn error_line(text: &str) -> String {
    let low = text.to_lowercase();
    if low.contains("password") || low.contains("парол") {
        t("Файл под паролем", "The file is password-protected").into()
    } else if low.contains("0x800706ba") || low.contains("0x80010108") || low.contains("rpc") {
        t("Office закрылся, не доделав", "Office closed before it finished").into()
    } else {
        t("Office не справился с этим файлом", "Office could not convert this file").into()
    }
}

/// The processes of an exe now.
pub fn pids(exe: &str) -> BTreeSet<u32> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
        let mut out = BTreeSet::new();
        // SAFETY: a snapshot walked and closed here.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    out.insert(e.th32ProcessID);
                }
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        BTreeSet::new()
    }
}

pub fn kill(pid: u32) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        // SAFETY: a handle opened, used and closed here.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// The processes that started for this job; shared with the thread that may have to kill them.
#[derive(Clone, Default)]
pub struct Ours(Arc<Mutex<BTreeMap<Office, BTreeSet<u32>>>>);

impl Ours {
    pub fn kill_all(&self) {
        if let Ok(mut m) = self.0.lock() {
            for (app, set) in m.iter() {
                for pid in set {
                    log::info!("office: killing {} {pid}", app.name());
                    kill(*pid);
                }
            }
            m.clear();
        }
    }

    fn set(&self, app: Office, set: BTreeSet<u32>) {
        if let Ok(mut m) = self.0.lock() {
            m.insert(app, set);
        }
    }

    fn mine(&self, app: Office) -> bool {
        self.0.lock().map(|m| m.get(&app).is_some_and(|s| !s.is_empty())).unwrap_or(false)
    }
}

#[cfg(windows)]
pub use com::Session;

#[cfg(windows)]
mod com {
    use super::*;
    use std::mem::ManuallyDrop;
    use windows::Win32::Foundation::VARIANT_BOOL;
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
        DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO, IDispatch,
    };
    use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
    use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_I4, VariantClear};
    use windows::core::{BSTR, GUID, HSTRING, PCWSTR};

    /// A VARIANT that clears itself.
    pub struct Var(VARIANT);

    impl Drop for Var {
        fn drop(&mut self) {
            // SAFETY: our own VARIANT, initialised (zeroed = VT_EMPTY at worst).
            unsafe {
                let _ = VariantClear(&mut self.0);
            }
        }
    }

    impl Var {
        fn empty() -> Var {
            Var(VARIANT::default())
        }

        pub fn str(s: &str) -> Var {
            let mut v = VARIANT::default();
            // SAFETY: writing the active member and its tag together.
            unsafe {
                let inner = &mut *v.Anonymous.Anonymous;
                inner.vt = VT_BSTR;
                inner.Anonymous.bstrVal = ManuallyDrop::new(BSTR::from(s));
            }
            Var(v)
        }

        pub fn int(n: i32) -> Var {
            let mut v = VARIANT::default();
            // SAFETY: as above.
            unsafe {
                let inner = &mut *v.Anonymous.Anonymous;
                inner.vt = VT_I4;
                inner.Anonymous.lVal = n;
            }
            Var(v)
        }

        pub fn bool(b: bool) -> Var {
            let mut v = VARIANT::default();
            // SAFETY: as above.
            unsafe {
                let inner = &mut *v.Anonymous.Anonymous;
                inner.vt = VT_BOOL;
                inner.Anonymous.boolVal = VARIANT_BOOL(if b { -1 } else { 0 });
            }
            Var(v)
        }

        fn dispatch(&self) -> Option<IDispatch> {
            // SAFETY: reading the member the tag says is active.
            unsafe {
                let inner = &*self.0.Anonymous.Anonymous;
                if inner.vt == VT_DISPATCH { (*inner.Anonymous.pdispVal).clone() } else { None }
            }
        }
    }

    /// An automation object.
    #[derive(Clone)]
    pub struct Disp(IDispatch);

    impl Disp {
        /// The ids of a member and of its named arguments.
        fn ids(&self, names: &[&str]) -> Result<Vec<i32>, String> {
            let wide: Vec<HSTRING> = names.iter().map(|n| HSTRING::from(*n)).collect();
            let ptrs: Vec<PCWSTR> = wide.iter().map(|h| PCWSTR(h.as_ptr())).collect();
            let mut ids = vec![0i32; names.len()];
            // SAFETY: the names live through the call; ids has room for each.
            unsafe { self.0.GetIDsOfNames(&GUID::zeroed(), ptrs.as_ptr(), ptrs.len() as u32, 0x0400, ids.as_mut_ptr()) }.map_err(|e| format!("{}: {e}", names[0]))?;
            Ok(ids)
        }

        /// Calls `name` with named arguments (Office takes every argument by its name).
        fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, named: Vec<(&str, Var)>) -> Result<Var, String> {
            let put = flags == DISPATCH_PROPERTYPUT;
            let mut names = vec![name];
            if !put {
                names.extend(named.iter().map(|(n, _)| *n));
            }
            let ids = self.ids(&names)?;
            let (mut arg_ids, mut args): (Vec<i32>, Vec<VARIANT>) = (ids[1..].to_vec(), Vec::new());
            // the values move into the array (cleared below, once)
            for (_, v) in named {
                let v = ManuallyDrop::new(v);
                // SAFETY: a bitwise move out of a value that will not be dropped.
                args.push(unsafe { std::ptr::read(&v.0) });
            }
            if put {
                arg_ids = vec![DISPID_PROPERTYPUT];
            }
            let params = DISPPARAMS { rgvarg: args.as_mut_ptr(), rgdispidNamedArgs: arg_ids.as_mut_ptr(), cArgs: args.len() as u32, cNamedArgs: arg_ids.len() as u32 };
            let mut result = Var::empty();
            let mut info = EXCEPINFO::default();
            // SAFETY: the parameters and the result live through the call.
            let r = unsafe { self.0.Invoke(ids[0], &GUID::zeroed(), 0x0400, flags, &params, Some(&mut result.0), Some(&mut info), None) };
            for a in &mut args {
                // SAFETY: each argument once.
                unsafe {
                    let _ = VariantClear(a);
                }
            }
            r.map_err(|e| {
                let why = info.bstrDescription.to_string();
                if why.is_empty() { format!("{name}: {e}") } else { format!("{name}: {why} ({e})") }
            })?;
            Ok(result)
        }

        fn get(&self, name: &str) -> Result<Disp, String> {
            self.invoke(name, DISPATCH_PROPERTYGET, Vec::new())?.dispatch().map(Disp).ok_or_else(|| format!("{name}: not an object"))
        }

        fn put(&self, name: &str, v: Var) -> Result<(), String> {
            self.invoke(name, DISPATCH_PROPERTYPUT, vec![("", v)]).map(drop)
        }

        fn call(&self, name: &str, named: Vec<(&str, Var)>) -> Result<Var, String> {
            self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, named)
        }

        fn call_obj(&self, name: &str, named: Vec<(&str, Var)>) -> Result<Disp, String> {
            self.call(name, named)?.dispatch().map(Disp).ok_or_else(|| format!("{name}: no object"))
        }
    }

    /// One job's Office programs, on the job's COM thread: started when first needed, quit at the end.
    pub struct Session {
        apps: BTreeMap<Office, Disp>,
        pub ours: Ours,
        com: bool,
    }

    impl Session {
        pub fn new(ours: Ours) -> Session {
            // SAFETY: this thread's COM, undone in Drop.
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            Session { apps: BTreeMap::new(), ours, com }
        }

        fn app(&mut self, app: Office) -> Result<Disp, String> {
            if let Some(d) = self.apps.get(&app) {
                return Ok(d.clone());
            }
            if !installed().contains(&app) {
                return Err(format!("{} {}", t("Нет", "No"), app.name()));
            }
            let before = pids(app.exe());
            // SAFETY: plain COM calls on this STA thread.
            let disp: IDispatch = unsafe {
                let clsid = CLSIDFromProgID(&HSTRING::from(app.progid())).map_err(|e| e.to_string())?;
                CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER).map_err(|e| format!("{}: {e}", app.name()))?
            };
            let d = Disp(disp);
            // empty: it was open already (PowerPoint keeps one), never quit it
            let mine: BTreeSet<u32> = pids(app.exe()).difference(&before).copied().collect();
            log::info!("office: {} {}", app.name(), if mine.is_empty() { "was already running".to_owned() } else { format!("started for us ({mine:?})") });
            self.ours.set(app, mine);
            match app {
                Office::Word => {
                    let _ = d.put("Visible", Var::bool(false));
                    let _ = d.put("DisplayAlerts", Var::int(0)); // wdAlertsNone
                }
                Office::Excel => {
                    let _ = d.put("Visible", Var::bool(false));
                    let _ = d.put("DisplayAlerts", Var::bool(false));
                }
                // PowerPoint refuses to hide its window; it opens files without one instead
                Office::PowerPoint => {
                    let _ = d.put("DisplayAlerts", Var::int(1)); // ppAlertsNone
                }
            }
            self.apps.insert(app, d.clone());
            Ok(d)
        }

        /// `src` (`kind`) → `dst` as `to` (pdf | docx).
        pub fn convert(&mut self, src: &Path, dst: &Path, kind: Kind, to: &str) -> Result<(), String> {
            let (s, o) = (src.to_string_lossy().into_owned(), dst.to_string_lossy().into_owned());
            match kind {
                // Word: a document → PDF or DOCX, a PDF → DOCX
                Kind::Doc | Kind::Pdf => {
                    let word = self.app(Office::Word)?;
                    let doc = word.get("Documents")?.call_obj(
                        "Open",
                        vec![
                            ("FileName", Var::str(&s)),
                            ("ConfirmConversions", Var::bool(false)),
                            ("ReadOnly", Var::bool(true)),
                            ("AddToRecentFiles", Var::bool(false)),
                            ("PasswordDocument", Var::str(WRONG_PASSWORD)),
                            ("Visible", Var::bool(false)),
                        ],
                    )?;
                    let r = if to == "pdf" {
                        doc.call("ExportAsFixedFormat", vec![("OutputFileName", Var::str(&o)), ("ExportFormat", Var::int(17))]) // wdExportFormatPDF
                    } else {
                        doc.call("SaveAs2", vec![("FileName", Var::str(&o)), ("FileFormat", Var::int(16))]) // wdFormatXMLDocument
                    };
                    let _ = doc.call("Close", vec![("SaveChanges", Var::int(0))]);
                    r.map(drop)
                }
                Kind::Sheet => {
                    let excel = self.app(Office::Excel)?;
                    let book = excel.get("Workbooks")?.call_obj(
                        "Open",
                        vec![("Filename", Var::str(&s)), ("UpdateLinks", Var::int(0)), ("ReadOnly", Var::bool(true)), ("Password", Var::str(WRONG_PASSWORD)), ("AddToMru", Var::bool(false))],
                    )?;
                    let r = book.call("ExportAsFixedFormat", vec![("Type", Var::int(0)), ("Filename", Var::str(&o))]); // xlTypePDF
                    let _ = book.call("Close", vec![("SaveChanges", Var::bool(false))]);
                    r.map(drop)
                }
                Kind::Slides => {
                    let ppt = self.app(Office::PowerPoint)?;
                    // MsoTriState: -1 true, 0 false
                    let pres = ppt.get("Presentations")?.call_obj("Open", vec![("FileName", Var::str(&s)), ("ReadOnly", Var::int(-1)), ("Untitled", Var::int(0)), ("WithWindow", Var::int(0))])?;
                    let r = pres.call("SaveAs", vec![("FileName", Var::str(&o)), ("FileFormat", Var::int(32))]); // ppSaveAsPDF
                    let _ = pres.call("Close", Vec::new());
                    r.map(drop)
                }
                _ => Err(t("Это не документ", "This is not a document").into()),
            }
        }

        /// Quits the programs that started for us; leaves the rest alone.
        pub fn close(&mut self) {
            for (app, d) in std::mem::take(&mut self.apps) {
                if self.ours.mine(app) {
                    let named = if app == Office::Word { vec![("SaveChanges", Var::int(0))] } else { Vec::new() };
                    if let Err(e) = d.call("Quit", named) {
                        log::info!("office: {} did not quit: {e}", app.name());
                    }
                }
            }
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            self.close();
            if self.com {
                // SAFETY: matches the CoInitializeEx of `new` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_for_failures() {
        assert_eq!(error_line("Open: The password is incorrect"), crate::i18n::t("Файл под паролем", "The file is password-protected"));
        assert_eq!(error_line("Open: Неверный пароль"), crate::i18n::t("Файл под паролем", "The file is password-protected"));
        assert_eq!(error_line("Quit: The RPC server is unavailable (0x800706BA)"), crate::i18n::t("Office закрылся, не доделав", "Office closed before it finished"));
        assert_eq!(error_line("whatever"), crate::i18n::t("Office не справился с этим файлом", "Office could not convert this file"));
    }

    #[test]
    fn processes_are_listed() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().into_owned();
        assert!(pids(&name).contains(&std::process::id()), "this test's own process is seen");
        assert!(pids("surely-not-running-luxmorph.exe").is_empty());
        let _ = installed();
    }

    /// Word on this PC, when there is one: an RTF made, turned into a PDF and a DOCX.
    #[cfg(windows)]
    #[test]
    #[ignore = "starts Word; run with `cargo test -- --ignored` on a PC with Office"]
    fn word_converts_when_installed() {
        if !installed().contains(&Office::Word) {
            eprintln!("no Word: skipped");
            return;
        }
        let d = std::env::temp_dir().join(format!("luxmorph-word-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let rtf = d.join("note.rtf");
        std::fs::write(&rtf, "{\\rtf1\\ansi Hello from LuxMorph.\\par}").unwrap();
        let before = pids("winword.exe");
        let mut s = Session::new(Ours::default());
        s.convert(&rtf, &d.join("note.pdf"), Kind::Doc, "pdf").unwrap();
        s.convert(&rtf, &d.join("note.docx"), Kind::Doc, "docx").unwrap();
        drop(s);
        assert!(d.join("note.pdf").metadata().unwrap().len() > 500);
        assert!(d.join("note.docx").metadata().unwrap().len() > 500);
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(pids("winword.exe").is_subset(&before), "our Word is gone, the person's stays");
        let _ = std::fs::remove_dir_all(&d);
    }
}
