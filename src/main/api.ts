/**
 * The window's link to the shell (src-tauri/src/main.rs), and a stand-in for it when the page runs in a
 * plain browser (`bun run dev`), so the window can be looked at without Tauri.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { KindCode } from "../common/i18n.ts";

export interface Settings {
  lang: string;
  autostart: boolean;
  key_open: string;
  ring: boolean;
  /** «ctrl», «alt», «shift» or a combination: «ctrl+shift». */
  ring_key: string;
  quality: number;
  out: "near" | "folder";
  out_dir: string;
  to: Record<KindCode, string>;
  ffmpeg: string;
  /** Where the keys work: everywhere, everywhere but `apps`, only in `apps`. */
  apps_mode: "all" | "except" | "only";
  /** Programs by exe name, lower-case. */
  apps: string[];
  /** Ask GitHub for a new version when the settings open. */
  updates: boolean;
}

/** `update_check`: GitHub's latest release against this build. */
export interface UpdateCheck {
  current: string;
  latest: string;
  newer: boolean;
  page: string;
  size: number;
}

/** A program with a window open now (`apps_running`). */
export interface Running {
  exe: string;
  title: string;
}

export interface EngineView {
  ffmpeg: boolean;
  ffmpeg_path: string;
  ffmpeg_version: string;
  ffprobe: boolean;
  winget: boolean;
  pdf: boolean;
  office: string[];
}

export interface View {
  settings: Settings;
  lang: string;
  version: string;
  out_label: string;
  out_path: string;
  key_ok: boolean | null;
  engine: EngineView;
  busy: boolean;
}

export interface Info {
  path: string;
  name: string;
  kind: KindCode | null;
  ext: string;
  size: number;
  width: number | null;
  height: number | null;
  seconds: number | null;
  pages: number | null;
  exists: boolean;
}

export interface Formats {
  files: Array<{ path: string; kind: KindCode | null }>;
  targets: string[];
  labels: Record<string, string>;
  busy: boolean;
  ffmpeg: boolean;
  out_dir: string;
  lang: string;
}

export interface Recent {
  src: string;
  dst: string;
  to: string;
  at: number;
}

export interface Outcome {
  src: string | null;
  dst: string | null;
  ok: boolean;
  error: string | null;
  pages?: number;
}

export type ConvertEvent = { type: "convert.progress"; job: string; file: string; percent: number } | { type: "convert.done"; job: string; results: Outcome[] };

export const tauri = isTauri();

export function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return tauri ? invoke<T>(cmd, args) : demoCall<T>(cmd, args);
}

/** A small picture of a file, made by the shell (`files.rs`); none in a plain browser. */
export function thumbUrl(path: string, side = 96): string {
  return tauri ? `http://thumb.localhost/?p=${encodeURIComponent(path)}&s=${side}` : "";
}

/** Which kind a path is, as the shell decides (`formats.rs`), for the demo and the first paint. */
export function kindOf(path: string): KindCode | null {
  const ext = (/\.([a-z0-9]+)$/i.exec(path)?.[1] ?? "").toLowerCase();
  const table: Record<KindCode, string[]> = {
    image: ["png", "jpg", "jpeg", "webp", "avif", "bmp", "tif", "tiff", "heic", "heif", "ico", "jfif"],
    gif: ["gif"],
    video: ["mp4", "mov", "mkv", "webm", "avi", "m4v", "wmv", "flv", "mpg", "mpeg", "3gp", "ts"],
    audio: ["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus", "wma", "aiff", "aif"],
    pdf: ["pdf"],
    doc: ["docx", "doc", "docm", "rtf", "odt"],
    sheet: ["xlsx", "xlsm", "xls", "ods", "csv"],
    slides: ["pptx", "pptm", "ppt", "odp"],
  };
  for (const [k, exts] of Object.entries(table)) if (exts.includes(ext)) return k as KindCode;
  return null;
}

// ---------------------------------------------------------------- the browser stand-in

const browserLang = (): string => (typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("ru") ? "ru" : "en");

let demo: View = {
  settings: {
    lang: "auto",
    autostart: false,
    key_open: "Ctrl+Alt+M",
    ring: true,
    ring_key: "ctrl",
    quality: 80,
    out: "near",
    out_dir: "",
    to: { image: "jpg", gif: "mp4", video: "mp4", audio: "mp3", pdf: "png", doc: "pdf", sheet: "pdf", slides: "pdf" },
    ffmpeg: "",
    apps_mode: "all",
    apps: [],
    updates: true,
  },
  lang: browserLang(),
  version: "0.2.0",
  out_label: "",
  out_path: "",
  key_ok: true,
  engine: { ffmpeg: true, ffmpeg_path: "C:\\ffmpeg\\bin\\ffmpeg.exe", ffmpeg_version: "8.1", ffprobe: true, winget: true, pdf: true, office: ["Word", "Excel"] },
  busy: false,
};

if (typeof location !== "undefined" && !tauri) {
  const q = new URLSearchParams(location.search);
  // «?fonts=open»: the bundled fonts, as everyone gets them (the README's pictures)
  if (q.get("fonts") === "open") document.documentElement.dataset.fonts = "open";
  if (q.get("still") === "1") document.documentElement.dataset.still = "";
  const mode = q.get("apps");
  if (mode === "except" || mode === "only") demo.settings = { ...demo.settings, apps_mode: mode, apps: ["photoshop.exe", "cs2.exe"] };
}

const DEMO_TARGETS: Record<KindCode, string[]> = {
  image: ["png", "jpg", "webp", "avif", "ico", "bmp", "pdf"],
  gif: ["mp4", "webm", "png", "webp"],
  video: ["mp4", "webm", "gif", "mov", "mp3", "wav", "m4a"],
  audio: ["mp3", "wav", "ogg", "flac", "m4a", "opus"],
  pdf: ["png", "jpg", "docx"],
  doc: ["pdf", "docx"],
  sheet: ["pdf"],
  slides: ["pdf"],
};

let demoFilesGiven = false;

/** The browser's «convert»: progress every 200 ms, then done (the second file of a batch fails). */
type Listener = (e: ConvertEvent) => void;
export const demoListeners: Listener[] = [];

function demoCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const a = args ?? {};
  if (cmd === "settings_set") {
    const patch = (a.patch ?? {}) as Partial<Settings> & { to?: Partial<Settings["to"]> };
    demo = { ...demo, settings: { ...demo.settings, ...patch, to: { ...demo.settings.to, ...(patch.to ?? {}) } } };
    if (patch.lang) demo.lang = patch.lang === "auto" ? browserLang() : patch.lang;
    if (patch.out_dir !== undefined) demo.out_label = patch.out_dir ? (demo.lang === "ru" ? "Документы\\Конвертер" : "Documents\\Converter") : "";
  }
  if (cmd === "app_view" || cmd === "settings_set" || cmd === "ffmpeg_check") return Promise.resolve(structuredClone(demo) as T);
  if (cmd === "settings_pick_folder") {
    demo.settings = { ...demo.settings, out: "folder", out_dir: "C:\\Users\\you\\Documents\\Converter" };
    demo.out_label = demo.lang === "ru" ? "Документы\\Конвертер" : "Documents\\Converter";
    demo.out_path = demo.settings.out_dir;
    return Promise.resolve(structuredClone(demo) as T);
  }
  if (cmd === "settings_keys_pause") return Promise.resolve(demo.key_ok as T);
  if (cmd === "files_pick") {
    return Promise.resolve(["C:\\Users\\you\\Pictures\\IMG_2041.HEIC", "C:\\Users\\you\\Pictures\\IMG_2042.HEIC", "C:\\Users\\you\\Videos\\trip.mkv", "C:\\Users\\you\\Documents\\report.docx"] as T);
  }
  if (cmd === "files_take") {
    // «?files=1»: the list starts with a batch (once), as if dropped on the window
    const q = typeof location !== "undefined" ? new URLSearchParams(location.search) : null;
    if (q?.get("files") === "1" && !demoFilesGiven) {
      demoFilesGiven = true;
      return Promise.resolve(["C:\\Users\\you\\Pictures\\IMG_2041.HEIC", "C:\\Users\\you\\Pictures\\IMG_2042.HEIC", "C:\\Users\\you\\Pictures\\IMG_2047.HEIC", "C:\\Users\\you\\Videos\\trip.mkv", "C:\\Users\\you\\Documents\\report.docx"] as T);
    }
    return Promise.resolve([] as T);
  }
  if (cmd === "file_info") {
    const paths = (a.paths ?? []) as string[];
    return Promise.resolve(
      paths.map((p, i) => {
        const kind = kindOf(p);
        return {
          path: p,
          name: p.split("\\").pop() ?? p,
          kind,
          ext: (p.split(".").pop() ?? "").toLowerCase(),
          size: 1_200_000 + i * 2_345_678,
          // a phone's photo, a Full HD video
          width: kind === "image" ? 4032 : kind === "video" ? 1920 : null,
          height: kind === "image" ? 3024 : kind === "video" ? 1080 : null,
          seconds: kind === "video" || kind === "audio" ? 95 + i : null,
          pages: kind === "pdf" ? 12 : null,
          exists: true,
        } satisfies Info;
      }) as T,
    );
  }
  if (cmd === "convert_formats") {
    const paths = (a.paths ?? []) as string[];
    const kinds = paths.map(kindOf);
    const sets = kinds.map((k) => new Set(k ? DEMO_TARGETS[k] : []));
    let common = sets.length ? [...sets[0]].filter((t) => sets.every((s) => s.has(t))) : [];
    if (paths.length >= 2 && kinds.every((k) => k === "image" || k === "pdf")) common = [...common, "merge"];
    return Promise.resolve({ files: paths.map((p, i) => ({ path: p, kind: kinds[i] })), targets: common, labels: { merge: demo.lang === "ru" ? "Один PDF" : "One PDF" }, busy: false, ffmpeg: true, out_dir: "", lang: demo.lang } satisfies Formats as T);
  }
  if (cmd === "convert_run") {
    const paths = (a.paths ?? []) as string[];
    const to = String(a.to);
    const job = `demo${Math.random().toString(16).slice(2, 6)}`;
    let p = 0;
    const timer = window.setInterval(() => {
      p += 20;
      for (const f of paths) demoListeners.forEach((l) => l({ type: "convert.progress", job, file: f, percent: Math.min(100, p) }));
      if (p >= 100) {
        window.clearInterval(timer);
        const results: Outcome[] =
          to === "merge"
            ? [{ src: paths[0], dst: `${paths[0].replace(/\.[^.]+$/, "")} и ещё ${paths.length - 1}.pdf`, ok: true, error: null, pages: 7 }]
            : paths.map((f, i) => (i === 1 ? { src: f, dst: null, ok: false, error: demo.lang === "ru" ? "FFmpeg не справился с этим файлом" : "FFmpeg could not convert this file" } : { src: f, dst: f.replace(/\.[^.]+$/, `.${to}`), ok: true, error: null }));
        demoListeners.forEach((l) => l({ type: "convert.done", job, results }));
      }
    }, 200);
    return Promise.resolve({ job, files: paths.length, to } as T);
  }
  if (cmd === "recent_list") return Promise.resolve([{ src: "C:\\a\\photo.heic", dst: "C:\\Users\\you\\Pictures\\photo.jpg", to: "jpg", at: Date.now() - 600_000 }] as T);
  if (cmd === "recent_forget") return Promise.resolve([] as T);
  if (cmd === "update_check") {
    const newer = typeof location !== "undefined" && new URLSearchParams(location.search).get("update") === "1";
    return Promise.resolve({ current: demo.version, latest: newer ? "0.3.0" : demo.version, newer, page: "https://github.com/timaTyannn/LuxMorph/releases", size: 9_000_000 } satisfies UpdateCheck as T);
  }
  if (cmd === "apps_running") {
    return Promise.resolve([
      { exe: "chrome.exe", title: "New tab" },
      { exe: "explorer.exe", title: "Pictures" },
      { exe: "photoshop.exe", title: "Adobe Photoshop 2026" },
      { exe: "telegram.exe", title: "Telegram" },
    ] satisfies Running[] as T);
  }
  console.log("demo", cmd, args);
  return Promise.resolve(null as T);
}
