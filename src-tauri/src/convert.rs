//! The converter: what a batch of files can become, running a batch (one job at a time, a file after
//! another, on a thread of its own), its progress and its end as events to every window, cancelling,
//! and «Recent» (the last results that still exist, `%APPDATA%\LuxMorph\recent.json`).
//!
//! Events (`luxmorph://convert`): `{type: "convert.progress", job, file, percent}` and
//! `{type: "convert.done", job, results: [{src, dst, ok, error, pages?}]}`; `luxmorph://recent` when the
//! list changes. The shapes are Lux's protocol (§22), so the ring page reads them as Lux's does.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Runtime};

use crate::ffmpeg::{self, Tools};
use crate::formats::{Caps, FILES_MAX, Kind, TARGET_ORDER, kind_of, out_path};
use crate::i18n::t;
use crate::{office, pdf};

pub const EVENT: &str = "luxmorph://convert";
pub const EVENT_RECENT: &str = "luxmorph://recent";
/// The error a stopped step returns (shown as «Stopped»).
pub const STOPPED: &str = "\u{1}stopped";
pub const RECENT_MAX: usize = 12;
const OFFICE_TIMEOUT: Duration = Duration::from_secs(180);

static IDS: AtomicU64 = AtomicU64::new(1);

pub fn next_id() -> u64 {
    IDS.fetch_add(1, Ordering::SeqCst)
}

/// What this PC has, found once and again on «Check» (or when the FFmpeg path changes).
#[derive(Clone, Debug, Default)]
pub struct Engine {
    pub caps: Caps,
    pub tools: Option<Tools>,
    pub ffmpeg_version: String,
}

pub fn detect(custom_ffmpeg: &str) -> Engine {
    let started = Instant::now();
    let tools = ffmpeg::find(custom_ffmpeg);
    let encoders = tools.as_ref().map(|t| ffmpeg::encoders(&t.ffmpeg));
    let ffmpeg_version = tools.as_ref().map(|t| ffmpeg::version(&t.ffmpeg)).unwrap_or_default();
    let caps = Caps { encoders, pdf: pdf::ready(), office: office::installed() };
    log::info!(
        "engine: FFmpeg {} ({} encoders), PDFium {}, Office {:?}, in {} ms",
        tools.as_ref().map_or("none".to_owned(), |t| format!("{} at {}", ffmpeg_version, t.ffmpeg.display())),
        caps.encoders.as_ref().map_or(0, |e| e.len()),
        if caps.pdf { "ready" } else { "not loaded" },
        caps.office,
        started.elapsed().as_millis()
    );
    Engine { caps, tools, ffmpeg_version }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Recent {
    pub src: String,
    pub dst: String,
    pub to: String,
    /// ms since 1970
    pub at: u64,
}

/// One result of a batch.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Outcome {
    pub src: Option<String>,
    pub dst: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
}

impl Outcome {
    fn failed(src: &str, why: &str) -> Outcome {
        let why = if why == STOPPED { t("Остановлено", "Stopped").to_owned() } else { why.to_owned() };
        Outcome { src: Some(src.to_owned()), dst: None, ok: false, error: Some(why), pages: None }
    }
}

/// A running job's handles for «Cancel».
#[derive(Default)]
struct Job {
    stop: AtomicBool,
    ffmpeg: ffmpeg::Running,
    office: office::Ours,
}

impl Job {
    fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.ffmpeg.stop();
        self.office.kill_all();
    }
}

pub struct Converter {
    engine: RwLock<Option<Arc<Engine>>>,
    jobs: Mutex<HashMap<String, Arc<Job>>>,
    /// One job at a time: FFmpeg already uses every core.
    turn: Arc<Mutex<()>>,
    recent: Mutex<Vec<Recent>>,
    recent_path: Option<PathBuf>,
}

impl Converter {
    pub fn new(recent_path: Option<PathBuf>) -> Converter {
        let recent = recent_path.as_deref().map(load_recent).unwrap_or_default();
        Converter { engine: RwLock::new(None), jobs: Mutex::new(HashMap::new()), turn: Arc::new(Mutex::new(())), recent: Mutex::new(recent), recent_path }
    }

    /// A converter with a given engine (the tests).
    #[cfg(test)]
    pub fn with_engine(engine: Engine, recent_path: Option<PathBuf>) -> Converter {
        let c = Converter::new(recent_path);
        *c.engine.write().unwrap() = Some(Arc::new(engine));
        c
    }

    pub fn engine(&self, custom_ffmpeg: &str) -> Arc<Engine> {
        if let Some(e) = self.engine.read().ok().and_then(|e| e.clone()) {
            return e;
        }
        self.refresh(custom_ffmpeg)
    }

    pub fn refresh(&self, custom_ffmpeg: &str) -> Arc<Engine> {
        let e = Arc::new(detect(custom_ffmpeg));
        if let Ok(mut slot) = self.engine.write() {
            *slot = Some(e.clone());
        }
        e
    }

    pub fn busy(&self) -> bool {
        self.jobs.lock().map(|j| !j.is_empty()).unwrap_or(false)
    }

    // ------------------------------------------------------------ what can become what

    pub fn formats(&self, paths: &[String], custom_ffmpeg: &str) -> Result<Value, String> {
        let files = check_paths(paths, false)?;
        let engine = self.engine(custom_ffmpeg);
        let targets = engine.caps.targets_for(&files);
        let labels: serde_json::Map<String, Value> = targets.iter().filter(|x| **x == "merge").map(|x| ((*x).to_owned(), json!(t("Один PDF", "One PDF")))).collect();
        Ok(json!({
            "files": files.iter().map(|p| json!({"path": p, "kind": kind_of(p).map(Kind::code)})).collect::<Vec<_>>(),
            "targets": targets,
            "labels": labels,
            "busy": self.busy(),
            "ffmpeg": engine.caps.ffmpeg(),
        }))
    }

    // ------------------------------------------------------------ «Recent»

    pub fn recent(&self) -> Vec<Recent> {
        self.recent.lock().map(|r| r.iter().filter(|x| Path::new(&x.dst).exists()).cloned().collect()).unwrap_or_default()
    }

    pub fn forget(&self, dst: &str) -> Vec<Recent> {
        let key = dst.to_lowercase();
        if let Ok(mut r) = self.recent.lock() {
            r.retain(|x| x.dst.to_lowercase() != key);
        }
        self.save_recent();
        self.recent()
    }

    fn remember(&self, results: &[Outcome], to: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let done: Vec<Recent> = results.iter().filter(|r| r.ok).filter_map(|r| Some(Recent { src: r.src.clone()?, dst: r.dst.clone()?, to: to.to_owned(), at: now })).collect();
        if done.is_empty() {
            return;
        }
        if let Ok(mut r) = self.recent.lock() {
            let fresh: Vec<String> = done.iter().map(|d| d.dst.to_lowercase()).collect();
            r.retain(|x| !fresh.contains(&x.dst.to_lowercase()));
            let mut next: Vec<Recent> = done.into_iter().rev().collect();
            next.append(&mut r);
            next.truncate(RECENT_MAX);
            *r = next;
        }
        self.save_recent();
    }

    fn save_recent(&self) {
        let (Some(path), Ok(r)) = (&self.recent_path, self.recent.lock()) else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string(&json!({ "items": *r })).unwrap_or_default();
        if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)) {
            log::warn!("cannot save the recent conversions: {e}");
        }
    }

    // ------------------------------------------------------------ running

    pub fn cancel(&self, job: &str) -> bool {
        let j = self.jobs.lock().ok().and_then(|m| m.get(job).cloned());
        match j {
            Some(j) => {
                log::info!("convert {job}: cancel");
                j.cancel();
                true
            }
            None => false,
        }
    }

    /// Starts a batch; returns its id at once. The work goes on a thread of its own.
    pub fn run<R: Runtime>(self: &Arc<Self>, app: &AppHandle<R>, paths: &[String], to: &str, quality: u32, out_dir: Option<PathBuf>, custom_ffmpeg: &str) -> Result<Value, String> {
        let files = check_paths(paths, true)?;
        let to = to.to_ascii_lowercase();
        if !TARGET_ORDER.contains(&to.as_str()) {
            return Err(t("В какой формат?", "Into which format?").into());
        }
        let engine = self.engine(custom_ffmpeg);
        if to == "merge" {
            if !engine.caps.can_merge(&files) {
                return Err(t("В один PDF собираются два и больше PDF или картинок", "One PDF takes two or more PDFs or pictures").into());
            }
        } else {
            let bad: Vec<String> = files.iter().filter(|p| !engine.caps.can(p, &to)).map(|p| file_name(p)).collect();
            if !bad.is_empty() {
                return Err(format!("{} {}: {}", t("В", "Cannot make"), to.to_uppercase(), bad.into_iter().take(3).collect::<Vec<_>>().join(", ")));
            }
        }
        if let Some(dir) = &out_dir
            && !dir.is_dir()
        {
            std::fs::create_dir_all(dir).map_err(|_| t("Папки для результата нет", "The output folder is not there").to_owned())?;
        }
        let id = format!("cv_{:x}{:04x}", SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) & 0xffff, next_id());
        let job = Arc::new(Job::default());
        if let Ok(mut m) = self.jobs.lock() {
            m.insert(id.clone(), job.clone());
        }
        let (me, app, job_id, count, target) = (self.clone(), app.clone(), id.clone(), files.len(), to.clone());
        let q = quality.clamp(1, 100);
        let spawned = std::thread::Builder::new().name(format!("luxmorph-{id}")).spawn(move || {
            let turn = me.turn.clone();
            let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
            let results = work(&app, &job_id, &job, &engine, &files, &to, q, out_dir.as_deref());
            if let Ok(mut m) = me.jobs.lock() {
                m.remove(&job_id);
            }
            me.remember(&results, if to == "merge" { "pdf" } else { &to });
            log::info!("convert {job_id}: {} of {} ok", results.iter().filter(|r| r.ok).count(), files.len());
            let _ = app.emit(EVENT, json!({ "type": "convert.done", "job": job_id, "results": results }));
            let _ = app.emit(EVENT_RECENT, json!({ "items": me.recent() }));
        });
        if let Err(e) = spawned {
            if let Ok(mut m) = self.jobs.lock() {
                m.remove(&id);
            }
            return Err(e.to_string());
        }
        Ok(json!({ "job": id, "files": count, "to": target }))
    }
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_owned())
}

fn check_paths(paths: &[String], must_exist: bool) -> Result<Vec<String>, String> {
    if paths.is_empty() {
        return Err(t("Какие файлы конвертировать?", "Which files?").into());
    }
    if paths.len() > FILES_MAX {
        return Err(format!("{} {FILES_MAX}", t("Не больше файлов за раз:", "At most this many files at once:")));
    }
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        if !Path::new(p).is_absolute() {
            return Err(t("Нужен полный путь к файлу", "A full path is needed").into());
        }
        if kind_of(p).is_none() {
            return Err(format!("«{}» {}", file_name(p), t("не умею конвертировать", "is not a format I convert")));
        }
        if must_exist && !Path::new(p).is_file() {
            return Err(format!("{} {}", t("Нет файла:", "No such file:"), file_name(p)));
        }
        out.push(p.clone());
    }
    Ok(out)
}

fn load_recent(path: &Path) -> Vec<Recent> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let items = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out: Vec<Recent> = items.into_iter().filter_map(|i| serde_json::from_value(i).ok()).collect();
    out.truncate(RECENT_MAX);
    out
}

fn progress<R: Runtime>(app: &AppHandle<R>, job: &str, file: &str, percent: u32) {
    let _ = app.emit(EVENT, json!({ "type": "convert.progress", "job": job, "file": file, "percent": percent.min(100) }));
}

/// The batch itself, on the job's thread.
#[allow(clippy::too_many_arguments)]
fn work<R: Runtime>(app: &AppHandle<R>, job_id: &str, job: &Job, engine: &Engine, files: &[String], to: &str, quality: u32, folder: Option<&Path>) -> Vec<Outcome> {
    let ffmpeg = engine.tools.as_ref().map(|t| t.ffmpeg.as_path());
    let mut results = Vec::with_capacity(files.len());
    if to == "merge" {
        let first = Path::new(&files[0]);
        let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let named = first.with_file_name(format!("{stem} {} {}", t("и ещё", "and"), files.len() - 1) + if crate::i18n::current() == crate::i18n::Lang::En { " more" } else { "" });
        let dst = out_path(&named, "pdf", folder);
        progress(app, job_id, &files[0], 0);
        let sources: Vec<(PathBuf, Kind)> = files.iter().map(|f| (PathBuf::from(f), kind_of(f).unwrap_or(Kind::Image))).collect();
        let r = pdf::to_one_pdf(&sources, &dst, quality, ffmpeg, &job.stop, |k, n| progress(app, job_id, &files[0], k * 100 / n.max(1)));
        results.push(match r {
            Ok(pages) => Outcome { src: Some(files[0].clone()), dst: Some(dst.to_string_lossy().into_owned()), ok: true, error: None, pages: Some(pages) },
            Err(e) => {
                let _ = std::fs::remove_file(&dst);
                Outcome::failed(&files[0], &e)
            }
        });
        progress(app, job_id, &files[0], 100);
        return results;
    }
    let mut session: Option<office::Session> = None;
    for src_text in files {
        if job.stop.load(Ordering::SeqCst) {
            results.push(Outcome::failed(src_text, STOPPED));
            continue;
        }
        let src = Path::new(src_text);
        let kind = kind_of(src_text).unwrap_or(Kind::Image);
        let mut dst = out_path(src, to, folder);
        progress(app, job_id, src_text, 0);
        let mut pages = None;
        let r: Result<(), String> = if kind.is_media() && to != "pdf" {
            media(app, job_id, job, engine, src, &dst, to, quality, kind)
        } else if kind == Kind::Image {
            pdf::to_one_pdf(&[(src.to_path_buf(), Kind::Image)], &dst, quality, ffmpeg, &job.stop, |_, _| {}).map(drop)
        } else if kind == Kind::Pdf && (to == "png" || to == "jpg") {
            let parent = folder.map(Path::to_path_buf).or_else(|| src.parent().map(Path::to_path_buf)).unwrap_or_default();
            pdf::render(src, &dst, &parent, to, quality, &job.stop, |k, n| progress(app, job_id, src_text, (k * 100 / n.max(1)).min(99))).map(|done| {
                pages = Some(done.len() as u32);
                if let Some(first) = done.first() {
                    dst = first.clone();
                }
            })
        } else {
            office_step(job, &mut session, src, &dst, kind, to)
        };
        let ok = r.is_ok() && dst.is_file() && dst.metadata().is_ok_and(|m| m.len() > 0);
        if ok {
            results.push(Outcome { src: Some(src_text.clone()), dst: Some(dst.to_string_lossy().into_owned()), ok: true, error: None, pages });
        } else {
            if pages.is_none() {
                let _ = std::fs::remove_file(&dst);
            }
            let why = r.err().unwrap_or_else(|| t("Файл не получился", "The file did not come out").into());
            results.push(Outcome::failed(src_text, &why));
        }
        progress(app, job_id, src_text, 100);
    }
    drop(session);
    results
}

/// One picture, video or sound through FFmpeg; a video into another container is copied when it can be.
#[allow(clippy::too_many_arguments)]
fn media<R: Runtime>(app: &AppHandle<R>, job_id: &str, job: &Job, engine: &Engine, src: &Path, dst: &Path, to: &str, quality: u32, kind: Kind) -> Result<(), String> {
    let tools = engine.tools.as_ref().ok_or_else(|| t("Нет FFmpeg", "No FFmpeg").to_owned())?;
    let src_text = src.to_string_lossy().into_owned();
    let length = tools.ffprobe.as_deref().map(|p| ffmpeg::probe(p, src)).and_then(|p| p.seconds);
    let tell = |p: u32| progress(app, job_id, &src_text, p);
    if kind == Kind::Video
        && quality >= ffmpeg::REMUX_MIN_QUALITY
        && let Some(probe) = tools.ffprobe.as_deref()
        && let Some(streams) = ffmpeg::streams(probe, src)
        && let Some(args) = ffmpeg::remux_args(src, dst, to, &streams)
    {
        if ffmpeg::run(&tools.ffmpeg, &args, length, &job.ffmpeg, tell)? && dst.metadata().is_ok_and(|m| m.len() > 0) {
            log::info!("convert {job_id}: {} copied into {to}", src.extension().map(|e| e.to_string_lossy()).unwrap_or_default());
            return Ok(());
        }
        let _ = std::fs::remove_file(dst);
        if job.stop.load(Ordering::SeqCst) {
            return Err(STOPPED.into());
        }
        log::info!("convert {job_id}: copying into {to} failed, encoding instead");
    }
    let args = ffmpeg::args(src, dst, to, quality, kind, &engine.caps)?;
    if ffmpeg::run(&tools.ffmpeg, &args, length, &job.ffmpeg, |p| progress(app, job_id, &src_text, p))? {
        Ok(())
    } else if job.stop.load(Ordering::SeqCst) {
        Err(STOPPED.into())
    } else {
        Err(t("FFmpeg не справился с этим файлом", "FFmpeg could not convert this file").into())
    }
}

/// A document through Office, with a watchdog: a call that hangs over 3 minutes has its Office killed.
fn office_step(job: &Job, session: &mut Option<office::Session>, src: &Path, dst: &Path, kind: Kind, to: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let s = session.get_or_insert_with(|| office::Session::new(job.office.clone()));
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let ours = job.office.clone();
        let hung = Arc::new(AtomicBool::new(false));
        let flag = hung.clone();
        let _ = std::thread::Builder::new().name("luxmorph-office-watch".into()).spawn(move || {
            if rx.recv_timeout(OFFICE_TIMEOUT).is_err() {
                log::warn!("office: no answer in {} s, killing it", OFFICE_TIMEOUT.as_secs());
                flag.store(true, Ordering::SeqCst);
                ours.kill_all();
            }
        });
        let r = s.convert(src, dst, kind, to);
        let _ = tx.send(());
        if job.stop.load(Ordering::SeqCst) {
            *session = None;
            return Err(STOPPED.into());
        }
        if hung.load(Ordering::SeqCst) {
            *session = None;
            return Err(t("Office не ответил за 3 минуты", "Office did not answer in 3 minutes").into());
        }
        r.map_err(|e| {
            log::info!("office: {e}");
            office::error_line(&e)
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (job, session, src, dst, kind, to, OFFICE_TIMEOUT);
        Err("Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::Office;
    use std::collections::BTreeSet;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("luxmorph-conv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn mock() -> tauri::App<tauri::test::MockRuntime> {
        tauri::test::mock_builder().build(tauri::test::mock_context(tauri::test::noop_assets())).expect("a mock app")
    }

    fn wait_idle(c: &Converter) {
        let until = Instant::now() + Duration::from_secs(60);
        while c.busy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!c.busy(), "the job ended");
    }

    #[test]
    fn paths_are_checked() {
        let c = Converter::with_engine(Engine::default(), None);
        assert!(c.formats(&[], "").is_err());
        assert!(c.formats(&["relative.png".into()], "").is_err());
        assert!(c.formats(&["C:\\a\\b.zip".into()], "").is_err());
        let too_many: Vec<String> = (0..=FILES_MAX).map(|i| format!("C:\\a\\{i}.png")).collect();
        assert!(c.formats(&too_many, "").is_err());
        let v = c.formats(&["C:\\a\\b.png".into()], "").unwrap();
        assert_eq!(v["files"][0]["kind"], "image");
        assert_eq!(v["targets"], json!([]), "no FFmpeg, no PDFium in this engine: nothing");
        assert_eq!(v["busy"], false);
    }

    #[test]
    fn recent_keeps_twelve_that_exist() {
        let d = temp("recent");
        let file = d.join("recent.json");
        let c = Converter::with_engine(Engine::default(), Some(file.clone()));
        let made: Vec<Outcome> = (0..14)
            .map(|i| {
                let dst = d.join(format!("{i}.jpg"));
                std::fs::write(&dst, b"x").unwrap();
                Outcome { src: Some(format!("C:\\{i}.png")), dst: Some(dst.to_string_lossy().into_owned()), ok: true, error: None, pages: None }
            })
            .collect();
        c.remember(&made, "jpg");
        let r = c.recent();
        assert_eq!(r.len(), RECENT_MAX);
        assert!(r[0].dst.ends_with("13.jpg"), "newest first: {}", r[0].dst);
        std::fs::remove_file(d.join("13.jpg")).unwrap();
        assert!(c.recent()[0].dst.ends_with("12.jpg"), "a result that is gone is not shown");
        let again = Converter::with_engine(Engine::default(), Some(file.clone()));
        assert_eq!(again.recent().len(), RECENT_MAX - 1, "kept on disk");
        let left = again.forget(&d.join("12.JPG").to_string_lossy());
        assert!(!left.iter().any(|x| x.dst.ends_with("12.jpg")), "forgotten whatever the case");
        c.remember(&[Outcome { src: None, dst: None, ok: false, error: Some("x".into()), pages: None }], "jpg");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// PDFium only (no FFmpeg, no Office): two pictures → «One PDF» → pages back as PNG, through the
    /// real job thread and its events.
    #[test]
    fn a_batch_through_the_job_thread() {
        let d = temp("batch");
        let a = d.join("a.png");
        let b = d.join("b.png");
        image::RgbaImage::from_pixel(40, 30, image::Rgba([10, 200, 10, 255])).save(&a).unwrap();
        image::RgbaImage::from_pixel(30, 40, image::Rgba([200, 10, 10, 255])).save(&b).unwrap();
        let engine = Engine { caps: Caps { encoders: None, pdf: true, office: BTreeSet::new() }, tools: None, ffmpeg_version: String::new() };
        let c = Arc::new(Converter::with_engine(engine, Some(d.join("recent.json"))));
        let app = mock();
        let paths = vec![a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()];
        let f = c.formats(&paths, "").unwrap();
        assert_eq!(f["targets"], json!(["pdf", "merge"]));
        assert_eq!(f["labels"]["merge"], json!(t("Один PDF", "One PDF")));
        let r = c.run(app.handle(), &paths, "merge", 80, None, "").unwrap();
        assert!(r["job"].as_str().unwrap().starts_with("cv_"));
        wait_idle(&c);
        let merged = c.recent();
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].to, "pdf");
        assert_eq!(pdf::pages(Path::new(&merged[0].dst)), Some(2));
        // each picture its own PDF
        c.run(app.handle(), &paths, "pdf", 80, Some(d.join("out")), "").unwrap();
        wait_idle(&c);
        assert!(d.join("out").join("a.pdf").is_file() && d.join("out").join("b.pdf").is_file());
        // a PDF → PNG pages: a folder, the result is the first page
        let pdfs = vec![merged[0].dst.clone()];
        c.run(app.handle(), &pdfs, "png", 80, None, "").unwrap();
        wait_idle(&c);
        let top = &c.recent()[0];
        assert!(top.dst.ends_with("-1.png") || top.dst.ends_with("-01.png"), "{}", top.dst);
        // refused before any thread: a sound into PDF, a missing file, an unknown target
        assert!(c.run(app.handle(), &["C:\\x.mp3".into()], "pdf", 80, None, "").is_err());
        assert!(c.run(app.handle(), &paths, "docx", 80, None, "").is_err());
        assert!(c.run(app.handle(), &paths, "zip", 80, None, "").is_err());
        assert!(!c.cancel("cv_none"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_stopped_file_says_so() {
        let o = Outcome::failed("C:\\a.png", STOPPED);
        assert_eq!(o.error.as_deref(), Some(t("Остановлено", "Stopped")));
        assert!(!o.ok);
        let _ = Office::Word;
    }
}
