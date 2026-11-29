//! The settings: `%APPDATA%\LuxMorph\settings.json`, written by the window. A missing or broken file
//! means the defaults; a broken one is kept aside as `settings.broken.json` so nothing the person wrote
//! by hand is lost.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri_plugin_global_shortcut::Shortcut;

use crate::formats::Kind;

/// Opens the converter window from anywhere (M for Morph; Ctrl+Alt+C is often taken).
pub const DEFAULT_KEY_OPEN: &str = "Ctrl+Alt+M";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    /// `auto` (Windows' language) | `ru` | `en`.
    pub lang: String,
    /// Start with Windows (the `Run` key), quietly into the tray.
    pub autostart: bool,
    /// The global key that opens the window, as «Ctrl+Alt+M»; empty = none.
    pub key_open: String,
    /// The ring of formats at the cursor.
    pub ring: bool,
    /// The keys held while dragging: `ctrl`, `alt`, `shift` or a combination of them («ctrl+shift»).
    pub ring_key: String,
    /// 1..100, higher is better and bigger (lossy targets only).
    pub quality: u32,
    /// `near` (next to the source) | `folder` (`out_dir`).
    pub out: String,
    pub out_dir: String,
    /// The format each kind is set to in the window.
    pub to: Targets,
    /// ffmpeg.exe (or its folder); empty = look for it.
    pub ffmpeg: String,
    /// Where the keys (the ring's, the window's) work: `all` | `except` (not in `apps`) | `only` (in `apps`).
    pub apps_mode: String,
    /// Programs by exe name, lower-case («photoshop.exe»).
    pub apps: Vec<String>,
    /// Ask GitHub for a new version when the settings tab opens (update.rs).
    pub updates: bool,
}

/// The chosen format per kind.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Targets {
    pub image: String,
    pub gif: String,
    pub video: String,
    pub audio: String,
    pub pdf: String,
    pub doc: String,
    pub sheet: String,
    pub slides: String,
}

impl Default for Targets {
    fn default() -> Self {
        Self {
            image: "jpg".into(),
            gif: "mp4".into(),
            video: "mp4".into(),
            audio: "mp3".into(),
            pdf: "png".into(),
            doc: "pdf".into(),
            sheet: "pdf".into(),
            slides: "pdf".into(),
        }
    }
}

impl Targets {
    pub fn get(&self, kind: Kind) -> &str {
        match kind {
            Kind::Image => &self.image,
            Kind::Gif => &self.gif,
            Kind::Video => &self.video,
            Kind::Audio => &self.audio,
            Kind::Pdf => &self.pdf,
            Kind::Doc => &self.doc,
            Kind::Sheet => &self.sheet,
            Kind::Slides => &self.slides,
        }
    }

    fn slot(&mut self, kind: Kind) -> &mut String {
        match kind {
            Kind::Image => &mut self.image,
            Kind::Gif => &mut self.gif,
            Kind::Video => &mut self.video,
            Kind::Audio => &mut self.audio,
            Kind::Pdf => &mut self.pdf,
            Kind::Doc => &mut self.doc,
            Kind::Sheet => &mut self.sheet,
            Kind::Slides => &mut self.slides,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: "auto".into(),
            autostart: false,
            key_open: DEFAULT_KEY_OPEN.into(),
            ring: true,
            ring_key: "ctrl".into(),
            quality: 80,
            out: "near".into(),
            out_dir: String::new(),
            to: Targets::default(),
            ffmpeg: String::new(),
            apps_mode: "all".into(),
            apps: Vec::new(),
            updates: true,
        }
    }
}

/// How many programs the list keeps.
pub const MAX_APPS: usize = 64;

/// «ctrl + alt + m» → «Ctrl+Alt+M»; `None` if the global-shortcut parser does not take it.
pub fn normalize_key(raw: &str) -> Option<String> {
    let parts: Vec<String> = raw.split('+').map(str::trim).filter(|p| !p.is_empty()).map(word).collect();
    if parts.is_empty() {
        return None;
    }
    let label = parts.join("+");
    label.parse::<Shortcut>().ok().map(|_| label)
}

/// A key's word in the usual spelling: modifiers and named keys capitalised, letters upper-case.
fn word(p: &str) -> String {
    match p.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => "Ctrl".into(),
        "alt" | "option" => "Alt".into(),
        "shift" => "Shift".into(),
        "super" | "win" | "meta" | "cmd" | "command" => "Super".into(),
        "printscreen" | "prtsc" | "print" => "PrintScreen".into(),
        _ if p.chars().count() == 1 => p.to_uppercase(),
        _ => {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// The ring's keys in one spelling: «shift+CTRL» → «ctrl+shift»; nothing known → «ctrl».
pub fn ring_keys(raw: &str) -> String {
    let keys: Vec<&str> = ["ctrl", "alt", "shift"].into_iter().filter(|k| raw.split('+').any(|w| w.trim().eq_ignore_ascii_case(k))).collect();
    if keys.is_empty() { "ctrl".into() } else { keys.join("+") }
}

/// Keeps every value inside what the app understands.
pub fn sanitize(mut s: Settings) -> Settings {
    if !matches!(s.lang.as_str(), "auto" | "ru" | "en") {
        s.lang = "auto".into();
    }
    s.ring_key = ring_keys(&s.ring_key);
    if !matches!(s.out.as_str(), "near" | "folder") {
        s.out = "near".into();
    }
    s.quality = s.quality.clamp(1, 100);
    s.out_dir = s.out_dir.trim().to_owned();
    s.ffmpeg = s.ffmpeg.trim().trim_matches('"').to_owned();
    s.key_open = normalize_key(&s.key_open).unwrap_or_default();
    if !matches!(s.apps_mode.as_str(), "all" | "except" | "only") {
        s.apps_mode = "all".into();
    }
    let mut apps: Vec<String> = Vec::new();
    for a in s.apps.iter().map(|a| crate::apps::exe_name(a)) {
        if !a.is_empty() && !apps.contains(&a) && apps.len() < MAX_APPS {
            apps.push(a);
        }
    }
    s.apps = apps;
    let defaults = Targets::default();
    for kind in Kind::ALL {
        if !kind.targets().contains(&s.to.get(kind)) {
            *s.to.slot(kind) = defaults.get(kind).to_owned();
        }
    }
    s
}

/// Reads the settings from text; never fails (broken = defaults).
pub fn parse(text: &str) -> Option<Settings> {
    serde_json::from_str::<Settings>(text.trim_start_matches('\u{feff}')).ok().map(sanitize)
}

/// Lays `patch` (an object of the fields to change; `to` may be partial) over `current`.
pub fn merge(current: &Settings, patch: &Value) -> Result<Settings, String> {
    let Value::Object(patch) = patch else {
        return Err("settings patch must be an object".into());
    };
    let mut whole = serde_json::to_value(current).map_err(|e| e.to_string())?;
    for (k, v) in patch {
        if k == "to"
            && let (Some(Value::Object(dst)), Value::Object(src)) = (whole.get_mut("to"), v)
        {
            for (kind, fmt) in src {
                dst.insert(kind.clone(), fmt.clone());
            }
            continue;
        }
        whole[k] = v.clone();
    }
    serde_json::from_value::<Settings>(whole).map(sanitize).map_err(|e| e.to_string())
}

/// The settings in memory and their file.
pub struct Store {
    path: PathBuf,
    inner: Mutex<Settings>,
    /// There was no file yet: the first start.
    pub first_run: bool,
    /// What happened to a broken file, for the log once it is up.
    pub note: Option<String>,
}

impl Store {
    pub fn load(path: PathBuf) -> Store {
        let mut note = None;
        let (settings, first_run) = match std::fs::read_to_string(&path) {
            Ok(text) => match parse(&text) {
                Some(s) => (s, false),
                None => {
                    let aside = path.with_file_name("settings.broken.json");
                    let _ = std::fs::rename(&path, &aside);
                    note = Some(format!("settings file was broken, kept as {}; using the defaults", aside.display()));
                    (Settings::default(), false)
                }
            },
            Err(_) => (Settings::default(), true),
        };
        Store { path, inner: Mutex::new(settings), first_run, note }
    }

    pub fn get(&self) -> Settings {
        self.inner.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Keeps `new` in memory and writes it (temp file, then rename).
    pub fn put(&self, new: Settings) -> Result<(), String> {
        if let Ok(mut s) = self.inner.lock() {
            *s = new.clone();
        }
        save(&self.path, &new)
    }
}

pub fn save(path: &Path, s: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_empty_or_partial() {
        assert_eq!(parse("{}").unwrap(), Settings::default());
        let s = parse(r#"{"quality": 55, "to": {"video": "webm"}}"#).unwrap();
        assert_eq!(s.quality, 55);
        assert_eq!(s.to.video, "webm");
        assert_eq!(s.to.image, "jpg", "the kinds not in the file keep their defaults");
        assert_eq!(s.key_open, DEFAULT_KEY_OPEN);
        assert!(s.ring);
        assert!(s.updates, "update checks are on by default");
        assert!(parse("not json").is_none());
        assert!(parse("\u{feff}{}").is_some(), "a BOM is fine");
    }

    #[test]
    fn ring_key_combinations() {
        assert_eq!(ring_keys("shift+CTRL"), "ctrl+shift");
        assert_eq!(ring_keys("alt"), "alt");
        assert_eq!(ring_keys("win"), "ctrl");
        assert_eq!(parse(r#"{"ring_key": "alt+ctrl+shift"}"#).unwrap().ring_key, "ctrl+alt+shift");
    }

    #[test]
    fn programs() {
        let s = parse(r#"{"apps_mode": "only", "apps": ["C:\\Adobe\\Photoshop.exe", "photoshop.exe", " ", "CS2.EXE"]}"#).unwrap();
        assert_eq!(s.apps_mode, "only");
        assert_eq!(s.apps, vec!["photoshop.exe", "cs2.exe"], "names only, lower-case, no doubles or blanks");
        assert_eq!(parse(r#"{"apps_mode": "sometimes"}"#).unwrap().apps_mode, "all");
        let many: Vec<String> = (0..100).map(|i| format!("p{i}.exe")).collect();
        assert_eq!(parse(&serde_json::json!({ "apps": many }).to_string()).unwrap().apps.len(), MAX_APPS);
    }

    #[test]
    fn bad_values_fall_back() {
        let s = parse(r#"{"lang": "de", "ring_key": "win", "out": "cloud", "quality": 500, "to": {"image": "mp3", "audio": "flac", "pdf": "merge"}, "key_open": "Ctrl+Alt+Nope", "ffmpeg": " \"D:\\ff\\ffmpeg.exe\" "}"#).unwrap();
        assert_eq!((s.lang.as_str(), s.ring_key.as_str(), s.out.as_str(), s.quality), ("auto", "ctrl", "near", 100));
        assert_eq!(s.to.image, "jpg", "a picture cannot become an MP3");
        assert_eq!(s.to.audio, "flac");
        assert_eq!(s.to.pdf, "png", "«One PDF» is an action for the batch, not a kind's format");
        assert_eq!(s.key_open, "");
        assert_eq!(s.ffmpeg, "D:\\ff\\ffmpeg.exe");
        assert_eq!(parse(r#"{"quality": 0}"#).unwrap().quality, 1);
    }

    #[test]
    fn keys_are_normalised() {
        assert_eq!(normalize_key(" control + alt + m ").as_deref(), Some("Ctrl+Alt+M"));
        assert_eq!(normalize_key("Ctrl+Shift+F5").as_deref(), Some("Ctrl+Shift+F5"));
        assert_eq!(normalize_key("Ctrl+Alt+Nope"), None);
        assert_eq!(normalize_key(""), None);
    }

    #[test]
    fn patches_merge() {
        let base = Settings::default();
        let s = merge(&base, &serde_json::json!({"out": "folder", "out_dir": "D:\\Out", "to": {"audio": "ogg"}})).unwrap();
        assert_eq!((s.out.as_str(), s.out_dir.as_str(), s.to.audio.as_str()), ("folder", "D:\\Out", "ogg"));
        assert_eq!(s.to.video, "mp4", "other kinds stay");
        assert!(merge(&base, &serde_json::json!([1])).is_err());
        assert!(merge(&base, &serde_json::json!({"ring": "yes"})).is_err());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("luxmorph-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::load(path.clone());
        assert!(store.first_run);
        let mut s = store.get();
        s.ring_key = "alt".into();
        store.put(s.clone()).unwrap();
        let again = Store::load(path.clone());
        assert!(!again.first_run);
        assert_eq!(again.get(), s);
        std::fs::write(&path, "{broken").unwrap();
        let broken = Store::load(path);
        assert_eq!(broken.get(), Settings::default());
        assert!(dir.join("settings.broken.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
