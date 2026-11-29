/**
 * The converter window's logic without the DOM, so it can be tested: the files grouped by kind, the
 * format each group goes into, the rows' states after progress and results, the order of the list.
 */
import { KINDS, type KindCode } from "../common/i18n.ts";
import type { Info, Outcome } from "./api.ts";

export type Status = "wait" | "work" | "done" | "error";

export interface Row {
  path: string;
  kind: KindCode | null;
  info?: Info;
  status: Status;
  percent: number;
  dst?: string;
  error?: string;
  pages?: number;
  /** The result's size once it is done. */
  dstSize?: number;
  /** When its work began (Office's jobs show seconds, not a percent). */
  started?: number;
}

export function newRow(path: string, kind: KindCode | null): Row {
  return { path, kind, status: "wait", percent: 0 };
}

/** Adds paths not in the list yet (case-insensitive, as Windows' paths); returns the list and what was skipped. */
export function addPaths(rows: Row[], paths: string[], kindOf: (p: string) => KindCode | null): { rows: Row[]; skipped: string[] } {
  const have = new Set(rows.map((r) => r.path.toLowerCase()));
  const skipped: string[] = [];
  const next = [...rows];
  for (const p of paths) {
    const kind = kindOf(p);
    if (!kind) {
      skipped.push(p);
      continue;
    }
    if (have.has(p.toLowerCase())) continue;
    have.add(p.toLowerCase());
    next.push(newRow(p, kind));
  }
  return { rows: next.slice(0, 100), skipped };
}

export interface Group {
  kind: KindCode;
  paths: string[];
}

/** The files by kind, in the panel's order (pictures, GIF, video, audio, PDF, documents…). */
export function groups(rows: Row[]): Group[] {
  return KINDS.map((kind) => ({ kind, paths: rows.filter((r) => r.kind === kind).map((r) => r.path) })).filter((g) => g.paths.length > 0);
}

/** The format a group goes into: the remembered one when it is offered, else the first offered. */
export function chosen(remembered: string | undefined, offered: string[]): string | null {
  const own = offered.filter((t) => t !== "merge");
  if (remembered && own.includes(remembered)) return remembered;
  return own[0] ?? null;
}

/** Office does it (Word, Excel, PowerPoint): no percent, only «working». */
export function officeOf(kind: KindCode | null, to: string): string {
  if (to === "docx") return "Word";
  if (to !== "pdf") return "";
  if (kind === "doc") return "Word";
  if (kind === "sheet") return "Excel";
  if (kind === "slides") return "PowerPoint";
  return "";
}

/** A target whose quality slider means nothing. */
export const lossless = (to: string): boolean => ["png", "ico", "bmp", "wav", "flac", "docx", "merge", "pdf"].includes(to);

/** The rows of a job start working. */
export function startRows(rows: Row[], paths: string[], now: number): Row[] {
  const set = new Set(paths);
  return rows.map((r) => (set.has(r.path) ? { ...r, status: "work", percent: 0, dst: undefined, dstSize: undefined, error: undefined, pages: undefined, started: now } : r));
}

/** `convert.progress` for one file. */
export function progress(rows: Row[], file: string, percent: number): Row[] {
  return rows.map((r) => (r.path === file && r.status === "work" ? { ...r, percent: Math.max(r.percent, Math.min(99, percent)) } : r));
}

/** `convert.done`: each result to its row; «One PDF» (one result for every file) to all the job's rows. */
export function finish(rows: Row[], jobPaths: string[], results: Outcome[], merge: boolean): Row[] {
  const set = new Set(jobPaths);
  if (merge) {
    const r = results[0];
    return rows.map((row) =>
      set.has(row.path) ? { ...row, status: r?.ok ? "done" : "error", percent: 100, dst: r?.dst ?? undefined, error: r?.ok ? undefined : (r?.error ?? undefined), pages: r?.pages } : row,
    );
  }
  const by = new Map(results.filter((r) => r.src).map((r) => [r.src as string, r]));
  // a result without a source: the job was stopped before its file
  const stopped = results.find((r) => !r.src && !r.ok);
  return rows.map((row) => {
    if (!set.has(row.path)) return row;
    const r = by.get(row.path);
    if (!r) return row.status === "work" ? { ...row, status: "error", error: stopped?.error ?? undefined } : row;
    return { ...row, status: r.ok ? "done" : "error", percent: 100, dst: r.dst ?? undefined, error: r.ok ? undefined : (r.error ?? undefined), pages: r.pages };
  });
}

export interface Summary {
  total: number;
  done: number;
  errors: number;
  working: number;
}

export function summary(rows: Row[]): Summary {
  return {
    total: rows.length,
    done: rows.filter((r) => r.status === "done").length,
    errors: rows.filter((r) => r.status === "error").length,
    working: rows.filter((r) => r.status === "work").length,
  };
}

/** Moves the row at `from` to `to` (the merge order). */
export function move<T>(list: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || from >= list.length) return list;
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(Math.max(0, Math.min(next.length, to)), 0, item);
  return next;
}

/** The rows a «Convert» runs: everything not done (waiting, failed). */
export function toRun(rows: Row[]): Row[] {
  return rows.filter((r) => r.status === "wait" || r.status === "error");
}

/** After a format or «One PDF» changes, finished rows of those kinds wait again. */
export function reopen(rows: Row[], kinds: Array<KindCode | null> | "all"): Row[] {
  return rows.map((r) => ((kinds === "all" || kinds.includes(r.kind)) && r.status !== "work" ? { ...r, status: "wait", percent: 0, dst: undefined, dstSize: undefined, error: undefined, pages: undefined } : r));
}

/** The window's tabs, in the header's order. */
export type Tab = "convert" | "settings";
export const TABS: Tab[] = ["convert", "settings"];

/**
 * Q and E as in the hub: the tab before and after, by the key's place (`code`, so Й and У on a Russian
 * layout too). None with a modifier, a held key, or in a field (`inField`: an input, the key recorder).
 */
export function tabKey(e: { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; repeat: boolean }, inField: boolean): Tab | null {
  if (inField || e.repeat || e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return null;
  if (e.code === "KeyQ") return TABS[0];
  if (e.code === "KeyE") return TABS[TABS.length - 1];
  return null;
}

/** The ring's keys, in the settings' order. */
export const RING_KEYS = ["ctrl", "alt", "shift"] as const;
export type RingKey = (typeof RING_KEYS)[number];

/** «ctrl+shift» → ["ctrl", "shift"] (unknown words left out). */
export function ringKeys(value: string): RingKey[] {
  const words = value.split("+").map((w) => w.trim().toLowerCase());
  return RING_KEYS.filter((k) => words.includes(k));
}

/** A key's chip pressed: in or out of the combination; the last one stays (the ring needs a key). */
export function toggleRingKey(value: string, key: RingKey): string {
  const now = ringKeys(value);
  const next = now.includes(key) ? now.filter((k) => k !== key) : RING_KEYS.filter((k) => k === key || now.includes(k));
  return (next.length ? next : now).join("+") || key;
}
