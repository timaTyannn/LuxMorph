//! What the window shows about a file: its kind, size, picture size or length, pages, and a small
//! picture of it (served at `http://thumb.localhost/?p=<path>&s=<side>`, made on a thread, kept in
//! memory: built-in decoder for PNG / JPEG / BMP / ICO, FFmpeg for other pictures and video, PDFium
//! for a PDF's first page).

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Serialize;

use crate::convert::Engine;
use crate::formats::{Kind, NATIVE_IMAGES, ext_of, kind_of};
use crate::{ffmpeg, pdf};

pub const SCHEME: &str = "thumb";
const CACHE_MAX: usize = 300;

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Info {
    pub path: String,
    pub name: String,
    pub kind: Option<Kind>,
    pub ext: String,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub seconds: Option<f64>,
    pub pages: Option<u32>,
    pub exists: bool,
}

pub fn info(path: &str, engine: &Engine) -> Info {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok();
    let kind = kind_of(path);
    let ext = ext_of(path);
    let mut out = Info {
        path: path.to_owned(),
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        kind,
        ext: ext.clone(),
        size: meta.as_ref().map_or(0, |m| m.len()),
        exists: meta.as_ref().is_some_and(|m| m.is_file()),
        ..Info::default()
    };
    if !out.exists {
        return out;
    }
    match kind {
        Some(Kind::Image) if NATIVE_IMAGES.contains(&ext.as_str()) => {
            if let Ok((w, h)) = image::image_dimensions(p) {
                (out.width, out.height) = (Some(w), Some(h));
            }
        }
        Some(Kind::Pdf) => out.pages = pdf::pages(p),
        _ => {}
    }
    if kind.is_some_and(Kind::is_media)
        && out.width.is_none()
        && let Some(probe) = engine.tools.as_ref().and_then(|t| t.ffprobe.as_deref())
    {
        let r = ffmpeg::probe(probe, p);
        (out.width, out.height) = (r.width, r.height);
        if matches!(kind, Some(Kind::Video | Kind::Audio | Kind::Gif)) {
            out.seconds = r.seconds;
        }
    }
    out
}

/// A file (lower-case path), the side asked for and the file's time: its PNG.
type ThumbKey = (String, u32, Option<SystemTime>);
static CACHE: Mutex<Option<HashMap<ThumbKey, Vec<u8>>>> = Mutex::new(None);

/// A PNG of the file at most `side` px across, or None (sound, a document, unreadable).
pub fn thumb(path: &str, side: u32, engine: &Engine) -> Option<Vec<u8>> {
    let side = side.clamp(16, 256);
    let p = Path::new(path);
    let stamp = std::fs::metadata(p).ok()?.modified().ok();
    let key = (path.to_lowercase(), side, stamp);
    if let Some(hit) = CACHE.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(&key).cloned())) {
        return Some(hit);
    }
    let img = match kind_of(path)? {
        Kind::Image if NATIVE_IMAGES.contains(&ext_of(path).as_str()) => image::open(p).ok().or_else(|| by_ffmpeg(p, side, engine, false)),
        Kind::Image | Kind::Gif => by_ffmpeg(p, side, engine, false),
        Kind::Video => by_ffmpeg(p, side, engine, true),
        Kind::Pdf => pdf::first_page(p, side),
        _ => None,
    }?;
    let small = img.thumbnail(side, side);
    let mut png = Vec::new();
    small.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    if let Ok(mut c) = CACHE.lock() {
        let m = c.get_or_insert_with(HashMap::new);
        if m.len() >= CACHE_MAX {
            m.clear();
        }
        m.insert(key, png.clone());
    }
    Some(png)
}

/// One frame through FFmpeg (a video's at its first second), scaled down, as PNG on stdout.
fn by_ffmpeg(p: &Path, side: u32, engine: &Engine, video: bool) -> Option<image::DynamicImage> {
    let ff = &engine.tools.as_ref()?.ffmpeg;
    let mut cmd = ffmpeg::quiet(ff);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if video {
        cmd.args(["-ss", "1"]);
    }
    cmd.arg("-i").arg(p);
    let scale = format!("scale={side}:{side}:force_original_aspect_ratio=decrease");
    cmd.args(["-frames:v", "1", "-vf", &scale, "-f", "image2pipe", "-c:v", "png", "-"]);
    let out = cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).output().ok()?;
    if out.stdout.is_empty() && video {
        // shorter than a second: the first frame
        return by_ffmpeg_start(ff, p, &scale);
    }
    image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png).ok()
}

fn by_ffmpeg_start(ff: &Path, p: &Path, scale: &str) -> Option<image::DynamicImage> {
    let out = ffmpeg::quiet(ff)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(p)
        .args(["-frames:v", "1", "-vf", scale, "-f", "image2pipe", "-c:v", "png", "-"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png).ok()
}

/// `%D0%9F` and `+` back into text (the page sends `encodeURIComponent`).
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `p` and `s` of the query string.
pub fn query(uri_query: &str) -> (String, u32) {
    let mut path = String::new();
    let mut side = 96;
    for pair in uri_query.split('&') {
        if let Some(v) = pair.strip_prefix("p=") {
            path = percent_decode(v);
        } else if let Some(v) = pair.strip_prefix("s=") {
            side = v.parse().unwrap_or(96);
        }
    }
    (path, side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_decode() {
        assert_eq!(percent_decode("C%3A%5CUsers%5C%D0%9F%D1%80%D0%B8%D0%BC%D0%B5%D1%80.png"), "C:\\Users\\Пример.png");
        assert_eq!(percent_decode("a+b%20c"), "a b c");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(query("p=D%3A%5Ca.png&s=48"), ("D:\\a.png".to_owned(), 48));
        assert_eq!(query("s=x"), (String::new(), 96));
    }

    #[test]
    fn info_and_thumb_of_a_picture() {
        let d = std::env::temp_dir().join(format!("luxmorph-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let png = d.join("pic.png");
        image::RgbImage::from_pixel(400, 200, image::Rgb([1, 2, 3])).save(&png).unwrap();
        let engine = Engine::default();
        let i = info(&png.to_string_lossy(), &engine);
        assert!(i.exists);
        assert_eq!((i.kind, i.ext.as_str(), i.width, i.height, i.name.as_str()), (Some(Kind::Image), "png", Some(400), Some(200), "pic.png"));
        assert!(i.size > 0);
        let t = thumb(&png.to_string_lossy(), 96, &engine).expect("a thumbnail");
        let small = image::load_from_memory(&t).unwrap();
        assert_eq!((small.width(), small.height()), (96, 48));
        assert!(thumb(&d.join("none.png").to_string_lossy(), 96, &engine).is_none());
        let gone = info(&d.join("none.mp3").to_string_lossy(), &engine);
        assert!(!gone.exists && gone.kind == Some(Kind::Audio));
        let _ = std::fs::remove_dir_all(&d);
    }
}
