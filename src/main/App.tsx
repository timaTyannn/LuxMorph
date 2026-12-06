/**
 * The converter window (React + Tailwind), after the hub's «Инструменты → Конвертер» (DesignHub
 * tools-spec §2, §8.5): «Recent» on the left, the files in the middle (a drop zone, then the list), the
 * format per kind, the quality, where to and the main button on the right. The settings are a tab of
 * their own. Square corners, ink and paper, LUX/Button keys, the light from above.
 */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { baseName, duration, extOf, files, kindCount, kindTitle, midEllipsis, pages, secs, setLang, size, t, when, type KindCode } from "../common/i18n.ts";
import { mountGlow } from "../common/glow.ts";
import { Icon, Kc, KeyButton, Logo } from "../common/ui.tsx";
import { call, demoListeners, kindOf, tauri, thumbUrl, type ConvertEvent, type Formats, type Info, type Recent, type View } from "./api.ts";
import { addPaths, chosen, finish, groups, lossless, move, officeOf, progress, reopen, startRows, summary, tabKey, TABS, toRun, type Group, type Row, type Tab } from "./model.ts";
import { Check, Label, LinkButton, Section } from "./parts.tsx";
import { SettingsTab } from "./Settings.tsx";
interface JobInfo {
  paths: string[];
  merge: boolean;
}

export function App() {
  const [view, setView] = useState<View | null>(null);
  // `?tab=settings`: after an update (the new version shows there), and in the browser stand-in
  const [tab, setTab] = useState<Tab>(() => (typeof location !== "undefined" && new URLSearchParams(location.search).get("tab") === "settings" ? "settings" : "convert"));
  const [rows, setRows] = useState<Row[]>([]);
  const [selected, setSelected] = useState(-1);
  const [offered, setOffered] = useState<Record<string, string[]>>({});
  const [mergeOk, setMergeOk] = useState(false);
  const [merge, setMerge] = useState(false);
  const [recent, setRecent] = useState<Recent[]>([]);
  const [dragging, setDragging] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [now, setNow] = useState(Date.now());
  const jobs = useRef(new Map<string, JobInfo>());
  const live = useRef({ rows, selected, merge, tab, view });
  live.current = { rows, selected, merge, tab, view };

  const show = useCallback((v: View | null) => {
    if (!v) return;
    setLang(v.lang);
    setView(v);
  }, []);

  const change = useCallback(
    async (patch: Record<string, unknown>) => {
      try {
        show(await call<View>("settings_set", { patch }));
        setError("");
      } catch (e) {
        setError(String(e instanceof Error ? e.message : e));
      }
    },
    [show],
  );

  // ------------------------------------------------------------ files in

  const add = useCallback((paths: string[]) => {
    if (!paths.length) return;
    setRows((rs) => {
      const { rows: next, skipped } = addPaths(rs, paths, kindOf);
      setNote(skipped.length ? t("dropSkipped", skipped.map(baseName).slice(0, 3).join(", ")) : "");
      return next;
    });
    setTab("convert");
  }, []);

  const pick = useCallback(async () => {
    try {
      add(await call<string[]>("files_pick"));
    } catch (e) {
      setError(String(e));
    }
  }, [add]);

  const takePending = useCallback(() => void call<string[]>("files_take").then(add, () => undefined), [add]);
  const demoRan = useRef(false);

  // first load: the settings, «Recent», files waiting; then the window may show itself
  useEffect(() => {
    void call<View>("app_view").then((v) => {
      show(v);
      if (tauri) {
        void getCurrentWindow().show();
        void getCurrentWindow().setFocus();
      }
    });
    void call<Recent[]>("recent_list").then(setRecent, () => undefined);
    takePending();
    const onConvert = (e: ConvertEvent): void => {
      const job = jobs.current.get(e.job);
      if (!job) return;
      if (e.type === "convert.progress") setRows((rs) => progress(rs, e.file, e.percent));
      else {
        setRows((rs) => finish(rs, job.paths, e.results, job.merge));
        jobs.current.delete(e.job);
        void call<View>("app_view").then(show);
      }
    };
    if (!tauri) {
      demoListeners.push(onConvert);
      return;
    }
    const offs = [
      listen<ConvertEvent>("luxmorph://convert", (e) => onConvert(e.payload)),
      listen<{ items: Recent[] }>("luxmorph://recent", (e) => setRecent(e.payload.items ?? [])),
      listen("luxmorph://settings", () => void call<View>("app_view").then(show)),
      listen("luxmorph://files", takePending),
      listen("luxmorph://show-settings", () => setTab("settings")),
      getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter") setDragging(p.paths.filter((x) => kindOf(x)).length);
        else if (p.type === "leave") setDragging(null);
        else if (p.type === "drop") {
          setDragging(null);
          add(p.paths);
        }
      }),
    ];
    return () => offs.forEach((o) => void o.then((f) => f()));
  }, [show, takePending, add]);

  useEffect(() => mountGlow(document.body), []);

  // the seconds of Office's jobs
  const working = rows.some((r) => r.status === "work");
  useEffect(() => {
    if (!working) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [working]);

  // what each kind (and the whole list) can become
  const grouped = useMemo(() => groups(rows), [rows]);
  const groupKey = grouped.map((g) => `${g.kind}:${g.paths.join("|")}`).join(";");
  useEffect(() => {
    let gone = false;
    const gs = grouped;
    void Promise.all(gs.map((g) => call<Formats>("convert_formats", { paths: g.paths }).then((f) => [g.kind, f.targets] as const, () => [g.kind, [] as string[]] as const))).then((pairs) => {
      if (!gone) setOffered(Object.fromEntries(pairs));
    });
    const all = rows.map((r) => r.path);
    if (all.length >= 2)
      void call<Formats>("convert_formats", { paths: all }).then(
        (f) => !gone && setMergeOk(f.targets.includes("merge")),
        () => !gone && setMergeOk(false),
      );
    else setMergeOk(false);
    return () => {
      gone = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [groupKey]);
  useEffect(() => {
    if (!mergeOk && merge) setMerge(false);
  }, [mergeOk, merge]);

  // the list's details (size, picture size, length, pages), once per file
  useEffect(() => {
    const missing = rows.filter((r) => !r.info).map((r) => r.path);
    if (!missing.length) return;
    void call<Info[]>("file_info", { paths: missing }).then((infos) => {
      const by = new Map(infos.map((i) => [i.path, i]));
      setRows((rs) => rs.map((r) => (by.has(r.path) ? { ...r, info: by.get(r.path) } : r)));
    });
  }, [rows]);

  // the results' sizes, for «HEIC 1,1 МБ → JPG 0,4 МБ»
  useEffect(() => {
    const dsts = rows.filter((r) => r.status === "done" && r.dst && r.dstSize === undefined && !(r.pages && r.pages > 1)).map((r) => r.dst as string);
    if (!dsts.length) return;
    void call<Info[]>("file_info", { paths: [...new Set(dsts)] }).then((infos) => {
      const by = new Map(infos.map((i) => [i.path, i.size]));
      setRows((rs) => rs.map((r) => (r.dst && by.has(r.dst) && r.dstSize === undefined ? { ...r, dstSize: by.get(r.dst) } : r)));
    });
  }, [rows]);

  // ------------------------------------------------------------ running

  const targetOf = useCallback((g: Group): string | null => chosen(view?.settings.to[g.kind], offered[g.kind] ?? []), [view, offered]);

  const run = useCallback(
    async (only?: Row[]) => {
      const v = live.current.view;
      if (!v) return;
      const list = only ?? toRun(live.current.rows);
      if (!list.length) return;
      setError("");
      const started = Date.now();
      const quality = v.settings.quality;
      const out_dir = v.settings.out === "folder" ? v.settings.out_dir : "";
      const batches: Array<{ paths: string[]; to: string; merge: boolean }> = [];
      if (live.current.merge && !only) {
        batches.push({ paths: live.current.rows.map((r) => r.path), to: "merge", merge: true });
      } else {
        for (const g of groups(list)) {
          const to = targetOf(g);
          if (to) batches.push({ paths: g.paths, to, merge: false });
        }
      }
      for (const b of batches) {
        try {
          const res = await call<{ job: string }>("convert_run", { paths: b.paths, to: b.to, quality, outDir: out_dir });
          jobs.current.set(res.job, { paths: b.paths, merge: b.merge });
          setRows((rs) => startRows(rs, b.paths, started));
        } catch (e) {
          setError(String(e instanceof Error ? e.message : e));
        }
      }
    },
    [targetOf],
  );

  const cancel = useCallback(() => {
    for (const job of jobs.current.keys()) void call("convert_cancel", { job });
  }, []);

  const removeAt = useCallback((i: number) => {
    setRows((rs) => (rs[i]?.status === "work" ? rs : rs.filter((_, k) => k !== i)));
    setSelected((s) => Math.max(-1, Math.min(s, live.current.rows.length - 2)));
  }, []);

  const pickFolder = useCallback(async () => {
    try {
      const v = await call<View | null>("settings_pick_folder");
      if (v) show(v);
    } catch (e) {
      setError(String(e));
    }
  }, [show]);

  // the browser stand-in: «?run=1» starts the batch «?files=1» brought (the README's pictures); the formats
  // come a moment after the files, so the latest `run` is called then
  const runNow = useRef(run);
  runNow.current = run;
  useEffect(() => {
    if (tauri || demoRan.current || !rows.length || new URLSearchParams(location.search).get("run") !== "1") return;
    demoRan.current = true;
    window.setTimeout(() => void runNow.current(), 600);
  }, [rows]);

  // ------------------------------------------------------------ the keyboard

  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      const { rows: rs, selected: sel, tab: tb } = live.current;
      // Q and E step through the tabs, as in the hub (by the key's place, so Й and У too)
      const next = tabKey(e, !!(e.target as HTMLElement)?.closest("input, select, textarea, [data-listening]"));
      if (next) {
        e.preventDefault();
        setTab(next);
        return;
      }
      if (tb !== "convert") {
        if (e.key === "Escape" && !(e.target as HTMLElement)?.closest("[data-listening]")) {
          e.preventDefault();
          setTab("convert");
        }
        return;
      }
      if ((e.target as HTMLElement)?.closest("input, select")) return;
      if (e.key === "o" && e.ctrlKey) {
        e.preventDefault();
        void pick();
      } else if (e.key === "Enter" && !(e.target as HTMLElement)?.closest("button")) {
        e.preventDefault();
        if (rs.some((r) => r.status === "work")) return;
        void run();
      } else if (e.key === "Delete" && sel >= 0) {
        e.preventDefault();
        removeAt(sel);
      } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && rs.length) {
        e.preventDefault();
        const d = e.key === "ArrowDown" ? 1 : -1;
        if (e.altKey && sel >= 0) {
          const to = Math.max(0, Math.min(rs.length - 1, sel + d));
          setRows(move(rs, sel, to));
          setSelected(to);
        } else setSelected(Math.max(0, Math.min(rs.length - 1, sel + d)));
      } else if (e.key === "Escape" && tauri) {
        e.preventDefault();
        void getCurrentWindow().close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pick, run, removeAt]);

  if (!view) return null;
  const s = view.settings;
  const sum = summary(rows);
  const pending = toRun(rows).length;
  const retrying = pending > 0 && !merge && toRun(rows).every((r) => r.status === "error");
  const lossy = merge ? false : grouped.some((g) => {
    const to = targetOf(g);
    return to !== null && !lossless(to);
  });
  const needsFfmpeg = !view.engine.ffmpeg && rows.some((r) => r.kind === "image" || r.kind === "gif" || r.kind === "video" || r.kind === "audio");
  const ringKey = s.ring_key.toUpperCase();

  let mainLabel: string;
  let mainAction: () => void;
  if (sum.working) {
    mainLabel = t("cancel");
    mainAction = cancel;
  } else if (rows.length && !pending) {
    mainLabel = t("openFolder");
    mainAction = () => {
      const first = rows.find((r) => r.dst)?.dst;
      if (first) void call("reveal_path", { path: first }).catch((e) => setError(String(e)));
    };
  } else if (retrying) {
    mainLabel = t("retryN", files(pending));
    mainAction = () => void run();
  } else {
    mainLabel = merge ? t("joinN") : rows.length ? t("convertN", files(pending || rows.length)) : t("convertN", "").trim();
    mainAction = () => void run();
  }

  return (
    <div className="relative z-[2] flex h-full flex-col border border-l1">
      <header data-tauri-drag-region className="flex h-12 flex-none items-center justify-between border-b border-l1 pr-1 pl-5">
        <div data-tauri-drag-region className="flex items-center gap-3 text-[16px] font-semibold tracking-[0.14em]">
          <Logo />
          <span data-tauri-drag-region>LUXMORPH</span>
        </div>
        <Tabs tab={tab} setTab={setTab} lang={view.lang} />
        <div className="flex">
          <WinButton title={t("minimize")} icon="minus" onClick={() => tauri && void getCurrentWindow().minimize()} />
          <WinButton title={t("hideToTray")} icon="close" onClick={() => tauri && void getCurrentWindow().close()} />
        </div>
      </header>

      {tab === "settings" ? (
        <SettingsTab view={view} show={show} change={change} setError={setError} error={error} />
      ) : (
        <main className="flex min-h-0 flex-1">
          <RecentColumn items={recent} setRecent={setRecent} setError={setError} />

          <section className="flex min-w-0 flex-1 flex-col pt-6 pr-6 pb-4 pl-7">
            <h1 className="m-0 text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
              LuxMorph <span className="font-normal text-ash">{t("subtitle")}</span>
            </h1>
            <p className="mt-1.5 mb-4 text-[13px] leading-[19px] text-ash [text-wrap:balance]">{t("lead")}</p>
            <DropZone big={!rows.length} dragging={dragging} ringKey={s.ring ? ringKey : ""} onPick={() => void pick()} />
            {note ? <p className="mt-2 mb-0 truncate text-[12px] text-ash">{note}</p> : null}
            {rows.length ? (
              <>
                <div className="mt-4 flex h-8 flex-none items-center justify-between border-b border-l1">
                  <span className="text-[12px] text-paper">{files(rows.length)}</span>
                  <LinkButton
                    onClick={() => {
                      if (sum.working) return;
                      setRows([]);
                      setSelected(-1);
                    }}
                  >
                    {t("clear")}
                  </LinkButton>
                </div>
                <FileList rows={rows} setRows={setRows} selected={selected} setSelected={setSelected} merge={merge} now={now} targetOf={(r) => (merge ? "pdf" : r.kind ? targetOf({ kind: r.kind, paths: [] }) : null)} onRemove={removeAt} onRetry={(r) => void run([r])} setError={setError} />
              </>
            ) : null}
          </section>

          <aside className="flex w-[340px] flex-none flex-col border-l border-l1 bg-ink0/85">
            <div className="relative min-h-0 flex-1">
            <div className="h-full overflow-y-auto pt-5 pr-3 pb-6 pl-[22px] [scrollbar-gutter:stable]">
              <Label>{t("format")}</Label>
              {!rows.length ? <p className="mt-0 text-[12px] text-ash">{t("noFormatsYet")}</p> : null}
              {mergeOk ? (
                <div className="mb-3 border-b border-l1 pb-3">
                  <div className="mb-1.5 text-[10px] font-medium tracking-[0.14em] text-ash">{t("allFiles")}</div>
                  <button
                    type="button"
                    onClick={() => {
                      setMerge((m) => !m);
                      setRows((rs) => reopen(rs, "all"));
                    }}
                    className={`flex h-8 items-center gap-2 border px-3 text-[12px] transition-colors ${merge ? "border-paper bg-paper text-ink0" : "border-l2 text-ash hover:border-ash hover:text-paper"}`}
                  >
                    <Icon name="merge" />
                    {t("onePdf")}
                  </button>
                  {merge ? <p className="mt-1.5 mb-0 text-[11px] text-ash">{t("onePdfLine")}</p> : null}
                </div>
              ) : null}
              <div className={merge ? "pointer-events-none opacity-40" : ""}>
                {grouped.map((g) => (
                  <KindRow
                    key={g.kind}
                    kind={g.kind}
                    count={g.paths.length}
                    targets={(offered[g.kind] ?? []).filter((x) => x !== "merge")}
                    value={targetOf(g)}
                    onPick={(to) => {
                      void change({ to: { [g.kind]: to } });
                      setRows((rs) => reopen(rs, [g.kind]));
                    }}
                  />
                ))}
              </div>
              {needsFfmpeg ? (
                <p className="mt-1 mb-3 text-[12px] text-signal">
                  {t("needFfmpeg")}{" "}
                  <button type="button" className="p-0 text-paper underline underline-offset-2" onClick={() => setTab("settings")}>
                    {t("setUpFfmpeg")}
                  </button>
                </p>
              ) : null}

              {lossy && rows.length ? (
                <Section>
                  <Label>{t("quality")}</Label>
                  <Quality value={s.quality} onCommit={(q) => void change({ quality: q })} />
                  <div className="mt-1.5 text-[12px] text-ash">{t("qualityLine")}</div>
                </Section>
              ) : null}

              <Section>
                <Label>{t("where")}</Label>
                <Check round checked={s.out === "near"} label={t("near")} onChange={() => void change({ out: "near" })} />
                <div className="flex items-center justify-between gap-3">
                  <Check round checked={s.out === "folder"} label={t("toFolder")} onChange={() => (s.out_dir ? void change({ out: "folder" }) : void pickFolder())} />
                </div>
                <div className="flex min-h-[26px] items-center justify-between gap-3 pl-6">
                  <span className="flex min-w-0 items-center gap-2 text-[12px] text-ash" title={view.out_path}>
                    <Icon name="folder" />
                    <span className="truncate">{view.out_label || t("noFolder")}</span>
                  </span>
                  <LinkButton onClick={() => void pickFolder()}>{s.out_dir ? t("change") : t("choose")}</LinkButton>
                </div>
              </Section>
            </div>
            {/* what is cut at the bottom reads as more to scroll, not as a broken layout */}
            <span className="pointer-events-none absolute inset-x-0 bottom-0 h-6 bg-gradient-to-t from-ink0 to-transparent" />
            </div>

            <div className="flex-none border-t border-l1 px-[22px] pt-3.5 pb-4">
            <button
              type="button"
              disabled={!rows.length}
              onClick={mainAction}
              className={`flex h-12 w-full flex-none items-center justify-center gap-3 text-[15px] font-medium transition-[background,transform] duration-150 active:scale-[0.99] disabled:cursor-default disabled:opacity-40 ${sum.working ? "border border-l2 text-ash hover:text-paper" : "bg-paper text-ink0 hover:bg-[#f6f2ec]"}`}
            >
              {sum.working ? <Kc label="ESC" variant="ghost" /> : <Kc label="ENTER" variant="ink" />}
              <span>{mainLabel}</span>
            </button>
            <p className={`mt-2.5 mb-0 min-h-[18px] text-[12px] ${error ? "text-signal" : "text-ash"}`}>
              {error || (sum.working ? t("working", Math.min(sum.total, sum.done + sum.errors + 1), sum.total) : sum.done || sum.errors ? (sum.errors ? t("summaryErrors", t("summary", sum.done, sum.total), sum.errors) : t("summary", sum.done, sum.total)) : "")}
            </p>
            </div>
          </aside>
        </main>
      )}

      <footer className="flex h-10 flex-none items-center gap-[22px] border-t border-l1 pr-7 pl-9">
        {tab === "convert" ? (
          <>
            {rows.length ? <KeyButton keys={["ENTER"]} label={merge ? t("joinN") : retrying ? t("footRetry") : t("footConvert")} /> : null}
            {rows.length ? <KeyButton keys={["DEL"]} label={t("footRemove")} /> : null}
            {merge ? <KeyButton keys={["ALT", "↑", "↓"]} label={t("footOrder")} /> : null}
            <KeyButton keys={["CTRL+O"]} label={t("footPick")} />
            <KeyButton keys={["ESC"]} label={t("footHide")} />
          </>
        ) : (
          <KeyButton keys={["ESC"]} label={t("footBack")} />
        )}
        <span className="flex-1" />
        <span className="font-mono text-[11px] text-l2">v{view.version}</span>
        <LinkButton onClick={() => void call("app_quit")}>{t("quit")}</LinkButton>
      </footer>
    </div>
  );
}

// ---------------------------------------------------------------- the drop zone and the list

function DropZone({ big, dragging, ringKey, onPick }: { big: boolean; dragging: number | null; ringKey: string; onPick: () => void }) {
  const hot = dragging !== null;
  return (
    <button
      type="button"
      onClick={onPick}
      className={`flex flex-col items-center justify-center gap-2 border border-dashed text-center transition-colors ${big ? "min-h-0 flex-1" : "h-[92px] flex-none"} ${hot ? "border-paper bg-paper/[0.04]" : "border-l2 hover:border-ash"}`}
    >
      <Icon name="drop" className={hot ? "text-paper" : "text-ash"} />
      <span className="text-[14px] text-paper">{hot ? t("dropRelease", files(dragging ?? 0)) : t("dropTitle")}</span>
      <span className="text-[10px] font-medium tracking-[0.14em] whitespace-pre text-ash">{t("dropKinds")}</span>
      {big && ringKey ? <span className="mt-6 max-w-[420px] text-[12px] leading-[18px] text-ash">{t("dropRing", ringKey)}</span> : null}
    </button>
  );
}

function FileList(props: {
  rows: Row[];
  setRows: (f: (rs: Row[]) => Row[]) => void;
  selected: number;
  setSelected: (i: number) => void;
  merge: boolean;
  now: number;
  targetOf: (r: Row) => string | null;
  onRemove: (i: number) => void;
  onRetry: (r: Row) => void;
  setError: (s: string) => void;
}) {
  const { rows, setRows, selected, setSelected, merge, now, targetOf, onRemove, onRetry, setError } = props;
  // dragging a row to a new place (pointer events: the page's HTML drag is Tauri's file drop)
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);
  const start = useRef<{ i: number; y: number } | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const indexAt = (y: number): number => {
    const el = listRef.current;
    if (!el) return 0;
    const top = el.getBoundingClientRect().top - el.scrollTop;
    return Math.max(0, Math.min(rows.length, Math.round((y - top) / 64)));
  };
  return (
    <div
      ref={listRef}
      className="relative min-h-0 flex-1 overflow-y-auto"
      onPointerMove={(e) => {
        if (!start.current) return;
        if (!drag && Math.abs(e.clientY - start.current.y) > 5) setDrag({ from: start.current.i, to: indexAt(e.clientY) });
        else if (drag) setDrag({ ...drag, to: indexAt(e.clientY) });
      }}
      onPointerUp={() => {
        if (drag) {
          const to = drag.to > drag.from ? drag.to - 1 : drag.to;
          setRows((rs) => move(rs, drag.from, to));
          setSelected(to);
        }
        start.current = null;
        setDrag(null);
      }}
      onPointerLeave={() => {
        start.current = null;
        setDrag(null);
      }}
    >
      {rows.map((r, i) => (
        <FileRow
          key={r.path}
          row={r}
          index={i}
          selected={i === selected}
          lifted={drag?.from === i}
          merge={merge}
          now={now}
          to={targetOf(r)}
          onDown={(y) => {
            setSelected(i);
            start.current = { i, y };
          }}
          onRemove={() => onRemove(i)}
          onRetry={() => onRetry(r)}
          setError={setError}
        />
      ))}
      {drag ? <span className="pointer-events-none absolute inset-x-0 h-0.5 bg-paper" style={{ top: drag.to * 64 - 1 }} /> : null}
    </div>
  );
}

function Thumb({ path, kind, side }: { path: string; kind: KindCode | null; side: number }) {
  const [failed, setFailed] = useState(false);
  const url = thumbUrl(path, side * 2);
  const glyph = kind === "audio" || kind === "doc" || kind === "sheet" || kind === "slides" || !url || failed;
  return (
    <span className="grid flex-none place-items-center overflow-hidden bg-ink2 text-ash" style={{ width: side, height: side }}>
      {glyph ? <Icon name={kind ?? "doc"} scale={side >= 44 ? 1.5 : 1.2} /> : <img src={url} alt="" draggable={false} className="h-full w-full object-cover" onError={() => setFailed(true)} />}
    </span>
  );
}

function FileRow(props: {
  row: Row;
  index: number;
  selected: boolean;
  lifted: boolean;
  merge: boolean;
  now: number;
  to: string | null;
  onDown: (y: number) => void;
  onRemove: () => void;
  onRetry: () => void;
  setError: (s: string) => void;
}) {
  const { row: r, index, selected, lifted, merge, now, to, onDown, onRemove, onRetry, setError } = props;
  const info = r.info;
  const meta: string[] = [];
  if (r.kind) meta.push(extOf(r.path));
  if (info?.size) meta.push(size(info.size));
  // done: what it became and how big, rather than the source's picture size
  const done = r.status === "done" && r.dst && r.dstSize !== undefined && !merge;
  if (info?.width && info?.height && r.kind !== "audio") meta.push(`${info.width} × ${info.height}`);
  if (info?.seconds) meta.push(duration(info.seconds));
  if (info?.pages && info.pages > 1) meta.push(pages(info.pages));
  const slow = r.status === "work" && officeOf(r.kind, merge ? "merge" : (to ?? "")) !== "";
  const secsGone = r.started ? Math.max(0, Math.floor((now - r.started) / 1000)) : 0;
  return (
    <div
      onPointerDown={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        onDown(e.clientY);
      }}
      className={`relative flex h-16 cursor-default items-center gap-4 border-b border-l1 pr-2 pl-2 transition-colors select-none ${selected ? "bg-ink2" : "hover:bg-ink2/60"} ${lifted ? "opacity-50" : ""}`}
    >
      {selected ? <span className="absolute inset-y-0 left-0 w-0.5 bg-paper" /> : null}
      <Thumb path={r.path} kind={r.kind} side={48} />
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <b className="truncate text-[14px] font-normal" title={r.path}>
          {baseName(r.path)}
        </b>
        {r.status === "error" ? (
          <i className="truncate text-[11px] text-signal not-italic" title={r.error}>
            {r.error || t("error")}
          </i>
        ) : (
          <i className="truncate font-mono text-[11px] text-ash not-italic">{done ? `${meta.slice(0, 2).join(" ")}  →  ${extOf(r.dst ?? "")} ${size(r.dstSize ?? 0)}` : meta.join("   ")}</i>
        )}
      </span>
      <span className="flex w-[104px] flex-none items-center justify-end gap-2 font-mono text-[11px]">
        {merge ? (
          <span className="text-ash">{String(index + 1).padStart(2, "0")}</span>
        ) : (
          <>
            <span className="text-ash">{extOf(r.path)}</span>
            <Icon name="arrow" className="text-ash" />
            <span className="text-paper">{to ? to.toUpperCase() : "—"}</span>
          </>
        )}
      </span>
      <span className="flex w-[118px] flex-none items-center justify-end gap-3 text-[12px]">
        {r.status === "wait" ? (
          <button type="button" title={t("remove")} aria-label={t("remove")} onClick={onRemove} className="grid h-7 w-7 place-items-center text-ash hover:text-paper">
            <Icon name="x" />
          </button>
        ) : null}
        {r.status === "work" ? <span className="font-mono text-paper">{slow ? secs(secsGone) : `${r.percent}%`}</span> : null}
        {r.status === "done" ? (
          <>
            {r.pages && r.pages > 1 ? <span className="text-ash">{pages(r.pages)}</span> : null}
            <Icon name="check" className="text-paper" />
            <LinkButton onClick={() => r.dst && void call("reveal_path", { path: r.dst }).catch((e) => setError(String(e)))}>{t("show")}</LinkButton>
          </>
        ) : null}
        {r.status === "error" ? <LinkButton onClick={onRetry}>{t("retry")}</LinkButton> : null}
      </span>
      {r.status === "work" ? (
        slow ? (
          <span className="absolute inset-x-0 bottom-0 h-0.5 overflow-hidden">
            <span className="run-seg absolute inset-y-0 w-[120px] bg-paper" />
          </span>
        ) : (
          <span className="absolute bottom-0 left-0 h-0.5 bg-paper transition-[width] duration-200" style={{ width: `${r.percent}%` }} />
        )
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------- «Recent»

function RecentColumn({ items, setRecent, setError }: { items: Recent[]; setRecent: (r: Recent[]) => void; setError: (s: string) => void }) {
  const [menu, setMenu] = useState<{ item: Recent; x: number; y: number } | null>(null);
  useEffect(() => {
    if (!menu) return;
    const close = (): void => setMenu(null);
    window.addEventListener("click", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("blur", close);
    };
  }, [menu]);
  const reveal = (p: string): void => void call("reveal_path", { path: p }).catch((e) => setError(String(e)));
  return (
    <aside className="flex w-[248px] flex-none flex-col border-r border-l1 pt-6 pr-4 pb-4 pl-5">
      <Label className="border-b border-l1 pb-2.5">{t("recent")}</Label>
      {!items.length ? <p className="mt-1 text-[12px] leading-[18px] text-ash">{t("recentEmpty")}</p> : null}
      <div className="min-h-0 flex-1 overflow-y-auto">
        {items.map((it) => (
          <button
            key={it.dst}
            type="button"
            title={it.dst}
            onClick={() => reveal(it.dst)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu({ item: it, x: e.clientX, y: e.clientY });
            }}
            className="flex h-[52px] w-full items-center gap-3 border-b border-l1 text-left transition-colors hover:bg-ink2/60"
          >
            <Thumb path={it.dst} kind={kindOf(it.dst)} side={36} />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="truncate text-[13px]">{midEllipsis(baseName(it.dst), 26)}</span>
              <span className="flex items-center gap-1.5 font-mono text-[10px] text-ash">
                <span>{extOf(it.src)}</span>
                <Icon name="arrow" />
                <span>{it.to.toUpperCase()}</span>
              </span>
            </span>
            <span className="flex-none font-mono text-[10px] text-ash">{when(it.at)}</span>
          </button>
        ))}
      </div>
      {menu ? (
        <div className="fixed z-10 flex w-[190px] flex-col border border-l2 bg-ink1 py-1 shadow-panel" style={{ left: menu.x, top: Math.min(menu.y, window.innerHeight - 110) }}>
          {(
            [
              [t("recentOpen"), () => void call("open_path", { path: menu.item.dst }).catch((e) => setError(String(e)))],
              [t("recentShow"), () => reveal(menu.item.dst)],
              [t("recentForget"), () => void call<Recent[]>("recent_forget", { dst: menu.item.dst }).then(setRecent)],
            ] as const
          ).map(([label, act]) => (
            <button key={label} type="button" onClick={act} className="h-8 px-3 text-left text-[12px] text-paper hover:bg-ink3">
              {label}
            </button>
          ))}
        </div>
      ) : null}
    </aside>
  );
}

// ---------------------------------------------------------------- the panel's pieces

function KindRow({ kind, count, targets, value, onPick }: { kind: KindCode; count: number; targets: string[]; value: string | null; onPick: (to: string) => void }) {
  return (
    <div className="mb-3">
      <div className="mb-1.5 flex items-center gap-2 text-[12px] text-ash">
        <Icon name={kind} />
        <span>
          {kindTitle(kind)}, <span className="font-mono">{count}</span>
        </span>
      </div>
      {targets.length ? (
        <div className="flex flex-wrap gap-1.5">
          {(kind === "video" ? targets.filter((x) => !SOUND.has(x)) : targets).map((to) => (
            <button
              key={to}
              type="button"
              title={kindCount(kind, count)}
              onClick={() => onPick(to)}
              className={`h-8 w-[56px] border font-mono text-[11px] font-semibold tracking-[0.06em] transition-colors ${value === to ? "border-paper bg-paper text-ink0" : "border-l2 text-ash hover:border-ash hover:text-paper"}`}
            >
              {to.toUpperCase()}
            </button>
          ))}
          {kind === "video" && targets.some((x) => SOUND.has(x)) ? (
            <>
              <span className="basis-full" />
              <span className="flex h-8 w-[56px] items-center text-[9px] font-medium tracking-[0.14em] text-ash">{t("ringSound")}</span>
              {targets
                .filter((x) => SOUND.has(x))
                .map((to) => (
                  <Chip key={to} to={to} on={value === to} title={kindCount(kind, count)} onPick={onPick} />
                ))}
            </>
          ) : null}
        </div>
      ) : (
        <div className="text-[12px] text-ash">{t("noTargets")}</div>
      )}
    </div>
  );
}

/** A video's sound alone: MP3, WAV, M4A (the ring signs them «ЗВУК» too). */
const SOUND = new Set(["mp3", "wav", "m4a"]);

function Chip({ to, on, title, onPick }: { to: string; on: boolean; title: string; onPick: (to: string) => void }) {
  return (
    <button
      type="button"
      title={title}
      onClick={() => onPick(to)}
      className={`h-8 w-[56px] border font-mono text-[11px] font-semibold tracking-[0.06em] transition-colors ${on ? "border-paper bg-paper text-ink0" : "border-l2 text-ash hover:border-ash hover:text-paper"}`}
    >
      {to.toUpperCase()}
    </button>
  );
}

/** The quality slider (a 3 px track, a 2 × 12 handle, as the hub's), saved when let go. */
function Quality({ value, onCommit }: { value: number; onCommit: (q: number) => void }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  return (
    <div className="flex items-center gap-3">
      <input
        type="range"
        min={10}
        max={100}
        step={5}
        value={v}
        onChange={(e) => setV(Number(e.target.value))}
        onPointerUp={() => onCommit(v)}
        onKeyUp={() => onCommit(v)}
        className="lm-range h-3 flex-1"
        style={{ ["--p" as string]: `${((v - 10) / 90) * 100}%` }}
      />
      <span className="w-12 text-right font-mono text-[12px]">{v} %</span>
    </div>
  );
}

/**
 * The tabs as the hub's header (LUX/Header): Q, the labels (10 px caps, ash; paper on hover with a line
 * growing under it; Zusker Light +12 % looks like the hub's Regular +8 %, which iced draws thinner), the current one on the apricot plate (ink → apricot, 28 high, 12 each side)
 * that slides to the next in 200 ms, E.
 */
function Tabs({ tab, setTab, lang }: { tab: Tab; setTab: (t: Tab) => void; lang: string }) {
  const refs = useRef<Partial<Record<Tab, HTMLButtonElement | null>>>({});
  const [plate, setPlate] = useState<{ left: number; width: number } | null>(null);
  const [slide, setSlide] = useState(false);
  useLayoutEffect(() => {
    const measure = (): void => {
      const b = refs.current[tab];
      if (b) setPlate({ left: b.offsetLeft, width: b.offsetWidth });
    };
    measure();
    // the fonts may come a moment later and change the widths
    void document.fonts?.ready.then(measure);
  }, [tab, lang]);
  useEffect(() => {
    // no slide on the first paint, only between tabs
    const id = requestAnimationFrame(() => setSlide(true));
    return () => cancelAnimationFrame(id);
  }, []);
  return (
    <nav className="flex h-full items-center">
      <TabKey label="Q" title={t("tabConvert")} onClick={() => setTab("convert")} />
      <div className="relative mx-3 flex items-center">
        {plate ? (
          <span
            aria-hidden="true"
            className={`absolute top-0 h-7 bg-linear-to-b from-ink0/0 to-apricot ${slide ? "transition-[left,width] duration-200 ease-lux" : ""}`}
            style={{ left: plate.left, width: plate.width }}
          />
        ) : null}
        {TABS.map((id) => (
          <button
            key={id}
            ref={(el) => {
              refs.current[id] = el;
            }}
            type="button"
            onClick={() => setTab(id)}
            className={`group relative z-[1] h-7 px-3 text-[10px] font-light tracking-[0.12em] transition-colors duration-150 ${tab === id ? "text-paper" : "text-ash hover:text-paper"}`}
          >
            {id === "convert" ? t("tabConvert") : t("tabSettings")}
            {tab === id ? null : <span aria-hidden="true" className="absolute bottom-0.5 left-3 h-px w-0 bg-ash transition-[width] duration-200 ease-lux group-hover:w-[calc(100%-24px)]" />}
          </button>
        ))}
      </div>
      <TabKey label="E" title={t("tabSettings")} onClick={() => setTab("settings")} />
    </nav>
  );
}

/** Q or E beside the tabs: a LUX/Button key alone, the header's full height to click. */
function TabKey({ label, title, onClick }: { label: string; title: string; onClick: () => void }) {
  return (
    <button type="button" title={title} aria-label={title} onClick={onClick} className="btn-key flex h-full items-center px-1.5">
      <Kc label={label} />
    </button>
  );
}

function WinButton({ title, icon, onClick }: { title: string; icon: string; onClick: () => void }) {
  return (
    <button type="button" title={title} aria-label={title} onClick={onClick} className="grid h-10 w-11 place-items-center text-ash transition-colors hover:bg-ink2 hover:text-paper">
      <Icon name={icon} />
    </button>
  );
}
