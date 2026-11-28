//! Where LuxMorph keeps its things: `%APPDATA%\LuxMorph` (settings.json, recent.json, logs\) and
//! `%LOCALAPPDATA%\LuxMorph` (the unpacked PDFium DLL, files handed over by a second launch).

use std::path::PathBuf;

fn under(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var).filter(|v| !v.is_empty()) {
        Some(base) => PathBuf::from(base).join("LuxMorph"),
        None => std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join(fallback))).unwrap_or_else(|| PathBuf::from(fallback)),
    }
}

/// `%APPDATA%\LuxMorph`, or a folder next to the exe when there is no %APPDATA%.
pub fn data_dir() -> PathBuf {
    under("APPDATA", "LuxMorph-data")
}

/// `%LOCALAPPDATA%\LuxMorph`: what can be made again (never roams).
pub fn local_dir() -> PathBuf {
    under("LOCALAPPDATA", "LuxMorph-local")
}

pub fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn recent_file() -> PathBuf {
    data_dir().join("recent.json")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// Files given to a second LuxMorph.exe, for the running one to pick up.
pub fn handoff_file() -> PathBuf {
    local_dir().join("handoff.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_lives_in_two_folders() {
        let data = data_dir();
        assert!(data.ends_with("LuxMorph") || data.ends_with("LuxMorph-data"));
        assert_eq!(settings_file(), data.join("settings.json"));
        assert_eq!(recent_file(), data.join("recent.json"));
        assert_eq!(logs_dir(), data.join("logs"));
        assert!(local_dir().ends_with("LuxMorph") || local_dir().ends_with("LuxMorph-local"));
        assert_eq!(handoff_file().parent(), Some(local_dir().as_path()));
    }
}
