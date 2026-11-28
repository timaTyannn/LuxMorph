//! What can become what: the kinds of files LuxMorph takes, the formats each kind can be turned into,
//! and which of them this PC can make now ([`Caps`]: FFmpeg and its encoders, PDFium, Word, Excel,
//! PowerPoint). No I/O here, so it is all tested directly.
//!
//! The table follows Lux's converter (`convert.py`, 2026-11-28): pictures, GIF, video and sound
//! through FFmpeg; PDF pages and «One PDF» through PDFium; documents through Microsoft Office.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// At most this many files in one batch.
pub const FILES_MAX: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Gif,
    Video,
    Audio,
    Pdf,
    Doc,
    Sheet,
    Slides,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Image, Kind::Gif, Kind::Video, Kind::Audio, Kind::Pdf, Kind::Doc, Kind::Sheet, Kind::Slides];

    pub fn code(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Gif => "gif",
            Kind::Video => "video",
            Kind::Audio => "audio",
            Kind::Pdf => "pdf",
            Kind::Doc => "doc",
            Kind::Sheet => "sheet",
            Kind::Slides => "slides",
        }
    }

    pub fn from_code(code: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.code() == code)
    }

    /// The extensions of the kind (lower case, no dot).
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            Kind::Image => &["png", "jpg", "jpeg", "webp", "avif", "bmp", "tif", "tiff", "heic", "heif", "ico", "jfif"],
            Kind::Gif => &["gif"],
            Kind::Video => &["mp4", "mov", "mkv", "webm", "avi", "m4v", "wmv", "flv", "mpg", "mpeg", "3gp", "ts"],
            Kind::Audio => &["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus", "wma", "aiff", "aif"],
            Kind::Pdf => &["pdf"],
            Kind::Doc => &["docx", "doc", "docm", "rtf", "odt"],
            Kind::Sheet => &["xlsx", "xlsm", "xls", "ods", "csv"],
            Kind::Slides => &["pptx", "pptm", "ppt", "odp"],
        }
    }

    /// The formats the kind can become, in the ring's order.
    pub fn targets(self) -> &'static [&'static str] {
        match self {
            Kind::Image => &["png", "jpg", "webp", "avif", "ico", "bmp", "pdf"],
            Kind::Gif => &["mp4", "webm", "png", "webp"],
            Kind::Video => &["mp4", "webm", "gif", "mov", "mp3", "wav", "m4a"],
            Kind::Audio => &["mp3", "wav", "ogg", "flac", "m4a", "opus"],
            Kind::Pdf => &["png", "jpg", "docx"],
            Kind::Doc => &["pdf", "docx"],
            Kind::Sheet => &["pdf"],
            Kind::Slides => &["pdf"],
        }
    }

    pub fn is_media(self) -> bool {
        matches!(self, Kind::Image | Kind::Gif | Kind::Video | Kind::Audio)
    }

    /// The Office program that opens the kind.
    pub fn office(self) -> Option<Office> {
        match self {
            Kind::Doc | Kind::Pdf => Some(Office::Word),
            Kind::Sheet => Some(Office::Excel),
            Kind::Slides => Some(Office::PowerPoint),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Office {
    Word,
    Excel,
    PowerPoint,
}

impl Office {
    pub const ALL: [Office; 3] = [Office::Word, Office::Excel, Office::PowerPoint];

    pub fn name(self) -> &'static str {
        match self {
            Office::Word => "Word",
            Office::Excel => "Excel",
            Office::PowerPoint => "PowerPoint",
        }
    }
}

/// Every target in one stable order; `merge` («One PDF») is not an extension.
pub const TARGET_ORDER: [&str; 19] =
    ["png", "jpg", "webp", "avif", "ico", "bmp", "mp4", "webm", "gif", "mov", "mp3", "wav", "ogg", "flac", "m4a", "opus", "pdf", "docx", "merge"];

/// Targets without loss: the quality slider means nothing for them.
pub fn lossless(to: &str) -> bool {
    matches!(to, "png" | "ico" | "bmp" | "wav" | "flac" | "docx" | "merge")
}

pub fn ext_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let ext = ext_of(path);
    Kind::ALL.into_iter().find(|k| k.exts().contains(&ext.as_str()))
}

/// The extensions the built-in decoder reads, so pictures go into a PDF even without FFmpeg.
pub const NATIVE_IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "jfif", "bmp", "ico"];

/// What this PC can do now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// FFmpeg's encoders (`ffmpeg -encoders`); None = no FFmpeg.
    pub encoders: Option<BTreeSet<String>>,
    pub pdf: bool,
    pub office: BTreeSet<Office>,
}

impl Caps {
    pub fn ffmpeg(&self) -> bool {
        self.encoders.is_some()
    }

    fn has(&self, enc: &str) -> bool {
        self.encoders.as_ref().is_some_and(|e| e.contains(enc))
    }

    /// The video encoder for MP4 / MOV: x264, else Windows' own (Media Foundation).
    pub fn h264(&self) -> Option<&'static str> {
        ["libx264", "h264_mf"].into_iter().find(|e| self.has(e))
    }

    /// The AV1 encoder for AVIF stills.
    pub fn av1(&self) -> Option<&'static str> {
        ["libaom-av1", "libsvtav1"].into_iter().find(|e| self.has(e))
    }

    /// The Opus encoder: libopus, else FFmpeg's own.
    pub fn opus(&self) -> Option<&'static str> {
        ["libopus", "opus"].into_iter().find(|e| self.has(e))
    }

    /// FFmpeg can write `to` (from a picture, a video or a sound).
    pub fn encodes(&self, to: &str) -> bool {
        if !self.ffmpeg() {
            return false;
        }
        match to {
            "png" | "jpg" | "bmp" | "ico" | "gif" | "wav" | "flac" | "m4a" => true,
            "webp" => self.has("libwebp"),
            "avif" => self.av1().is_some(),
            "mp4" | "mov" => self.h264().is_some(),
            "webm" => self.has("libvpx-vp9") && self.opus().is_some(),
            "mp3" => self.has("libmp3lame"),
            "ogg" => self.has("libvorbis"),
            "opus" => self.opus().is_some(),
            _ => false,
        }
    }

    /// `path` can become `to` on this PC.
    pub fn can(&self, path: &str, to: &str) -> bool {
        let Some(kind) = kind_of(path) else { return false };
        if !kind.targets().contains(&to) {
            return false;
        }
        match (kind, to) {
            (Kind::Image, "pdf") => self.pdf && (self.ffmpeg() || NATIVE_IMAGES.contains(&ext_of(path).as_str())),
            (Kind::Pdf, "png" | "jpg") => self.pdf,
            (Kind::Pdf, _) => self.office.contains(&Office::Word),
            (Kind::Doc, "docx") => self.office.contains(&Office::Word) && ext_of(path) != "docx",
            (k, _) if !k.is_media() => k.office().is_some_and(|o| self.office.contains(&o)),
            _ => self.encodes(to),
        }
    }

    /// The formats every one of `paths` can become, in [`TARGET_ORDER`]; `merge` for two or more PDFs
    /// and pictures.
    pub fn targets_for(&self, paths: &[String]) -> Vec<&'static str> {
        if paths.is_empty() {
            return Vec::new();
        }
        // a format every file already has is left out (PNG → PNG is a copy)
        let mut out: Vec<&'static str> =
            TARGET_ORDER.iter().copied().filter(|t| *t != "merge" && paths.iter().all(|p| self.can(p, t)) && !paths.iter().all(|p| same_format(p, t))).collect();
        if self.can_merge(paths) {
            out.push("merge");
        }
        out
    }

    /// «One PDF»: two or more files, every one a PDF or a picture that can go into a PDF.
    pub fn can_merge(&self, paths: &[String]) -> bool {
        paths.len() >= 2
            && self.pdf
            && paths.iter().all(|p| match kind_of(p) {
                Some(Kind::Pdf) => true,
                Some(Kind::Image) => self.can(p, "pdf"),
                _ => false,
            })
    }
}

/// The file is already `to` (JPEG / JFIF count as JPG).
pub fn same_format(path: &str, to: &str) -> bool {
    let ext = ext_of(path);
    let ext = match ext.as_str() {
        "jpeg" | "jfif" => "jpg",
        "tif" => "tiff",
        other => other,
    };
    ext == to
}

/// Where a result goes: `name.to` next to the source (or in `out_dir`), `name (2).to` when taken.
pub fn out_path(src: &Path, to: &str, out_dir: Option<&Path>) -> PathBuf {
    let folder = out_dir.map(Path::to_path_buf).or_else(|| src.parent().map(Path::to_path_buf)).unwrap_or_default();
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let base = folder.join(format!("{stem}.{to}"));
    if !base.exists() && base != src {
        return base;
    }
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}).{to}")))
        .find(|p| !p.exists())
        .expect("some free name")
}

/// A folder that is not there yet: `parent\name`, else `name 2`, `name 3`…
pub fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| parent.join(format!("{name} {n}"))).find(|p| !p.exists()).expect("some free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Caps {
        let encoders = ["libx264", "libwebp", "libaom-av1", "libvpx-vp9", "libopus", "libmp3lame", "libvorbis", "aac", "png", "mjpeg"].map(String::from).into_iter().collect();
        Caps { encoders: Some(encoders), pdf: true, office: Office::ALL.into_iter().collect() }
    }

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_of("C:\\a\\b.HEIC"), Some(Kind::Image));
        assert_eq!(kind_of("x.gif"), Some(Kind::Gif));
        assert_eq!(kind_of("x.mkv"), Some(Kind::Video));
        assert_eq!(kind_of("x.flac"), Some(Kind::Audio));
        assert_eq!(kind_of("x.pdf"), Some(Kind::Pdf));
        assert_eq!(kind_of("x.rtf"), Some(Kind::Doc));
        assert_eq!(kind_of("x.csv"), Some(Kind::Sheet));
        assert_eq!(kind_of("x.ppt"), Some(Kind::Slides));
        assert_eq!(kind_of("x.zip"), None);
        assert_eq!(kind_of("noext"), None);
        for k in Kind::ALL {
            assert_eq!(Kind::from_code(k.code()), Some(k));
            for t in k.targets() {
                assert!(TARGET_ORDER.contains(t), "{t} of {k:?} is in the order");
            }
        }
    }

    #[test]
    fn the_intersection_of_every_file() {
        let caps = full();
        assert_eq!(caps.targets_for(&v(&["a.heic"])), ["png", "jpg", "webp", "avif", "ico", "bmp", "pdf"]);
        assert_eq!(caps.targets_for(&v(&["a.png", "b.jpg"])), ["png", "jpg", "webp", "avif", "ico", "bmp", "pdf", "merge"], "mixed: each can become the other's");
        assert_eq!(caps.targets_for(&v(&["a.png", "b.png"])), ["jpg", "webp", "avif", "ico", "bmp", "pdf", "merge"], "never into the format they all have");
        assert_eq!(caps.targets_for(&v(&["a.jpeg"])), ["png", "webp", "avif", "ico", "bmp", "pdf"], "JPEG is JPG");
        assert_eq!(caps.targets_for(&v(&["a.mkv"])), ["mp4", "webm", "gif", "mov", "mp3", "wav", "m4a"]);
        assert_eq!(caps.targets_for(&v(&["a.mp4"])), ["webm", "gif", "mov", "mp3", "wav", "m4a"]);
        assert_eq!(caps.targets_for(&v(&["a.mp4", "b.flac"])), ["mp3", "wav", "m4a"], "video and sound share the sound targets");
        assert!(caps.targets_for(&v(&["a.png", "b.mp3"])).is_empty(), "a picture and a sound share nothing");
        assert_eq!(caps.targets_for(&v(&["a.pdf", "b.pdf"])), ["png", "jpg", "docx", "merge"]);
        assert_eq!(caps.targets_for(&v(&["a.pdf", "b.png"])), ["png", "jpg", "merge"], "the PDF's pages and the picture both");
        assert_eq!(caps.targets_for(&v(&["a.rtf"])), ["pdf", "docx"]);
        assert_eq!(caps.targets_for(&v(&["a.docx"])), ["pdf"], "a DOCX is not made a DOCX again");
        assert_eq!(caps.targets_for(&v(&["a.xlsx"])), ["pdf"]);
        assert!(caps.targets_for(&[]).is_empty());
    }

    #[test]
    fn what_this_pc_lacks_is_not_offered() {
        let mut caps = full();
        caps.office.remove(&Office::Excel);
        assert!(caps.targets_for(&v(&["a.xlsx"])).is_empty(), "no Excel, no sheet → PDF");
        caps.office.clear();
        assert_eq!(caps.targets_for(&v(&["a.pdf"])), ["png", "jpg"], "no Word, no PDF → DOCX");
        caps.pdf = false;
        assert!(caps.targets_for(&v(&["a.pdf"])).is_empty());
        let none = Caps { encoders: None, pdf: true, office: BTreeSet::new() };
        assert!(none.targets_for(&v(&["a.mkv"])).is_empty(), "no FFmpeg, no video");
        assert_eq!(none.targets_for(&v(&["a.png", "b.jpg"])), ["pdf", "merge"], "pictures still go into a PDF");
        assert!(none.targets_for(&v(&["a.heic"])).is_empty(), "HEIC needs FFmpeg to be read");
        let lgpl = Caps { encoders: Some(["h264_mf", "aac", "libopus", "libvpx-vp9"].map(String::from).into_iter().collect()), pdf: false, office: BTreeSet::new() };
        assert_eq!(lgpl.h264(), Some("h264_mf"), "Windows' own H.264 when there is no x264");
        assert_eq!(lgpl.targets_for(&v(&["a.mkv"])), ["mp4", "webm", "gif", "mov", "wav", "m4a"], "no LAME, no MP3");
    }

    #[test]
    fn names_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("luxmorph-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("photo.png");
        std::fs::write(&src, b"x").unwrap();
        assert_eq!(out_path(&src, "jpg", None), dir.join("photo.jpg"));
        assert_eq!(out_path(&src, "png", None), dir.join("photo (2).png"), "never the source itself");
        std::fs::write(dir.join("photo.jpg"), b"x").unwrap();
        std::fs::write(dir.join("photo (2).jpg"), b"x").unwrap();
        assert_eq!(out_path(&src, "jpg", None), dir.join("photo (3).jpg"));
        let other = dir.join("out");
        assert_eq!(out_path(&src, "jpg", Some(&other)), other.join("photo.jpg"));
        assert_eq!(unique_dir(&dir, "photo (PNG)"), dir.join("photo (PNG)"));
        std::fs::create_dir_all(dir.join("photo (PNG)")).unwrap();
        assert_eq!(unique_dir(&dir, "photo (PNG)"), dir.join("photo (PNG) 2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lossless_targets_hide_the_quality() {
        assert!(lossless("png") && lossless("flac") && lossless("wav"));
        assert!(!lossless("jpg") && !lossless("mp4") && !lossless("mp3"));
    }
}
