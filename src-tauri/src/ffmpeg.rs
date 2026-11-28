//! FFmpeg: where it is on this PC, what it can encode, the arguments for each target, and running it
//! with progress and a way to stop. LuxMorph never ships FFmpeg (its builds are GPL or LGPL): it uses
//! the one the person has, or helps to get it with `winget install Gyan.FFmpeg`.
//!
//! The arguments are Lux's (`convert.py`, 2026-11-28), and so is the fast path for video: into a
//! container that can hold the picture as it is, the picture is copied, not encoded ([`remux_args`]).

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::formats::{Caps, Kind};
use crate::i18n::t;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command that never flashes a console window.
pub fn quiet(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null());
    cmd
}

// ---------------------------------------------------------------- finding it

/// FFmpeg and ffprobe found together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: Option<PathBuf>,
}

/// Where to look, in order: the path from the settings, next to LuxMorph.exe, PATH as Windows has it
/// now (a winget install after LuxMorph started is seen too), winget's own folders, the usual places.
pub fn candidates(custom: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let custom = custom.trim().trim_matches('"');
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        out.push(if p.is_dir() { p.join("ffmpeg.exe") } else { p });
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(dir.join("ffmpeg.exe"));
        out.push(dir.join("ffmpeg").join("bin").join("ffmpeg.exe"));
    }
    for dir in path_dirs() {
        out.push(dir.join("ffmpeg.exe"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        out.push(local.join("Microsoft\\WinGet\\Links\\ffmpeg.exe"));
        // winget's package folder: Gyan.FFmpeg_…\ffmpeg-8.1-full_build\bin\ffmpeg.exe
        if let Ok(rd) = std::fs::read_dir(local.join("Microsoft\\WinGet\\Packages")) {
            let mut pkgs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("ffmpeg"))).collect();
            pkgs.sort();
            for pkg in pkgs {
                if let Ok(inner) = std::fs::read_dir(&pkg) {
                    for e in inner.flatten() {
                        out.push(e.path().join("bin").join("ffmpeg.exe"));
                    }
                }
                out.push(pkg.join("bin").join("ffmpeg.exe"));
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        out.push(home.join("scoop\\shims\\ffmpeg.exe"));
    }
    for fixed in ["C:\\ProgramData\\chocolatey\\bin\\ffmpeg.exe", "C:\\Program Files\\ffmpeg\\bin\\ffmpeg.exe", "C:\\ffmpeg\\bin\\ffmpeg.exe"] {
        out.push(PathBuf::from(fixed));
    }
    let mut seen = BTreeSet::new();
    out.retain(|p| seen.insert(p.to_string_lossy().to_ascii_lowercase()));
    out
}

/// The folders of PATH: this process's, and the user's and the machine's as the registry holds them now.
fn path_dirs() -> Vec<PathBuf> {
    let mut raw: Vec<String> = std::env::var("PATH").ok().into_iter().collect();
    #[cfg(windows)]
    {
        raw.push(reg_string(true, "Environment", "Path"));
        raw.push(reg_string(false, "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment", "Path"));
    }
    raw.iter()
        .flat_map(|p| p.split(';').map(str::to_owned).collect::<Vec<_>>())
        .map(|d| expand_env(d.trim().trim_matches('"')))
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// `%LOCALAPPDATA%\x` → the real folder (the registry keeps PATH unexpanded).
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(windows)]
fn reg_string(user: bool, key: &str, value: &str) -> String {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;
    let root = if user { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE };
    let (k, v) = (HSTRING::from(key), HSTRING::from(value));
    let mut size = 0u32;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    // SAFETY: first call asks for the size, the second fills a buffer of that size.
    unsafe {
        if RegGetValueW(root, &k, &v, flags, None, None, Some(&mut size)).is_err() || size == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(root, &k, &v, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)).is_err() {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
}

/// The first FFmpeg that answers `-version`, with the ffprobe beside it.
pub fn find(custom: &str) -> Option<Tools> {
    candidates(custom).into_iter().find(|p| p.is_file() && answers(p)).map(|ffmpeg| {
        let probe = ffmpeg.with_file_name("ffprobe.exe");
        Tools { ffprobe: probe.is_file().then_some(probe), ffmpeg }
    })
}

fn answers(exe: &Path) -> bool {
    quiet(exe).arg("-hide_banner").arg("-version").stdout(Stdio::piped()).stderr(Stdio::null()).output().is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"ffmpeg version"))
}

/// «8.1-full_build-www.gyan.dev» from `ffmpeg -version`.
pub fn version(exe: &Path) -> String {
    let out = quiet(exe).arg("-hide_banner").arg("-version").stdout(Stdio::piped()).stderr(Stdio::null()).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().and_then(|l| l.split_whitespace().nth(2).map(str::to_owned))).unwrap_or_default()
}

/// The encoders of `ffmpeg -encoders`.
pub fn encoders(exe: &Path) -> BTreeSet<String> {
    let out = quiet(exe).args(["-hide_banner", "-encoders"]).stdout(Stdio::piped()).stderr(Stdio::null()).output();
    out.map(|o| parse_encoders(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

/// The lines after « ------ » are « V....D libx264   libx264 H.264 … »: the second word is the name.
pub fn parse_encoders(text: &str) -> BTreeSet<String> {
    text.lines()
        .skip_while(|l| !l.trim_start().starts_with("---"))
        .skip(1)
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let flags = words.next()?;
            (flags.len() == 6 && flags.chars().next().is_some_and(|c| matches!(c, 'V' | 'A' | 'S'))).then(|| words.next().map(str::to_owned)).flatten()
        })
        .collect()
}

// ---------------------------------------------------------------- the arguments

fn q(quality: u32) -> f64 {
    f64::from(quality.clamp(1, 100))
}

/// JPEG's `-q:v` (2 best … 31 worst) for a quality 1..100.
pub fn jpeg_q(quality: u32) -> i64 {
    (31.0 - q(quality) * 0.29).round() as i64
}

/// The FFmpeg arguments (after the executable) for one file. `quality` 1..100: higher is better, bigger.
pub fn args(src: &Path, dst: &Path, to: &str, quality: u32, kind: Kind, caps: &Caps) -> Result<Vec<String>, String> {
    let qv = q(quality);
    let s = |x: &str| x.to_owned();
    let mut a: Vec<String> = vec![s("-hide_banner"), s("-nostdin"), s("-y"), s("-i"), src.to_string_lossy().into_owned()];
    let mut push = |xs: &[&str]| a.extend(xs.iter().map(|x| (*x).to_owned()));
    match to {
        "png" | "bmp" => push(&["-frames:v", "1"]),
        "jpg" => {
            // no alpha in JPEG: flatten on white instead of black
            let flat = "[0:v]format=rgba[f];color=c=white[b];[b][f]scale2ref[b][f];[b][f]overlay=format=auto:shortest=1,format=yuvj444p";
            push(&["-filter_complex", flat, "-frames:v", "1", "-q:v", &jpeg_q(quality).to_string()]);
        }
        "webp" => {
            push(&["-c:v", "libwebp", "-quality", &(qv as i64).to_string()]);
            if kind == Kind::Gif { push(&["-loop", "0"]) } else { push(&["-frames:v", "1"]) }
        }
        "avif" => {
            let enc = caps.av1().ok_or_else(|| no_encoder("AVIF"))?;
            let crf = (63.0 - qv * 0.5).round() as i64;
            push(&["-frames:v", "1", "-c:v", enc, "-still-picture", "1", "-crf", &crf.to_string()]);
        }
        "ico" => push(&["-frames:v", "1", "-vf", "scale='min(256,iw)':'min(256,ih)':force_original_aspect_ratio=decrease"]),
        "mp4" | "mov" => {
            let enc = caps.h264().ok_or_else(|| no_encoder("H.264"))?;
            push(&["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "-c:v", enc]);
            if enc == "libx264" {
                let crf = (40.0 - qv * 0.22).round() as i64; // ~18 at 100, ~29 at 50
                push(&["-preset", "medium", "-crf", &crf.to_string()]);
            } else {
                push(&["-rate_control", "quality", "-quality", &(qv as i64).to_string()]);
            }
            push(&["-pix_fmt", "yuv420p"]);
            if kind == Kind::Gif { push(&["-an"]) } else { push(&["-c:a", "aac", "-b:a", "160k"]) }
            push(&["-movflags", "+faststart"]);
        }
        "webm" => {
            let crf = (50.0 - qv * 0.2).round() as i64;
            push(&["-c:v", "libvpx-vp9", "-crf", &crf.to_string(), "-b:v", "0", "-row-mt", "1"]);
            if kind == Kind::Gif {
                push(&["-an"]);
            } else {
                let opus = caps.opus().ok_or_else(|| no_encoder("Opus"))?;
                push(&["-c:a", opus, "-b:a", "128k"]);
                if opus == "opus" {
                    push(&["-strict", "-2"]);
                }
            }
        }
        "gif" => push(&["-vf", "fps=15,scale='min(960,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer", "-loop", "0"]),
        "mp3" => push(&["-vn", "-c:a", "libmp3lame", "-q:a", &((9.0 - qv * 0.09).round() as i64).to_string()]),
        "wav" => push(&["-vn", "-c:a", "pcm_s16le"]),
        "ogg" => push(&["-vn", "-c:a", "libvorbis", "-q:a", &((qv / 10.0).round() as i64).to_string()]),
        "flac" => push(&["-vn", "-c:a", "flac"]),
        "m4a" => push(&["-vn", "-c:a", "aac", "-b:a", &format!("{}k", 96 + (qv * 1.6).round() as i64)]),
        "opus" => {
            let opus = caps.opus().ok_or_else(|| no_encoder("Opus"))?;
            push(&["-vn", "-c:a", opus, "-b:a", &format!("{}k", 48 + (qv * 1.2).round() as i64)]);
            if opus == "opus" {
                push(&["-strict", "-2"]);
            }
        }
        other => return Err(format!("{} {}", t("Не поддерживается формат", "Not supported:"), other.to_uppercase())),
    }
    a.push(dst.to_string_lossy().into_owned());
    Ok(a)
}

fn no_encoder(what: &str) -> String {
    format!("{} {what}", t("В этом FFmpeg нет кодека", "This FFmpeg has no encoder for"))
}

/// Below this quality the person wants a smaller file: video is encoded, not copied.
pub const REMUX_MIN_QUALITY: u32 = 80;
const TEXT_SUBS: [&str; 7] = ["subrip", "srt", "ass", "ssa", "mov_text", "webvtt", "text"];

/// `to` → (video codecs copied, audio codecs copied, the audio encoder otherwise, the subtitles encoder).
fn remux_rules(to: &str) -> Option<(&'static [&'static str], &'static [&'static str], &'static str, &'static str)> {
    match to {
        "mp4" => Some((&["h264", "hevc", "av1", "mpeg4"], &["aac", "mp3", "ac3", "eac3", "alac"], "aac", "mov_text")),
        "mov" => Some((&["h264", "hevc", "mpeg4", "prores", "mjpeg"], &["aac", "mp3", "ac3", "eac3", "alac", "pcm_s16le", "pcm_s24le"], "aac", "mov_text")),
        "webm" => Some((&["vp8", "vp9", "av1"], &["opus", "vorbis"], "libopus", "webvtt")),
        _ => None,
    }
}

/// The arguments that copy the video into `to`, or None when its picture must be encoded. `streams` is
/// ffprobe's `streams` (index, codec_type, codec_name, channels, disposition). A sound the target
/// cannot hold is encoded, text subtitles converted; picture subtitles, covers and fonts left out.
pub fn remux_args(src: &Path, dst: &Path, to: &str, streams: &[Value]) -> Option<Vec<String>> {
    let (video_ok, audio_ok, audio_enc, subs_enc) = remux_rules(to)?;
    let (mut maps, mut codecs) = (Vec::<String>::new(), Vec::<String>::new());
    let (mut videos, mut audios, mut subs) = (0, 0, 0);
    for s in streams {
        let Some(index) = s.get("index").and_then(Value::as_i64) else { continue };
        let kind = s.get("codec_type").and_then(Value::as_str).unwrap_or("");
        let codec = s.get("codec_name").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
        match kind {
            "video" => {
                if s.pointer("/disposition/attached_pic").and_then(Value::as_i64).unwrap_or(0) != 0 {
                    continue; // a cover picture
                }
                if !video_ok.contains(&codec.as_str()) {
                    return None;
                }
                maps.extend(["-map".into(), format!("0:{index}")]);
                if codec == "hevc" && to != "webm" {
                    codecs.extend([format!("-tag:v:{videos}"), "hvc1".into()]); // what Windows' and Apple's players look for
                }
                videos += 1;
            }
            "audio" => {
                maps.extend(["-map".into(), format!("0:{index}")]);
                if !audio_ok.contains(&codec.as_str()) {
                    let channels = s.get("channels").and_then(Value::as_i64).unwrap_or(2);
                    let rate = if channels <= 2 { "192k" } else { "448k" };
                    codecs.extend([format!("-c:a:{audios}"), audio_enc.into(), format!("-b:a:{audios}"), rate.into()]);
                }
                audios += 1;
            }
            "subtitle" if TEXT_SUBS.contains(&codec.as_str()) => {
                maps.extend(["-map".into(), format!("0:{index}")]);
                subs += 1;
            }
            _ => {}
        }
    }
    if videos == 0 {
        return None;
    }
    let _ = audios;
    if subs > 0 {
        codecs.extend(["-c:s".into(), subs_enc.into()]);
    }
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-i"].map(String::from).to_vec();
    a.push(src.to_string_lossy().into_owned());
    a.extend(maps);
    a.extend(["-c".into(), "copy".into()]);
    a.extend(codecs);
    a.extend(["-max_muxing_queue_size".into(), "4096".into()]);
    if to != "webm" {
        a.extend(["-movflags".into(), "+faststart".into()]);
    }
    a.push(dst.to_string_lossy().into_owned());
    Some(a)
}

// ---------------------------------------------------------------- ffprobe

/// ffprobe's streams of a file, or None (no ffprobe, or it cannot read the file).
pub fn streams(ffprobe: &Path, src: &Path) -> Option<Vec<Value>> {
    let out = quiet(ffprobe)
        .args(["-v", "error", "-show_entries", "stream=index,codec_type,codec_name,channels,width,height:stream_disposition=attached_pic:format=duration", "-of", "json"])
        .arg(src)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    v.get("streams").and_then(Value::as_array).cloned()
}

/// A file's length in seconds and its picture's size, for the list's line and the progress.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub seconds: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

pub fn probe(ffprobe: &Path, src: &Path) -> Probe {
    let out = quiet(ffprobe)
        .args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,width,height:stream_disposition=attached_pic", "-of", "json"])
        .arg(src)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    out.ok().and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok()).map(|v| parse_probe(&v)).unwrap_or_default()
}

pub fn parse_probe(v: &Value) -> Probe {
    let seconds = v.pointer("/format/duration").and_then(|d| d.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| d.as_f64())).filter(|s| s.is_finite() && *s > 0.0);
    let video = v.get("streams").and_then(Value::as_array).and_then(|ss| {
        ss.iter().find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video") && s.pointer("/disposition/attached_pic").and_then(Value::as_i64).unwrap_or(0) == 0)
    });
    let dim = |k: &str| video.and_then(|s| s.get(k)).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    Probe { seconds, width: dim("width"), height: dim("height") }
}

// ---------------------------------------------------------------- running it

/// One FFmpeg run that can be stopped from another thread.
#[derive(Default)]
pub struct Running {
    child: Mutex<Option<Child>>,
    pub stopped: AtomicBool,
}

impl Running {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(mut c) = self.child.lock()
            && let Some(child) = c.as_mut()
        {
            let _ = child.kill();
        }
    }
}

/// Runs FFmpeg with `args` (the output last); `progress(0..=99)` while it works when the length is known.
/// Ok(true) = it finished well.
pub fn run(exe: &Path, args: &[String], seconds: Option<f64>, running: &Running, mut progress: impl FnMut(u32)) -> Result<bool, String> {
    if running.stopped.load(Ordering::SeqCst) {
        return Ok(false);
    }
    let Some((out, head)) = args.split_last() else { return Err("no arguments".into()) };
    let mut cmd = quiet(exe);
    cmd.args(head).args(["-progress", "pipe:1", "-nostats"]).arg(out).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("FFmpeg: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Ok(mut c) = running.child.lock() {
        *c = Some(child);
    }
    // the last lines of stderr say why it failed
    let tail = std::thread::spawn(move || {
        let mut last: Vec<String> = Vec::new();
        if let Some(err) = stderr {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if last.len() == 6 {
                    last.remove(0);
                }
                last.push(line);
            }
        }
        last
    });
    let mut shown = 0u32;
    if let Some(out) = stdout {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Some(rest), Some(total)) = (line.strip_prefix("out_time_us="), seconds)
                && let Ok(us) = rest.trim().parse::<f64>()
            {
                let pct = ((us / 1e6 / total) * 100.0).clamp(0.0, 99.0) as u32;
                if pct >= shown + 2 {
                    shown = pct;
                    progress(pct);
                }
            }
        }
    }
    let status = running.child.lock().ok().and_then(|mut c| c.take()).map(|mut ch| ch.wait());
    let lines = tail.join().unwrap_or_default();
    if running.stopped.load(Ordering::SeqCst) {
        return Ok(false);
    }
    match status {
        Some(Ok(s)) if s.success() => Ok(true),
        Some(Ok(_)) => {
            log::info!("ffmpeg failed: {}", lines.join(" | "));
            Ok(false)
        }
        Some(Err(e)) => Err(e.to_string()),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn caps() -> Caps {
        Caps { encoders: Some(["libx264", "libwebp", "libaom-av1", "libvpx-vp9", "libopus", "libmp3lame", "libvorbis"].map(String::from).into_iter().collect()), ..Caps::default() }
    }

    fn joined(a: &[String]) -> String {
        a.join(" ")
    }

    #[test]
    fn arguments_per_target() {
        let (src, dst) = (Path::new("C:\\in\\a.mkv"), Path::new("C:\\out\\a.mp4"));
        let a = args(src, dst, "mp4", 80, Kind::Video, &caps()).unwrap();
        assert_eq!(&a[..5], ["-hide_banner", "-nostdin", "-y", "-i", "C:\\in\\a.mkv"]);
        assert_eq!(a.last().unwrap(), "C:\\out\\a.mp4", "the output is last");
        let s = joined(&a);
        assert!(s.contains("-c:v libx264 -preset medium -crf 22") && s.contains("-c:a aac") && s.contains("+faststart"), "{s}");
        let gif = joined(&args(Path::new("a.gif"), Path::new("a.mp4"), "mp4", 80, Kind::Gif, &caps()).unwrap());
        assert!(gif.contains("-an"), "a GIF has no sound: {gif}");
        let jpg = joined(&args(Path::new("a.png"), Path::new("a.jpg"), "jpg", 100, Kind::Image, &caps()).unwrap());
        assert!(jpg.contains("color=c=white") && jpg.contains("-q:v 2"), "{jpg}");
        assert_eq!(jpeg_q(1), 31);
        let webp = joined(&args(Path::new("a.gif"), Path::new("a.webp"), "webp", 70, Kind::Gif, &caps()).unwrap());
        assert!(webp.contains("-loop 0") && !webp.contains("-frames:v"), "an animated GIF stays animated: {webp}");
        let mp3 = joined(&args(Path::new("a.wav"), Path::new("a.mp3"), "mp3", 100, Kind::Audio, &caps()).unwrap());
        assert!(mp3.contains("-vn -c:a libmp3lame -q:a 0"), "{mp3}");
        assert!(args(Path::new("a.wav"), Path::new("a.xyz"), "xyz", 80, Kind::Audio, &caps()).is_err());
    }

    #[test]
    fn windows_own_h264_without_x264() {
        let mf = Caps { encoders: Some(["h264_mf", "opus"].map(String::from).into_iter().collect()), ..Caps::default() };
        let s = joined(&args(Path::new("a.mkv"), Path::new("a.mp4"), "mp4", 60, Kind::Video, &mf).unwrap());
        assert!(s.contains("-c:v h264_mf -rate_control quality -quality 60") && !s.contains("-crf"), "{s}");
        let o = joined(&args(Path::new("a.wav"), Path::new("a.opus"), "opus", 50, Kind::Audio, &mf).unwrap());
        assert!(o.contains("-c:a opus") && o.contains("-strict -2"), "FFmpeg's own Opus is experimental: {o}");
        let none = Caps { encoders: Some(BTreeSet::new()), ..Caps::default() };
        assert!(args(Path::new("a.mkv"), Path::new("a.mp4"), "mp4", 60, Kind::Video, &none).is_err());
    }

    #[test]
    fn mkv_into_mp4_is_copied() {
        let streams = vec![
            json!({"index": 0, "codec_type": "video", "codec_name": "hevc", "disposition": {"attached_pic": 0}}),
            json!({"index": 1, "codec_type": "audio", "codec_name": "flac", "channels": 6}),
            json!({"index": 2, "codec_type": "audio", "codec_name": "aac", "channels": 2}),
            json!({"index": 3, "codec_type": "subtitle", "codec_name": "subrip"}),
            json!({"index": 4, "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}),
            json!({"index": 5, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}),
            json!({"index": 6, "codec_type": "attachment", "codec_name": "ttf"}),
        ];
        let a = remux_args(Path::new("a.mkv"), Path::new("a.mp4"), "mp4", &streams).expect("copied");
        let s = joined(&a);
        assert!(s.contains("-map 0:0 -map 0:1 -map 0:2 -map 0:3 -c copy"), "{s}");
        assert!(!s.contains("0:4") && !s.contains("0:5") && !s.contains("0:6"), "picture subtitles, covers and fonts stay out: {s}");
        assert!(s.contains("-tag:v:0 hvc1"), "{s}");
        assert!(s.contains("-c:a:0 aac -b:a:0 448k") && !s.contains("-c:a:1"), "FLAC 5.1 is encoded, AAC copied: {s}");
        assert!(s.contains("-c:s mov_text") && s.contains("+faststart"), "{s}");
        let vp9 = [json!({"index": 0, "codec_type": "video", "codec_name": "vp9"})];
        assert!(remux_args(Path::new("a.mkv"), Path::new("a.mp4"), "mp4", &vp9).is_none(), "VP9 cannot go into MP4 as it is");
        let webm = remux_args(Path::new("a.mkv"), Path::new("a.webm"), "webm", &vp9).unwrap();
        assert!(!joined(&webm).contains("faststart"));
        assert!(remux_args(Path::new("a.mkv"), Path::new("a.gif"), "gif", &vp9).is_none());
        assert!(remux_args(Path::new("a.mkv"), Path::new("a.mp4"), "mp4", &[json!({"index": 0, "codec_type": "audio", "codec_name": "aac"})]).is_none(), "no picture, nothing to copy");
    }

    #[test]
    fn encoders_list() {
        let text = "Encoders:\n V..... = Video\n ------\n V....D libx264              libx264 H.264\n A....D aac                  AAC (Advanced Audio Coding)\n V....D h264_mf              H264 via MediaFoundation\n S..... mov_text             3GPP Timed Text subtitle\n";
        let e = parse_encoders(text);
        assert!(e.contains("libx264") && e.contains("aac") && e.contains("h264_mf") && e.contains("mov_text"), "{e:?}");
        assert!(!e.contains("Video") && !e.contains("="), "{e:?}");
    }

    #[test]
    fn probe_reads_length_and_size() {
        let v = json!({"format": {"duration": "12.5"}, "streams": [{"codec_type": "video", "width": 640, "height": 0, "disposition": {"attached_pic": 1}}, {"codec_type": "video", "width": 1920, "height": 1080, "disposition": {"attached_pic": 0}}]});
        assert_eq!(parse_probe(&v), Probe { seconds: Some(12.5), width: Some(1920), height: Some(1080) });
        assert_eq!(parse_probe(&json!({"format": {"duration": "N/A"}})), Probe::default());
    }

    #[test]
    fn env_and_candidates() {
        // SAFETY: tests run on one thread here for this variable only.
        unsafe { std::env::set_var("LUXMORPH_TEST_DIR", "D:\\x") };
        assert_eq!(expand_env("%LUXMORPH_TEST_DIR%\\bin"), "D:\\x\\bin");
        assert_eq!(expand_env("%NOPE_NOT_SET_42%\\bin"), "%NOPE_NOT_SET_42%\\bin");
        assert_eq!(expand_env("50%"), "50%");
        let c = candidates("D:\\tools\\ffmpeg.exe");
        assert_eq!(c[0], PathBuf::from("D:\\tools\\ffmpeg.exe"), "the settings' path first");
        let mut seen = BTreeSet::new();
        assert!(c.iter().all(|p| seen.insert(p.to_string_lossy().to_ascii_lowercase())), "no path twice");
    }

    /// The real FFmpeg of this PC, when there is one: a picture made, converted and probed.
    #[test]
    fn a_real_conversion_when_ffmpeg_is_here() {
        let Some(tools) = find("") else {
            eprintln!("no FFmpeg on this PC: skipped");
            return;
        };
        let dir = std::env::temp_dir().join(format!("luxmorph-ff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        image::RgbaImage::from_pixel(64, 48, image::Rgba([200, 80, 40, 128])).save(&png).unwrap();
        let mut caps = Caps { encoders: Some(encoders(&tools.ffmpeg)), ..Caps::default() };
        assert!(caps.encodes("jpg") && caps.encodes("png"), "FFmpeg always has PNG and JPEG");
        caps.pdf = false;
        let jpg = dir.join("a.jpg");
        let a = args(&png, &jpg, "jpg", 85, Kind::Image, &caps).unwrap();
        let mut seen = Vec::new();
        assert!(run(&tools.ffmpeg, &a, None, &Running::default(), |p| seen.push(p)).unwrap());
        let out = image::open(&jpg).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (64, 48));
        let px = out.get_pixel(10, 10);
        assert!(px[0] > 200 && px[1] > 140, "half-transparent orange on white is light: {px:?}");
        assert!(!version(&tools.ffmpeg).is_empty());
        let stopped = Running::default();
        stopped.stop();
        assert!(!run(&tools.ffmpeg, &a, None, &stopped, |_| {}).unwrap(), "a stopped run does not start");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
