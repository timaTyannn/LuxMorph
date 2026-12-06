/**
 * The ring of formats at the cursor (shell: src-tauri/src/ring.rs, label `ring`, 320 × 320). After Lux's
 * ring (DesignHub tools-spec §5, §8.2–8.3); the behaviour follows Filee (MIT), the code is our own.
 * - The shell shows the window when something is dragged with the key held; nothing is drawn until the
 *   drag enters with files (the shell's own drop target, `luxmorph://ring-drag`). Then the formats; if
 *   `convert_formats` takes over 100 ms, 6 empty sectors and «Reading the files» meanwhile.
 * - Front: the formats EVERY file can become, sector 0 at the top, clockwise. Back (Tab, the wheel, the
 *   right button): «Open in LuxMorph». No common format: the back at once. The converter busy: the
 *   formats muted, «Still converting».
 * - Drop on a format: `convert_run`; the ring shrinks to a 44 px circle of progress where it was dropped,
 *   a plaque beside it; then done / partly / an error.
 */
import "../common/theme.css";
import "./ring.css";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { ICONS } from "../common/icons.ts";
import { baseName, dirName, extOf, files, kindCount, kindWords, midEllipsis, pages, secs, setLang, t, type KindCode } from "../common/i18n.ts";
import { C, SIDE, labelAt, placeSmall, sectorAt, sectorPath } from "./geometry.ts";

type Json = Record<string, unknown>;
type Phase = "idle" | "armed" | "ring" | "small";
type Small = "work" | "done" | "part" | "error";
interface Sector {
  id: string;
  label: string;
  sub?: string;
  ico?: string;
}

const CIRCLE = 44;
const HOLD_MS: Record<Small, number> = { work: 0, done: 4000, part: 6000, error: 8000 };
const AUDIO_OF_VIDEO = new Set(["mp3", "wav", "m4a"]);

const isObj = (v: unknown): v is Json => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const esc = (s: string): string => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);
/** Words rather than an extension («One PDF»): the text font, not the mono one. */
const words = (s: string): boolean => /[a-zа-яё]/.test(s);

function iconSvg(name: string, x: number, y: number): string {
  const i = ICONS[name];
  if (!i) return "";
  return `<svg class="ico" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="17.4" height="17.4" viewBox="-0.7 -0.7 17.4 17.4"><path d="${i.d}" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
}

// ---------------------------------------------------------------- the page

document.body.className = "rg-body";
// nothing on the ring starts an HTML drag of its own
document.addEventListener("dragstart", (e) => e.preventDefault(), true);
const ringBox = document.createElement("div");
ringBox.className = "rg-ringbox";
const svgHost = document.createElement("div");
svgHost.className = "rg-svg";
const mid = document.createElement("div");
mid.className = "rg-mid";
mid.innerHTML = `<svg class="rg-spark" width="18" height="18" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2c.6 5.4 4.6 9.4 10 10-5.4.6-9.4 4.6-10 10-.6-5.4-4.6-9.4-10-10 5.4-.6 9.4-4.6 10-10Z"/></svg><b class="rg-l1"></b><span class="rg-l2"></span><span class="rg-tab"><kbd>TAB</kbd><span></span></span>`;
ringBox.append(svgHost, mid);
const small = document.createElement("div");
small.className = "rg-small";
document.body.append(ringBox, small);

let phase: Phase = "idle";
let paths: string[] = [];
let kinds: KindCode[] = [];
/** null: the files have not come yet. */
let front: Sector[] | null = null;
let flipped = false;
let hover = -1;
let busy = false;
let outDir = "";
let note = "";
let armSeq = 0;
let ringKey = "";
let showTimer = 0;
/** The × on the progress circle only once the cursor has left it after the drop (a stray click cancels). */
let xReady = false;
let at = { x: C, y: C };
let job = "";
let total = 0;
const percents = new Map<string, number>();
let to = "";
let smallState: Small = "work";
let result: { ok: string[]; bad: string[]; error: string; pages: number } = { ok: [], bad: [], error: "", pages: 0 };
let labels: Record<string, string> = {};
/** The job is Office's: no percent, seconds. */
let slow = false;
let started = 0;
let secsTimer = 0;
let holdTimer = 0;
let inside = false;

const back = (): Sector[] => [{ id: "open", label: t("ringOpen"), ico: "open" }];

/** The Office program a job goes through («via Word»); empty when LuxMorph does it itself. */
function officeOf(ks: string[], target: string): string {
  if (target === "docx") return "Word";
  if (target !== "pdf") return "";
  if (ks.includes("doc")) return "Word";
  if (ks.includes("sheet")) return "Excel";
  if (ks.includes("slides")) return "PowerPoint";
  return "";
}

/** A line into the log (`ring page:`): the steps and the errors. */
const log = (text: string, level: "info" | "error" = "info"): void =>
  void (isTauri() ? invoke("ring_log", { level, text }).catch(() => undefined) : console.info("[ring]", text));
window.addEventListener("error", (e) => log(`${e.message} at ${e.filename}:${e.lineno}`, "error"));
window.addEventListener("unhandledrejection", (e) => log(`unhandled: ${String(e.reason)}`, "error"));
const state = (s: string): void => void (isTauri() ? invoke("ring_state", { state: s }).catch(() => undefined) : undefined);
/** The window shows and takes the mouse only inside this rounded box (the shell's SetWindowRgn). */
const region = (x: number, y: number, w: number, h: number, r: number): void => void (isTauri() ? invoke("ring_region", { x, y, w, h, r }).catch(() => undefined) : undefined);

const sectors = (): Sector[] => (front === null ? Array.from({ length: 6 }, (_, i) => ({ id: `_${i}`, label: "" })) : flipped || !front.length ? back() : front);
const onBack = (): boolean => front !== null && (flipped || !front.length);

/** «3 × HEIC» for one format, «3 картинки» for one kind, else «3 файла». */
function countHtml(): string {
  const n = paths.length;
  const exts = new Set(paths.map(extOf));
  if (exts.size === 1) return `${n}<i>×</i>${esc([...exts][0] || "FILE")}`;
  const k = new Set(kinds);
  if (k.size === 1) {
    const word = kindCount([...k][0], n).replace(/^\d+\s/, "");
    return `${n}<i>${esc(word)}</i>`;
  }
  return `${n}<i>${esc(files(n).replace(/^\d+\s/, ""))}</i>`;
}

function whereTo(): string {
  if (outDir) return t("ringInFolder", baseName(outDir));
  return paths.length === 1 ? t("ringNearOne") : t("ringNearMany");
}

function render(): void {
  document.body.dataset.phase = phase;
  if (phase !== "ring") return;
  const list = sectors();
  const n = list.length;
  const muted = busy && !onBack() && front !== null;
  const key = `${front === null}|${flipped}|${muted}|${list.map((s) => s.id).join(",")}`;
  if (key !== ringKey) {
    ringKey = key;
    svgHost.innerHTML = `<svg width="${SIDE}" height="${SIDE}" viewBox="0 0 ${SIDE} ${SIDE}" aria-hidden="true">
      <g class="rg-secs${front === null ? " empty" : ""}${muted ? " muted" : ""}">
      ${list
        .map((s, i) => {
          const l = labelAt(i, n);
          let label = "";
          if (s.ico) {
            label = `${iconSvg(s.ico, l.x - 8.7, l.y - 19)}<text class="rg-word" x="${l.x.toFixed(1)}" y="${(l.y + 12).toFixed(1)}">${esc(s.label)}</text>`;
          } else if (s.label && words(s.label)) {
            label = `<text class="rg-word" x="${l.x.toFixed(1)}" y="${(l.y + 4).toFixed(1)}">${esc(s.label)}</text>`;
          } else if (s.label) {
            label = `<text class="rg-fmt" x="${l.x.toFixed(1)}" y="${(l.y + (s.sub ? 1 : 5)).toFixed(1)}">${esc(s.label)}</text>`;
            if (s.sub) label += `<text class="rg-sub" x="${l.x.toFixed(1)}" y="${(l.y + 14).toFixed(1)}">${esc(s.sub)}</text>`;
          }
          // one target fills the ring: it lights up but never moves (a push would lift the whole ring)
          const push = n === 1 ? { dx: 0, dy: 0 } : l;
          return `<g class="rg-s" style="--dx:${push.dx.toFixed(2)}px;--dy:${push.dy.toFixed(2)}px;--i:${i}"><path d="${sectorPath(i, n)}"/>${label}</g>`;
        })
        .join("")}
      </g>
      <circle class="rg-centre" cx="${C}" cy="${C}" r="58"/>
    </svg>`;
  }
  svgHost.querySelectorAll(".rg-s").forEach((g, i) => g.classList.toggle("on", (i === hover || (n === 1 && hover >= 0)) && !muted && front !== null));
  const l1 = mid.querySelector<HTMLElement>(".rg-l1")!;
  const l2 = mid.querySelector<HTMLElement>(".rg-l2")!;
  const tab = mid.querySelector<HTMLElement>(".rg-tab")!;
  mid.dataset.mode = "";
  l1.classList.remove("wrap");
  tab.hidden = true;
  if (front === null) {
    l1.innerHTML = "";
    l2.textContent = note || t("ringLooking");
  } else if (!front.length) {
    mid.dataset.mode = "none";
    l1.textContent = t("noTargets");
    l2.textContent = kinds.length > 1 && new Set(kinds).size > 1 ? kindWords(kinds) : note || t("ringOther");
  } else if (onBack()) {
    l1.innerHTML = countHtml();
    l2.textContent = t("ringOther");
    tab.hidden = false;
    tab.querySelector("span")!.textContent = t("ringFormats");
  } else if (hover >= 0 && !muted) {
    const exts = new Set(paths.map(extOf));
    const from = exts.size === 1 ? [...exts][0] : "";
    const s = list[n === 1 ? 0 : hover];
    if (s.id === "merge") {
      l1.innerHTML = countHtml();
      l2.textContent = t("ringJoin");
    } else {
      l1.classList.toggle("wrap", words(s.label));
      l1.innerHTML = `${esc(from)}${from ? "<i>→</i>" : "<i>→ </i>"}${words(s.label) ? `<i>${esc(s.label)}</i>` : esc(s.label)}`;
      const via = officeOf(kinds, s.id);
      l2.textContent = via ? t("via", via) : s.id === "pdf" && kinds.every((k) => k === "image") && paths.length > 1 ? t("ringPerPage", files(paths.length)) : whereTo();
    }
  } else {
    const single = list.length === 1 && !muted;
    if (single) {
      const exts = new Set(paths.map(extOf));
      const from = exts.size === 1 ? [...exts][0] : "";
      l1.innerHTML = `${esc(from)}${from ? "<i>→</i>" : "<i>→ </i>"}${esc(list[0].label)}`;
    } else l1.innerHTML = countHtml();
    l2.textContent = muted ? t("ringBusy") : single ? t("ringDropAll") : t("ringDrop");
    tab.hidden = false;
    tab.querySelector("span")!.textContent = t("ringMore");
  }
}

// ---------------------------------------------------------------- the ring's life

/** The shell showed the window at the cursor: nothing drawn until files come in. */
function arm(): void {
  armSeq += 1;
  window.clearTimeout(holdTimer);
  window.clearTimeout(showTimer);
  delete document.body.dataset.closing;
  document.body.removeAttribute("data-away");
  phase = "armed";
  paths = [];
  kinds = [];
  front = null;
  flipped = false;
  hover = -1;
  busy = false;
  note = "";
  ringKey = "";
  inside = false;
  small.innerHTML = "";
  ringBox.classList.remove("shrink", "flip-out", "flip-in");
  ringBox.style.transformOrigin = "";
  region(0, 0, SIDE, SIDE, 0);
  render();
  log("armed");
}

/** The ring appears (scale 0.9 → 1). */
function appear(): void {
  if (phase !== "armed") return;
  phase = "ring";
  ringBox.style.animation = "none";
  void ringBox.offsetWidth;
  ringBox.style.animation = "";
  render();
  requestAnimationFrame(() => requestAnimationFrame(() => log("first frame")));
}

function enter(list: string[]): void {
  if ((phase !== "armed" && phase !== "ring") || !list.length) return;
  state("entered");
  document.body.removeAttribute("data-away");
  if (list.join("|") === paths.join("|")) return;
  paths = list;
  note = "";
  const seq = armSeq;
  const asked = performance.now();
  log(`files in: ${list.length}`);
  // the empty ring only when the formats take a while
  window.clearTimeout(showTimer);
  showTimer = window.setTimeout(() => seq === armSeq && appear(), 100);
  formats(list).then(
    (res) => {
      if (seq !== armSeq) return;
      window.clearTimeout(showTimer);
      setLang(str(res.lang) || undefined);
      kinds = Array.isArray(res.files) ? res.files.filter(isObj).map((f) => str(f.kind) as KindCode) : [];
      const video = kinds.includes("video");
      const targets = Array.isArray(res.targets) ? res.targets.filter((x): x is string => typeof x === "string") : [];
      labels = {};
      if (isObj(res.labels)) for (const [k, v] of Object.entries(res.labels)) if (typeof v === "string" && v) labels[k] = v;
      // «One PDF» is an action sector: its icon above its words, always last
      const ordered = [...targets.filter((x) => x !== "merge"), ...targets.filter((x) => x === "merge")].slice(0, 8);
      front = ordered.map((x) =>
        x === "merge" ? { id: x, label: labels[x] ?? t("onePdf"), ico: "merge" } : { id: x, label: labels[x] ?? x.toUpperCase(), sub: video && AUDIO_OF_VIDEO.has(x) ? t("ringSound") : undefined },
      );
      busy = res.busy === true;
      outDir = str(res.out_dir);
      log(`formats: ${front.map((f) => f.id).join(" ") || "none"} in ${Math.round(performance.now() - asked)} ms${busy ? ", converter busy" : ""}`);
      if (phase === "armed") appear();
      else render();
    },
    (e) => {
      if (seq !== armSeq) return;
      window.clearTimeout(showTimer);
      front = [];
      note = String(e instanceof Error ? e.message : e).slice(0, 60) || t("ringSilent");
      log(`formats failed: ${note}`, "error");
      if (phase === "armed") appear();
      else render();
    },
  );
}

function over(x: number, y: number): void {
  if (phase !== "ring") return;
  const h = sectorAt(x, y, sectors().length);
  if (h !== hover) {
    hover = h;
    render();
  }
}

/** Tab, the wheel or the right button: 1 → 0 across, the other side, 0 → 1 (90 ms each). */
function flip(): void {
  if (phase !== "ring" || !front?.length) return;
  ringBox.classList.remove("flip-in");
  ringBox.classList.add("flip-out");
  window.setTimeout(() => {
    flipped = !flipped;
    hover = -1;
    ringBox.classList.remove("flip-out");
    ringBox.classList.add("flip-in");
    render();
  }, 90);
}

/** Closing is the appearance backwards (120 ms; the small circle fades in 300 ms), then the shell hides it. */
function close(): void {
  window.clearTimeout(holdTimer);
  window.clearTimeout(showTimer);
  if (phase === "idle" || phase === "armed") {
    phase = "idle";
    render();
    return state("closed");
  }
  document.body.dataset.closing = "";
  const seq = armSeq;
  window.setTimeout(
    () => {
      if (seq !== armSeq) return;
      phase = "idle";
      delete document.body.dataset.closing;
      render();
      state("closed");
    },
    phase === "small" ? 300 : 120,
  );
}

function drop(x: number, y: number, list: string[]): void {
  if (phase !== "ring" && phase !== "armed") return;
  if (list.length) paths = list;
  const n = sectors().length;
  const i = phase === "ring" ? sectorAt(x, y, n) : -1;
  const s = i >= 0 && front !== null ? sectors()[i] : undefined;
  log(`drop at (${Math.round(x)}, ${Math.round(y)}): ${s ? s.id : "nothing"}`);
  if (!s || (busy && !onBack())) return close();
  if (s.id === "open") {
    phase = "idle";
    render();
    if (isTauri()) void invoke("ring_open", { paths }).catch(() => undefined);
    return;
  }
  // the ring goes into a small circle where the files were dropped (180 ms)
  at = { x, y };
  state("work");
  ringBox.style.transformOrigin = `${x}px ${y}px`;
  ringBox.classList.add("shrink");
  total = paths.length;
  percents.clear();
  job = "";
  to = s.id;
  slow = officeOf(kinds, s.id) !== "";
  started = Date.now();
  window.clearInterval(secsTimer);
  secsTimer = window.setInterval(() => {
    if (phase !== "small" || smallState !== "work") return window.clearInterval(secsTimer);
    const e = small.querySelector(".rg-p-secs");
    if (e) e.textContent = String(Math.floor((Date.now() - started) / 1000));
  }, 1000);
  result = { ok: [], bad: [], error: "", pages: 0 };
  const seq = armSeq;
  window.setTimeout(() => {
    if (seq !== armSeq) return;
    phase = "small";
    render();
    showSmall("work");
    run(paths, s.id).then(
      (res) => {
        job = str(res.job);
        if (typeof res.files === "number" && res.files > 0) total = res.files;
        log(`convert ${s.id}: job ${job}, ${total} files`);
      },
      (e) => {
        result.error = String(e instanceof Error ? e.message : e);
        log(`convert failed: ${result.error}`, "error");
        showSmall("error");
      },
    );
  }, 180);
}

// ---------------------------------------------------------------- the small circle and its plaque

function showSmall(s: Small): void {
  if (s === "work" && smallState !== "work") xReady = false;
  if (s !== "work") log(`result: ${s}${result.error ? `, ${result.error}` : ""}`);
  smallState = s;
  window.clearTimeout(holdTimer);
  if (s !== "work") state("done");
  paintSmall();
  if (s !== "work") hold();
}

function hold(): void {
  window.clearTimeout(holdTimer);
  if (inside) return;
  holdTimer = window.setTimeout(close, HOLD_MS[smallState]);
}

function paintSmall(): void {
  const s = smallState;
  const n = Math.max(1, total);
  let sum = 0;
  let finished = 0;
  for (const v of percents.values()) {
    sum += v;
    if (v >= 100) finished += 1;
  }
  const pct = Math.min(99, Math.round(sum / n));
  const r = 17;
  const len = 2 * Math.PI * r;
  const exts = new Set(paths.map(extOf));
  const from = exts.size === 1 ? [...exts][0] : "";
  let circle = "";
  let plaque = "";
  if (s === "work") {
    const bar = slow
      ? `<circle class="rg-c-bar rg-c-spin" cx="22" cy="22" r="${r}" stroke-dasharray="${(len * 0.25).toFixed(2)} ${len.toFixed(2)}"/>`
      : `<circle class="rg-c-bar" cx="22" cy="22" r="${r}" stroke-dasharray="${len.toFixed(2)}" stroke-dashoffset="${(len * (1 - pct / 100)).toFixed(2)}"/><text class="rg-c-pct" x="22" y="26">${pct}</text>`;
    circle = `<circle class="rg-c-track" cx="22" cy="22" r="${r}"/>${bar}<path class="rg-c-x" d="M17.5 17.5l9 9M26.5 17.5l-9 9"/>`;
    const toLabel = labels[to] ?? to.toUpperCase();
    const toHtml = words(toLabel) ? `<i>${esc(toLabel)}</i>` : esc(toLabel);
    const via = officeOf(kinds, to);
    const secsHtml = `<span class="rg-p-secs">${Math.max(0, Math.floor((Date.now() - started) / 1000))}</span>${secs(0).replace(/^0/, "")}`;
    const sub = !slow || n > 1 ? t("ringOf", Math.min(n, finished + 1), n) : via ? `${t("via", via)}, ${secsHtml}` : secsHtml;
    plaque = `<b class="rg-p-fmt">${esc(from)}${from ? " <i>→</i> " : ""}${toHtml}</b><span class="rg-p-sub">${sub}</span>`;
  } else if (s === "error") {
    circle = `<text class="rg-c-bang" x="22" y="27">!</text>`;
    plaque = `<span class="rg-p-col"><b class="rg-p-err">${esc(t("ringFailed"))}</b><span class="rg-p-why">${esc(result.error || t("error"))}</span></span>`;
  } else {
    circle = `<path class="rg-c-tick" d="M14.5 22.5l5 5 10-11"/>`;
    if (s === "part") {
      plaque = `<span class="rg-p-col"><span class="rg-p-text">${esc(t("summary", result.ok.length, result.ok.length + result.bad.length))}</span><span class="rg-p-why"><i class="rg-p-dot"></i>${esc(t("ringPartly", result.bad.length, result.bad[0] || t("error")))}</span></span>`;
    } else {
      // PDF → pictures: the result is the first page, the rest beside it in «name (PNG)»
      const more = result.ok.length - 1;
      const folder = more === 0 && result.pages > 1 && /\.(png|jpe?g)$/i.test(result.ok[0] ?? "");
      const pageLine = result.pages > 1 ? (folder ? t("pagesIn", pages(result.pages)) : pages(result.pages)) : "";
      const sub = more > 0 ? t("ringAndMore", more) : pageLine;
      const name = folder ? baseName(dirName(result.ok[0] ?? "")) : baseName(result.ok[0] ?? "");
      plaque = `<span class="rg-p-name">${esc(midEllipsis(name, 26))}</span>${sub ? `<span class="rg-p-sub">${esc(sub)}</span>` : ""}`;
    }
  }
  small.dataset.state = s;
  small.toggleAttribute("data-xready", xReady);
  Object.assign(small.style, { width: "", height: "" });
  small.innerHTML = `<button class="rg-circle" type="button"><svg width="${CIRCLE}" height="${CIRCLE}" viewBox="0 0 ${CIRCLE} ${CIRCLE}" aria-hidden="true"><circle class="rg-c-plate" cx="22" cy="22" r="21.25"/>${circle}</svg></button><button class="rg-plaque" type="button">${plaque}</button>`;
  const plq = small.querySelector<HTMLElement>(".rg-plaque")!;
  const box = placeSmall(at, plq.offsetWidth, plq.offsetHeight, CIRCLE);
  small.toggleAttribute("data-left", box.left);
  Object.assign(small.style, { left: `${box.x}px`, top: `${box.y}px`, width: `${box.w}px`, height: `${box.h}px` });
  region(box.x, box.y, box.w, box.h, 14);
  const act = (): void => {
    if (s === "work") {
      // right after the drop the cursor is on the circle: no cancel until it has left once
      if (job && xReady) {
        log(`cancel ${job}`);
        void cancel(job);
      }
      return;
    }
    if ((s === "done" || s === "part") && result.ok[0] && isTauri()) void invoke("reveal_path", { path: result.ok[0] }).catch(() => undefined);
    // an error: the window with these files, to try again
    if (s === "error" && isTauri()) void invoke("ring_open", { paths }).catch(() => undefined);
    close();
  };
  small.querySelector(".rg-circle")!.addEventListener("click", act);
  plq.addEventListener("click", () => s !== "work" && act());
}

small.addEventListener("mouseenter", () => {
  inside = true;
  window.clearTimeout(holdTimer);
});
small.addEventListener("mouseout", (e) => {
  const fromEl = (e.target as Element | null)?.closest?.(".rg-circle");
  const toEl = (e.relatedTarget as Element | null)?.closest?.(".rg-circle");
  if (fromEl && fromEl !== toEl && !xReady) {
    xReady = true;
    small.toggleAttribute("data-xready", true);
  }
});
small.addEventListener("mouseleave", () => {
  inside = false;
  if (phase === "small" && smallState !== "work") hold();
});

function onConvert(msg: Json): void {
  if (phase !== "small" || smallState !== "work") return;
  if (!job || str(msg.job) !== job) return;
  if (msg.type === "convert.progress") {
    percents.set(str(msg.file), typeof msg.percent === "number" ? msg.percent : 0);
    paintSmall();
    return;
  }
  if (msg.type === "convert.done") {
    const results = Array.isArray(msg.results) ? msg.results.filter(isObj) : [];
    const ok = results.filter((r) => r.ok === true && str(r.dst)).map((r) => str(r.dst));
    const bad = results.filter((r) => r.ok !== true).map((r) => str(r.error));
    const first = results.find((r) => r.ok === true);
    result = { ok, bad, error: bad[0] || "", pages: typeof first?.pages === "number" ? first.pages : 0 };
    showSmall(!ok.length ? "error" : bad.length ? "part" : "done");
  }
}

// ---------------------------------------------------------------- the shell, or the browser's stand-in

function formats(list: string[]): Promise<Json> {
  return isTauri() ? invoke<Json>("convert_formats", { paths: list }) : Promise.resolve(demoFormats(list));
}

function run(list: string[], target: string): Promise<Json> {
  return isTauri() ? invoke<Json>("convert_run", { paths: list, to: target }) : Promise.resolve(demoRun(list, target));
}

function cancel(id: string): Promise<unknown> {
  return isTauri() ? invoke("convert_cancel", { job: id }).catch(() => undefined) : Promise.resolve();
}

if (isTauri()) {
  const win = getCurrentWebviewWindow();
  const list = (p: unknown): string[] => (isObj(p) && Array.isArray(p.paths) ? p.paths.filter((x): x is string => typeof x === "string") : []);
  // the shell's own drop target on this window (src-tauri/src/ring.rs `catcher`): x, y in CSS px
  void win.listen<unknown>("luxmorph://ring-drag", (e) => {
    const p = isObj(e.payload) ? e.payload : {};
    const x = typeof p.x === "number" ? p.x : 0;
    const y = typeof p.y === "number" ? p.y : 0;
    if (p.phase === "enter") {
      enter(list(p));
      over(x, y);
    } else if (p.phase === "over") over(x, y);
    else if (p.phase === "drop") drop(x, y, list(p));
    else if (p.phase === "leave" && phase === "ring") {
      hover = -1;
      document.body.toggleAttribute("data-away", true);
      render();
    }
  });
  void win.listen<{ phase?: string }>("luxmorph://ring", (e) => {
    const ph = e.payload?.phase;
    if (ph === "arm") arm();
    else if (ph === "flip") flip();
    else if (ph === "esc" && phase === "ring") close();
  });
  void win.listen<Json>("luxmorph://convert", (e) => isObj(e.payload) && onConvert(e.payload));
} else {
  // the browser: «?files=3&kind=image|video|audio|doc|mixed&busy=1&fail=one|all&hover=N&fonts=open»; the mouse
  // stands in for the drag
  const q = new URLSearchParams(location.search);
  if (q.get("fonts") === "open") document.documentElement.dataset.fonts = "open";
  if (q.get("still") === "1") document.documentElement.dataset.still = "";
  const n = Number(q.get("files") ?? "3");
  const kind = q.get("kind") ?? "image";
  document.body.style.background = "#5a5f66";
  arm();
  const ext = kind === "video" ? "mkv" : kind === "audio" ? "flac" : kind === "doc" ? "xlsx" : "heic";
  if (q.get("empty") !== "1") window.setTimeout(() => enter(Array.from({ length: n }, (_, i) => `C:\\Users\\you\\Pictures\\file-${i + 1}.${kind === "mixed" && i ? "mp3" : ext}`)), 300);
  // «?hover=N»: the cursor over sector N (the README's picture)
  const hoverAt = q.get("hover");
  if (hoverAt !== null) {
    window.setTimeout(() => {
      const a = (Number(hoverAt) * 2 * Math.PI) / Math.max(1, sectors().length);
      over(SIDE / 2 + 97 * Math.sin(a), SIDE / 2 - 97 * Math.cos(a));
    }, 700);
  }
  window.addEventListener("mousemove", (e) => over(e.clientX, e.clientY));
  window.addEventListener("click", (e) => phase === "ring" && drop(e.clientX, e.clientY, []));
  window.addEventListener("keydown", (e) => {
    if (e.key === "Tab") {
      e.preventDefault();
      flip();
    }
  });
}

function demoFormats(list: string[]): Json {
  const q = new URLSearchParams(location.search);
  const kind = q.get("kind") ?? "image";
  const all: Record<string, string[]> = {
    image: ["png", "jpg", "webp", "avif", "ico", "bmp", "pdf", "merge"],
    doc: ["pdf"],
    video: ["mp4", "webm", "gif", "mov", "mp3", "wav", "m4a"],
    audio: ["mp3", "wav", "ogg", "flac", "m4a", "opus"],
  };
  return {
    targets: all[kind] ?? [],
    labels: { merge: t("onePdf") },
    files: list.map((_, i) => ({ kind: kind === "mixed" ? (i ? "audio" : "image") : kind === "doc" ? "sheet" : kind })),
    busy: q.get("busy") === "1",
    out_dir: kind === "audio" ? "C:\\Users\\you\\Music\\Converted" : "",
    lang: navigator.language.toLowerCase().startsWith("ru") ? "ru" : "en",
  };
}

function demoRun(list: string[], target: string): Json {
  const q = new URLSearchParams(location.search);
  let p = 0;
  const fail = q.get("fail");
  const timer = window.setInterval(() => {
    p += 10;
    onConvert({ type: "convert.progress", job: "demo", file: list[0], percent: Math.min(100, p) });
    if (p >= 100) {
      window.clearInterval(timer);
      const results =
        fail === "all"
          ? [{ ok: false, error: "FFmpeg could not convert this file" }]
          : fail === "one"
            ? [{ ok: true, dst: "C:\\a\\file-1.jpg" }, { ok: false, error: "the file is busy" }]
            : [{ ok: true, dst: `C:\\Users\\you\\Pictures\\IMG_20261128_143255_long_name.${target}` }, { ok: true, dst: "b" }, { ok: true, dst: "c" }];
      onConvert({ type: "convert.done", job: "demo", results });
    }
  }, 250);
  job = "demo";
  return { job: "demo", files: list.length, to: target };
}
