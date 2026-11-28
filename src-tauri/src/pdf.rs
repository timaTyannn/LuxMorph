//! PDF through PDFium (BSD-3-Clause, the engine of Chromium's PDF viewer) and pdfium-render:
//! - pages → PNG / JPG at 150 dpi (one page → `name.png`, more → `name (PNG)\name-01.png`…);
//! - PDFs and pictures → one PDF, in the given order (a picture is a page, its longer side as A4's);
//! - the number of pages, and a small picture of the first page for the list.
//!
//! The DLL is inside LuxMorph.exe, gzipped (build.rs, scripts/fetch-pdfium.ps1); the first use writes
//! it to `%LOCALAPPDATA%\LuxMorph\pdfium-<version>.dll` and binds it once for the process.
//! Everything here blocks: the converter calls it on the job's own thread.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{DynamicImage, ImageEncoder, RgbImage, RgbaImage};
use pdfium_render::prelude::*;

use crate::formats::{Kind, NATIVE_IMAGES, ext_of, unique_dir};
use crate::i18n::t;

pub const VERSION: &str = "8125";
const DLL_GZ: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../vendor/pdfium/bin/pdfium.dll.gz"));
/// Pages are drawn at this many dots per inch.
pub const DPI: f32 = 150.0;
/// A picture's page: its longer side as long as A4's (in points).
const A4_LONG_PT: f32 = 842.0;

static BOUND: OnceLock<Result<(), String>> = OnceLock::new();

/// Where the DLL is written.
pub fn dll_path() -> PathBuf {
    crate::paths::local_dir().join(format!("pdfium-{VERSION}.dll"))
}

/// The DLL unpacked (once; again only if the file there is not the same size).
fn ensure_dll() -> Result<PathBuf, String> {
    let mut raw = Vec::with_capacity(8 << 20);
    flate2::read::GzDecoder::new(DLL_GZ).read_to_end(&mut raw).map_err(|e| format!("pdfium.dll: {e}"))?;
    let path = dll_path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() == raw.len() as u64) {
        return Ok(path);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, &raw).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, &path).is_err() {
        // another LuxMorph wrote it meanwhile, or it is loaded: fine if it is whole
        let _ = std::fs::remove_file(&tmp);
        if !std::fs::metadata(&path).is_ok_and(|m| m.len() == raw.len() as u64) {
            return Err(format!("{} {}", t("Не записать", "Cannot write"), path.display()));
        }
    }
    Ok(path)
}

/// A handle to PDFium (bound the first time).
pub fn pdfium() -> Result<Pdfium, String> {
    let bound = BOUND.get_or_init(|| {
        let path = ensure_dll()?;
        let bindings = Pdfium::bind_to_library(&path).map_err(|e| format!("PDFium: {e}"))?;
        let _first = Pdfium::new(bindings);
        log::info!("PDFium {VERSION} bound from {}", path.display());
        Ok(())
    });
    match bound {
        Ok(()) => Ok(Pdfium::default()),
        Err(e) => Err(e.clone()),
    }
}

/// PDFium works here.
pub fn ready() -> bool {
    pdfium().is_ok()
}

fn open_error(e: &PdfiumError, name: &str) -> String {
    let password = matches!(e, PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError));
    if password { format!("«{name}» {}", t("под паролем", "is password-protected")) } else { format!("«{name}» {}", t("не открывается", "does not open")) }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A PDF's pages, or None (missing, broken, under a password).
pub fn pages(path: &Path) -> Option<u32> {
    let pdfium = pdfium().ok()?;
    let doc = pdfium.load_pdf_from_file(path, None).ok()?;
    Some(doc.pages().len().max(0) as u32)
}

/// The first page drawn `side` px across its longer side.
pub fn first_page(path: &Path, side: u32) -> Option<DynamicImage> {
    let pdfium = pdfium().ok()?;
    let doc = pdfium.load_pdf_from_file(path, None).ok()?;
    let page = doc.pages().get(0).ok()?;
    let landscape = page.width().value > page.height().value;
    let cfg = if landscape { PdfRenderConfig::new().set_target_width(side as i32) } else { PdfRenderConfig::new().set_target_height(side as i32) };
    page.render_with_config(&cfg).ok()?.as_image().ok()
}

/// Writes a picture as PNG or JPEG (white under any transparency for JPEG).
pub fn save_picture(img: &DynamicImage, dst: &Path, to: &str, quality: u32) -> Result<(), String> {
    let file = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    if to == "jpg" {
        let rgb = on_white(img);
        image::codecs::jpeg::JpegEncoder::new_with_quality(w, quality.clamp(1, 100) as u8)
            .write_image(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
            .map_err(|e| e.to_string())
    } else {
        let rgba = img.to_rgba8();
        image::codecs::png::PngEncoder::new(w).write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())
    }
}

/// The picture over white, alpha gone.
pub fn on_white(img: &DynamicImage) -> RgbImage {
    let rgba: RgbaImage = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = u32::from(p[3]);
        let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        out.put_pixel(x, y, image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
    }
    out
}

/// The pages of `src` as PNG / JPG. One page → `dst_one`; more → a folder «name (PNG)» in `folder`.
pub fn render(src: &Path, dst_one: &Path, folder: &Path, to: &str, quality: u32, stop: &AtomicBool, mut on_page: impl FnMut(u32, u32)) -> Result<Vec<PathBuf>, String> {
    let pdfium = pdfium()?;
    let doc = pdfium.load_pdf_from_file(src, None).map_err(|e| open_error(&e, &name_of(src)))?;
    let count = doc.pages().len().max(0) as u32;
    if count == 0 {
        return Err(t("В PDF нет страниц", "The PDF has no pages").into());
    }
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "pdf".into());
    let names: Vec<PathBuf> = if count == 1 {
        vec![dst_one.to_path_buf()]
    } else {
        let out = unique_dir(folder, &format!("{stem} ({})", to.to_uppercase()));
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let digits = count.to_string().len().max(2);
        (1..=count).map(|i| out.join(format!("{stem}-{i:0digits$}.{to}"))).collect()
    };
    let cfg = PdfRenderConfig::new().scale_page_by_factor(DPI / 72.0);
    let mut done = Vec::with_capacity(names.len());
    for (i, name) in names.iter().enumerate() {
        if stop.load(Ordering::SeqCst) {
            return Err(crate::convert::STOPPED.into());
        }
        let page = doc.pages().get(i as i32).map_err(|e| e.to_string())?;
        let img = page.render_with_config(&cfg).and_then(|b| b.as_image()).map_err(|_| format!("{} {}", t("Не нарисовать страницу", "Cannot draw page"), i + 1))?;
        save_picture(&img, name, to, quality).map_err(|_| format!("{} {}", t("Не сохранилась страница", "Not saved: page"), i + 1))?;
        done.push(name.clone());
        on_page(i as u32 + 1, count);
    }
    Ok(done)
}

/// A picture read for a PDF page: the built-in decoder for PNG, JPEG, BMP and ICO, FFmpeg for the rest
/// (HEIC, AVIF, WEBP, TIFF…).
fn read_picture(src: &Path, ffmpeg: Option<&Path>, tmp: &Path) -> Result<DynamicImage, String> {
    let name = name_of(src);
    if NATIVE_IMAGES.contains(&ext_of(&src.to_string_lossy()).as_str())
        && let Ok(img) = image::open(src)
    {
        return Ok(img);
    }
    let ffmpeg = ffmpeg.ok_or_else(|| format!("«{name}»: {}", t("нужен FFmpeg, чтобы прочитать", "FFmpeg is needed to read it")))?;
    let png = tmp.join("page.png");
    let ok = crate::ffmpeg::quiet(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(src)
        .args(["-frames:v", "1", "-pix_fmt", "rgba"])
        .arg(&png)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        return Err(format!("«{name}» {}", t("не прочитать", "cannot be read")));
    }
    image::open(&png).map_err(|_| format!("«{name}» {}", t("не прочитать", "cannot be read")))
}

/// PDFs (all their pages) and pictures (a page each) → one PDF at `dst`, in the given order. Returns the
/// number of pages.
pub fn to_one_pdf(sources: &[(PathBuf, Kind)], dst: &Path, quality: u32, ffmpeg: Option<&Path>, stop: &AtomicBool, mut on_item: impl FnMut(u32, u32)) -> Result<u32, String> {
    let pdfium = pdfium()?;
    let mut out = pdfium.create_new_pdf().map_err(|e| e.to_string())?;
    let tmp = std::env::temp_dir().join(format!("luxmorph-pdf-{}-{}", std::process::id(), crate::convert::next_id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| {
        for (k, (src, kind)) in sources.iter().enumerate() {
            if stop.load(Ordering::SeqCst) {
                return Err(crate::convert::STOPPED.to_owned());
            }
            if *kind == Kind::Pdf {
                let part = pdfium.load_pdf_from_file(src, None).map_err(|e| open_error(&e, &name_of(src)))?;
                out.pages_mut().append(&part).map_err(|_| format!("«{}» {}", name_of(src), t("не вставляется", "cannot be added")))?;
            } else {
                let img = read_picture(src, ffmpeg, &tmp)?;
                // a JPEG inside the PDF: photos stay small; never below 90 here
                let jpg = tmp.join(format!("{k}.jpg"));
                save_picture(&img, &jpg, "jpg", quality.max(90))?;
                let (w, h) = (img.width().max(1) as f32, img.height().max(1) as f32);
                let scale = A4_LONG_PT / w.max(h);
                let (pw, ph) = (w * scale, h * scale);
                let mut page = out.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(pw), PdfPoints::new(ph))).map_err(|e| e.to_string())?;
                let mut obj = PdfPageImageObject::new_from_jpeg_file(&out, &jpg).map_err(|e| e.to_string())?;
                obj.scale(pw, ph).map_err(|e| e.to_string())?;
                page.objects_mut().add_image_object(obj).map_err(|e| e.to_string())?;
            }
            on_item(k as u32 + 1, sources.len() as u32);
        }
        let n = out.pages().len().max(0) as u32;
        out.save_to_file(dst).map_err(|e| format!("{}: {e}", t("PDF не сохранился", "The PDF was not saved")))?;
        Ok(n)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("luxmorph-pdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn white_under_transparency() {
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        let rgb = on_white(&DynamicImage::ImageRgba8(img));
        assert_eq!(rgb.get_pixel(0, 0).0, [255, 255, 255]);
        assert_eq!(rgb.get_pixel(1, 0).0, [0, 0, 0]);
    }

    /// The whole round: pictures → one PDF, its pages counted, drawn back as PNG and JPG.
    #[test]
    fn pictures_to_pdf_and_back() {
        let d = dir("round");
        let a = d.join("a.png");
        let b = d.join("b.jpg");
        RgbaImage::from_pixel(300, 200, image::Rgba([30, 120, 200, 255])).save(&a).unwrap();
        DynamicImage::ImageRgb8(RgbImage::from_pixel(100, 400, image::Rgb([220, 40, 40]))).save(&b).unwrap();
        let one = d.join("one.pdf");
        let stop = AtomicBool::new(false);
        let mut steps = Vec::new();
        let n = to_one_pdf(&[(a.clone(), Kind::Image), (b.clone(), Kind::Image)], &one, 90, None, &stop, |k, n| steps.push((k, n))).unwrap();
        assert_eq!(n, 2);
        assert_eq!(steps, [(1, 2), (2, 2)]);
        assert_eq!(pages(&one), Some(2));
        // a PDF and a picture into another PDF: 3 pages
        let two = d.join("two.pdf");
        assert_eq!(to_one_pdf(&[(one.clone(), Kind::Pdf), (a.clone(), Kind::Image)], &two, 80, None, &stop, |_, _| {}).unwrap(), 3);
        // the pages drawn back: a folder «two (PNG)» with two-digit names
        let pngs = render(&two, &d.join("two.png"), &d, "png", 80, &stop, |_, _| {}).unwrap();
        assert_eq!(pngs.len(), 3);
        assert_eq!(pngs[0], d.join("two (PNG)").join("two-01.png"));
        let first = image::open(&pngs[0]).unwrap().to_rgb8();
        // 842 pt long side at 150 dpi ≈ 1754 px
        assert!((1700..1800).contains(&first.width()), "{}", first.width());
        let mid = first.get_pixel(first.width() / 2, first.height() / 2).0;
        assert!(mid[2] > 150 && mid[0] < 80, "the blue picture is on the page: {mid:?}");
        // one page → the file itself
        let single = d.join("single.pdf");
        to_one_pdf(&[(b.clone(), Kind::Image), (b.clone(), Kind::Image)], &single, 80, None, &stop, |_, _| {}).unwrap();
        let jpgs = render(&single, &d.join("single.jpg"), &d, "jpg", 70, &stop, |_, _| {}).unwrap();
        assert_eq!(jpgs.len(), 2);
        assert!(first_page(&single, 96).is_some_and(|i| i.height() == 96), "the list's small picture");
        // stopped before the first page
        stop.store(true, Ordering::SeqCst);
        assert!(render(&two, &d.join("x.png"), &d, "png", 80, &stop, |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_files_say_so() {
        let d = dir("broken");
        let bad = d.join("bad.pdf");
        std::fs::write(&bad, b"%PDF-1.4 not really").unwrap();
        assert_eq!(pages(&bad), None);
        let stop = AtomicBool::new(false);
        let err = render(&bad, &d.join("bad.png"), &d, "png", 80, &stop, |_, _| {}).unwrap_err();
        assert!(err.contains("bad.pdf"), "{err}");
        let heic = d.join("x.heic");
        std::fs::write(&heic, b"nope").unwrap();
        let err = to_one_pdf(&[(heic, Kind::Image), (bad, Kind::Pdf)], &d.join("o.pdf"), 80, None, &stop, |_, _| {}).unwrap_err();
        assert!(err.contains("FFmpeg"), "HEIC without FFmpeg: {err}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
