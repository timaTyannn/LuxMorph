//! Updates from GitHub (the owner, 29.11: a button so the app notices a new release on GitHub and takes
//! it from there; the same in LuxShot and the apps after it).
//!
//! - Check: `GET api.github.com/repos/timaTyannn/LuxMorph/releases/latest`, User-Agent «LuxMorph-updater»,
//!   no token, nothing about the person. The tag `vX.Y.Z` is compared with this build's version.
//! - The file: the release's portable `LuxMorph-<version>-windows-x64.exe`, checked against the
//!   asset's `digest` (sha256, computed by Windows' BCrypt) before anything is replaced. No digest, or
//!   another one: nothing is installed.
//! - Install, without an installer: the download lands next to the running exe as
//!   `<name>.download.exe`; the running exe is renamed to `<name>.old.exe` (Windows lets a running exe
//!   be renamed) and the download takes its name. The installer's «Apps» entry gets the new version.
//!   The new exe starts with `--after-update <pid>`: it waits for this one to exit before it takes the
//!   single-instance lock. Leftover `.old.exe` / `.download.exe` files go at the next start.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

pub const REPO: &str = "timaTyannn/LuxMorph";
/// To the window: `{phase: "download", percent} | {phase: "verify"} | {phase: "restart"} | {phase: "error", message}`.
pub const EVENT: &str = "luxmorph://update";
/// The flag the new exe is started with: the old one's process id follows it.
pub const AFTER_UPDATE: &str = "--after-update";
const USER_AGENT: &str = "LuxMorph-updater";

/// Where a download's body goes, piece by piece, with the full length when the server tells it.
type Sink<'a> = dyn FnMut(&[u8], Option<u64>) -> Result<(), String> + 'a;

/// `X.Y.Z` as numbers (a leading `v` and a `-suffix` are ignored).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

pub fn version(s: &str) -> Option<Version> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = Version(parts.next()??, parts.next().unwrap_or(Some(0))?, parts.next().unwrap_or(Some(0))?);
    parts.next().is_none().then_some(v)
}

/// The latest release, as far as an update needs it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Release {
    pub version: String,
    /// The release's page (its notes).
    pub page: String,
    pub asset: String,
    pub url: String,
    pub size: u64,
    /// Lower-case hex; None when GitHub gave no digest (then nothing is installed).
    pub sha256: Option<String>,
}

/// What the window shows after a check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub page: String,
    pub size: u64,
}

/// The portable exe's name for a version.
pub fn asset_name(version: &str) -> String {
    format!("LuxMorph-{version}-windows-x64.exe")
}

/// «sha256:AB12…» → «ab12…» (64 hex digits), anything else None.
pub fn digest_hex(digest: &str) -> Option<String> {
    let hex = digest.trim().strip_prefix("sha256:")?.to_ascii_lowercase();
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

/// GitHub's `releases/latest` answer → the release and its portable exe.
pub fn parse_latest(json: &str) -> Result<Release, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("GitHub's answer is not JSON: {e}"))?;
    let tag = v.get("tag_name").and_then(Value::as_str).ok_or("GitHub's answer has no tag")?;
    let ver = version(tag).ok_or_else(|| format!("the tag «{tag}» is not a version"))?;
    let shown = format!("{}.{}.{}", ver.0, ver.1, ver.2);
    let want = asset_name(&shown);
    let asset = v
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|x| x.get("name").and_then(Value::as_str) == Some(want.as_str())))
        .ok_or_else(|| crate::i18n::t("В выпуске нет переносного exe", "The release has no portable exe").to_owned())?;
    Ok(Release {
        version: shown,
        page: v.get("html_url").and_then(Value::as_str).unwrap_or_default().to_owned(),
        asset: want,
        url: asset.get("browser_download_url").and_then(Value::as_str).unwrap_or_default().to_owned(),
        size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
        sha256: asset.get("digest").and_then(Value::as_str).and_then(digest_hex),
    })
}

/// The check's answer for this build.
pub fn compare(current: &str, r: &Release) -> Check {
    let newer = match (version(&r.version), version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    };
    Check { current: current.to_owned(), latest: r.version.clone(), newer, page: r.page.clone(), size: r.size }
}

/// `<dir>\<stem>.download.exe` and `<dir>\<stem>.old.exe` beside the running exe.
pub fn side_names(exe: &Path) -> (PathBuf, PathBuf) {
    let stem = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "LuxMorph".into());
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    (dir.join(format!("{stem}.download.exe")), dir.join(format!("{stem}.old.exe")))
}

/// The process id after `--after-update`, if this start follows an update.
pub fn after_update_pid(args: &[String]) -> Option<u32> {
    let i = args.iter().position(|a| a == AFTER_UPDATE)?;
    args.get(i + 1)?.parse().ok()
}

/// Asks GitHub for the latest release.
pub fn latest() -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut body = Vec::new();
    net::get(&url, "application/vnd.github+json", &mut |chunk, _| {
        body.extend_from_slice(chunk);
        Ok(())
    })?;
    parse_latest(&String::from_utf8_lossy(&body))
}

/// Downloads `r` next to `exe` as `<stem>.download.exe`, checking its sha256; returns the file.
/// `progress` gets 0..=100.
pub fn download(r: &Release, exe: &Path, progress: &mut dyn FnMut(u32)) -> Result<PathBuf, String> {
    let Some(want) = r.sha256.clone() else {
        return Err(crate::i18n::t("GitHub не дал контрольную сумму файла: обновление не ставится", "GitHub gave no checksum for the file: the update is not installed").into());
    };
    let (dl, _) = side_names(exe);
    let _ = std::fs::remove_file(&dl);
    let mut file = std::fs::File::create(&dl).map_err(|e| format!("{} ({e})", crate::i18n::t("Нельзя записать рядом с программой", "Cannot write next to the app")))?;
    let mut hash = sha::Sha256::new()?;
    let mut got: u64 = 0;
    let mut last = u32::MAX;
    let result = net::get(&r.url, "application/octet-stream", &mut |chunk, total| {
        use std::io::Write;
        file.write_all(chunk).map_err(|e| e.to_string())?;
        hash.update(chunk)?;
        got += chunk.len() as u64;
        let all = total.filter(|t| *t > 0).unwrap_or(r.size.max(1));
        let pct = ((got * 100) / all.max(1)).min(100) as u32;
        if pct != last {
            last = pct;
            progress(pct);
        }
        Ok(())
    });
    drop(file);
    if let Err(err) = result {
        let _ = std::fs::remove_file(&dl);
        return Err(err);
    }
    let have = hash.finish()?;
    if have != want {
        let _ = std::fs::remove_file(&dl);
        log::warn!("update: sha256 {have} is not GitHub's {want}");
        return Err(crate::i18n::t("Файл не совпал с контрольной суммой GitHub: обновление не ставится", "The file does not match GitHub's checksum: the update is not installed").into());
    }
    Ok(dl)
}

/// The download takes the running exe's place (that one becomes `.old.exe`); undone on a failure.
pub fn swap(exe: &Path, dl: &Path) -> Result<(), String> {
    let (_, old) = side_names(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("{} ({e})", crate::i18n::t("Нельзя заменить программу", "Cannot replace the app")))?;
    if let Err(e) = std::fs::rename(dl, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("{} ({e})", crate::i18n::t("Нельзя заменить программу", "Cannot replace the app")));
    }
    Ok(())
}

/// Leftovers of an update beside `exe`.
pub fn sweep(exe: &Path) {
    let (dl, old) = side_names(exe);
    for f in [old, dl] {
        if f.exists() {
            match std::fs::remove_file(&f) {
                Ok(()) => log::info!("update: removed {}", f.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()),
                Err(err) => log::warn!("update: cannot remove a leftover: {err}"),
            }
        }
    }
}

/// The installer's entry in «Apps» shows the new version (only when this exe is the installed one).
pub fn note_version(exe: &Path, version: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW};
        use windows::core::w;
        let Some(dir) = exe.parent() else { return };
        // SAFETY: plain registry calls on a key we open and close here; buffers are ours.
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LuxMorph"), Some(0), KEY_QUERY_VALUE | KEY_SET_VALUE, &mut key).is_err() {
                return;
            }
            let mut buf = [0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            let read = RegGetValueW(key, None, w!("UninstallString"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len));
            let uninstall = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1).min(buf.len())]);
            let ours = read.is_ok() && uninstall.trim_matches('"').to_lowercase().starts_with(&dir.to_string_lossy().to_lowercase());
            if ours {
                let value: Vec<u16> = version.encode_utf16().chain([0]).collect();
                let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2);
                if RegSetValueExW(key, w!("DisplayVersion"), Some(0), REG_SZ, Some(bytes)).is_ok() {
                    log::info!("update: the «Apps» entry says {version}");
                }
            }
            let _ = RegCloseKey(key);
        }
    }
    #[cfg(not(windows))]
    let _ = (exe, version);
}

/// Waits (at most `limit`) for the process that started this one to exit.
pub fn wait_exit(pid: u32, limit: std::time::Duration) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        // SAFETY: a handle to wait on, closed after.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(h, limit.as_millis().min(u128::from(u32::MAX)) as u32);
                let _ = CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (pid, limit);
}

#[cfg(windows)]
mod net {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_FLAG_NUMBER64, WINHTTP_QUERY_STATUS_CODE,
        WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows::core::{HSTRING, PCWSTR};

    /// A WinHTTP handle closed on drop.
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: our own handle, closed once.
                let _ = unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    /// «https://host/path?q» → (host, path); https only.
    pub fn split(url: &str) -> Result<(String, String), String> {
        let rest = url.strip_prefix("https://").ok_or("only https addresses")?;
        let (host, path) = rest.find('/').map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
        if host.is_empty() {
            return Err("no host".into());
        }
        Ok((host.to_owned(), path.to_owned()))
    }

    /// GET `url` (redirects followed by WinHTTP); each piece of the body goes to `sink` with the full
    /// length when the server tells it.
    use super::Sink;

    pub fn get(url: &str, accept: &str, sink: &mut Sink) -> Result<(), String> {
        let (host, path) = split(url)?;
        let offline = || crate::i18n::t("Нет связи с GitHub", "No connection to GitHub").to_owned();
        // SAFETY: WinHTTP calls on handles that live in the guards below; buffers are ours.
        unsafe {
            let session = Handle(WinHttpOpen(&HSTRING::from(super::USER_AGENT), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
            if session.0.is_null() {
                return Err(offline());
            }
            let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 60_000);
            let connect = Handle(WinHttpConnect(session.0, &HSTRING::from(host.as_str()), 443, 0));
            if connect.0.is_null() {
                return Err(offline());
            }
            let request = Handle(WinHttpOpenRequest(connect.0, &HSTRING::from("GET"), &HSTRING::from(path.as_str()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
            if request.0.is_null() {
                return Err(offline());
            }
            let headers: Vec<u16> = format!("Accept: {accept}\r\n").encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(request.0, &headers, WINHTTP_ADDREQ_FLAG_ADD);
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| format!("{} ({})", offline(), e.message()))?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("{} ({})", offline(), e.message()))?;
            let mut status: u32 = 0;
            let mut len = 4u32;
            WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&mut status as *mut u32).cast()), &mut len, std::ptr::null_mut()).map_err(|e| e.message())?;
            if status != 200 {
                return Err(match status {
                    404 => crate::i18n::t("На GitHub пока нет выпусков", "No releases on GitHub yet").to_owned(),
                    403 | 429 => crate::i18n::t("GitHub просит подождать: проверь позже", "GitHub asks to wait: check later").to_owned(),
                    s => format!("GitHub: HTTP {s}"),
                });
            }
            let mut total: u64 = 0;
            let mut len = 8u32;
            let total = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64, PCWSTR::null(), Some((&mut total as *mut u64).cast()), &mut len, std::ptr::null_mut())
                .ok()
                .map(|()| total);
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut avail = 0u32;
                WinHttpQueryDataAvailable(request.0, &mut avail).map_err(|e| format!("{} ({})", offline(), e.message()))?;
                if avail == 0 {
                    break;
                }
                let want = avail.min(buf.len() as u32);
                let mut read = 0u32;
                WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want, &mut read).map_err(|e| format!("{} ({})", offline(), e.message()))?;
                if read == 0 {
                    break;
                }
                sink(&buf[..read as usize], total)?;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod net {
    use super::Sink;

    pub fn get(_url: &str, _accept: &str, _sink: &mut Sink) -> Result<(), String> {
        Err("Windows only".into())
    }
}

#[cfg(windows)]
pub mod sha {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptHashData, BCryptOpenAlgorithmProvider,
    };
    use windows::core::PCWSTR;

    /// SHA-256 by Windows' BCrypt, fed piece by piece.
    pub struct Sha256 {
        alg: BCRYPT_ALG_HANDLE,
        hash: BCRYPT_HASH_HANDLE,
    }

    impl Sha256 {
        pub fn new() -> Result<Self, String> {
            let mut alg = BCRYPT_ALG_HANDLE::default();
            let mut hash = BCRYPT_HASH_HANDLE::default();
            // SAFETY: handles written into our locals, released in Drop.
            unsafe {
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, PCWSTR::null(), BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0)).ok().map_err(|e| e.message())?;
                if let Err(e) = BCryptCreateHash(alg, &mut hash, None, None, 0).ok() {
                    let _ = BCryptCloseAlgorithmProvider(alg, 0);
                    return Err(e.message());
                }
            }
            Ok(Self { alg, hash })
        }

        pub fn update(&mut self, data: &[u8]) -> Result<(), String> {
            // SAFETY: our live hash handle and the caller's bytes.
            unsafe { BCryptHashData(self.hash, data, 0) }.ok().map_err(|e| e.message())
        }

        /// The digest as lower-case hex.
        pub fn finish(self) -> Result<String, String> {
            let mut out = [0u8; 32];
            // SAFETY: our live hash handle, 32 bytes for SHA-256.
            unsafe { BCryptFinishHash(self.hash, &mut out, 0) }.ok().map_err(|e| e.message())?;
            Ok(out.iter().map(|b| format!("{b:02x}")).collect())
        }
    }

    impl Drop for Sha256 {
        fn drop(&mut self) {
            // SAFETY: our own handles, released once.
            unsafe {
                let _ = BCryptDestroyHash(self.hash);
                let _ = BCryptCloseAlgorithmProvider(self.alg, 0);
            }
        }
    }

    /// The SHA-256 of `data` in one go (the tests).
    #[cfg(test)]
    pub fn hex(data: &[u8]) -> Result<String, String> {
        let mut h = Sha256::new()?;
        h.update(data)?;
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "tag_name": "v0.2.1",
      "html_url": "https://github.com/timaTyannn/LuxMorph/releases/tag/v0.2.1",
      "assets": [
        {"name": "LuxMorph_0.2.1_x64-setup.exe", "size": 5800000, "browser_download_url": "https://github.com/timaTyannn/LuxMorph/releases/download/v0.2.1/LuxMorph_0.2.1_x64-setup.exe", "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111"},
        {"name": "LuxMorph-0.2.1-windows-x64.exe", "size": 9000000, "browser_download_url": "https://github.com/timaTyannn/LuxMorph/releases/download/v0.2.1/LuxMorph-0.2.1-windows-x64.exe", "digest": "sha256:C573940FBB868F7FE9154EED0DA91D350692DFEC638DD786E86029E2DAFFBF5F"}
      ]
    }"#;

    #[test]
    fn versions() {
        assert_eq!(version("v0.2.1"), Some(Version(0, 2, 1)));
        assert_eq!(version("1.4"), Some(Version(1, 4, 0)));
        assert_eq!(version("0.3.0-beta.2"), Some(Version(0, 3, 0)));
        assert_eq!(version("v1.2.3.4"), None);
        assert_eq!(version("latest"), None);
        assert!(version("0.10.0") > version("0.9.9"), "numbers, not letters");
    }

    #[test]
    fn the_portable_exe_is_chosen() {
        let r = parse_latest(SAMPLE).unwrap();
        assert_eq!(r.version, "0.2.1");
        assert_eq!(r.asset, "LuxMorph-0.2.1-windows-x64.exe");
        assert!(r.url.ends_with("/LuxMorph-0.2.1-windows-x64.exe"));
        assert_eq!(r.size, 9_000_000);
        assert_eq!(r.sha256.as_deref(), Some("c573940fbb868f7fe9154eed0da91d350692dfec638dd786e86029e2daffbf5f"), "the exe's digest, lower-case");
        let c = compare("0.2.0", &r);
        assert!(c.newer);
        assert!(!compare("0.2.1", &r).newer, "the same version");
        assert!(!compare("0.3.0", &r).newer, "a newer build than GitHub's");
    }

    #[test]
    fn a_release_without_the_exe_or_a_digest() {
        let no_exe = SAMPLE.replace("LuxMorph-0.2.1-windows-x64.exe\", \"size", "LuxMorph-0.2.1-linux\", \"size");
        assert!(parse_latest(&no_exe).is_err());
        let no_digest = SAMPLE.replace(", \"digest\": \"sha256:C573940FBB868F7FE9154EED0DA91D350692DFEC638DD786E86029E2DAFFBF5F\"", "");
        assert_eq!(parse_latest(&no_digest).unwrap().sha256, None);
        assert!(parse_latest("{}").is_err());
        assert!(parse_latest("not json").is_err());
    }

    #[test]
    fn digests() {
        assert_eq!(digest_hex("sha256:ABCDEF0123456789abcdef0123456789ABCDEF0123456789abcdef0123456789").as_deref(), Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"));
        assert_eq!(digest_hex("sha512:00"), None);
        assert_eq!(digest_hex("sha256:xyz"), None);
        assert_eq!(digest_hex("sha256:00"), None, "too short");
    }

    #[cfg(windows)]
    #[test]
    fn sha256_by_bcrypt() {
        assert_eq!(sha::hex(b"").unwrap(), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha::hex(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut h = sha::Sha256::new().unwrap();
        h.update(b"a").unwrap();
        h.update(b"bc").unwrap();
        assert_eq!(h.finish().unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "piece by piece");
    }

    #[test]
    fn names_beside_the_exe() {
        let (dl, old) = side_names(Path::new(r"C:\Apps\LuxMorph-0.1.0-windows-x64.exe"));
        assert_eq!(dl, PathBuf::from(r"C:\Apps\LuxMorph-0.1.0-windows-x64.download.exe"));
        assert_eq!(old, PathBuf::from(r"C:\Apps\LuxMorph-0.1.0-windows-x64.old.exe"));
        assert_eq!(after_update_pid(&["--after-update".into(), "4242".into()]), Some(4242));
        assert_eq!(after_update_pid(&["--after-update".into()]), None);
        assert_eq!(after_update_pid(&["photo.jpg".into()]), None);
    }

    #[test]
    fn swap_and_sweep() {
        let dir = std::env::temp_dir().join(format!("luxmorph-update-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let exe = dir.join("LuxMorph.exe");
        std::fs::write(&exe, b"old").unwrap();
        let (dl, old) = side_names(&exe);
        std::fs::write(&dl, b"new").unwrap();
        swap(&exe, &dl).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(&old).unwrap(), b"old");
        assert!(!dl.exists());
        sweep(&exe);
        assert!(!old.exists(), "the old exe goes at the next start");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn https_only() {
        assert_eq!(net::split("https://api.github.com/repos/a/b").unwrap(), ("api.github.com".into(), "/repos/a/b".into()));
        assert_eq!(net::split("https://example.com").unwrap(), ("example.com".into(), "/".into()));
        assert!(net::split("http://example.com/x").is_err());
    }

    /// Asks GitHub for real (no download): `cargo test -- --ignored live_check`.
    #[test]
    #[ignore]
    fn live_check() {
        let r = latest().expect("GitHub answers");
        assert!(version(&r.version).is_some());
        assert!(r.asset.starts_with("LuxMorph-") && r.url.starts_with("https://github.com/"), "{r:?}");
        assert!(r.sha256.is_some(), "GitHub gives the asset's digest");
        eprintln!("latest: {} {} bytes, sha256 {}", r.version, r.size, r.sha256.unwrap_or_default());
    }

    /// Asks GitHub for real and downloads the latest portable exe into a temp folder, checking its digest:
    /// `cargo test -- --ignored live_update`. Network; nothing is installed or started.
    #[test]
    #[ignore]
    fn live_update() {
        let r = latest().expect("GitHub answers");
        assert!(r.sha256.is_some(), "GitHub gives the asset's digest");
        let dir = std::env::temp_dir().join(format!("luxmorph-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_exe = dir.join("LuxMorph.exe");
        let mut seen = Vec::new();
        let dl = download(&r, &fake_exe, &mut |p| seen.push(p)).expect("downloads and the digest matches");
        assert_eq!(std::fs::metadata(&dl).unwrap().len(), r.size);
        assert_eq!(seen.last(), Some(&100));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
