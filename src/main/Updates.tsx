/**
 * «About → Version»: this build's version, «Check for updates» (and a quiet check when the settings
 * open, if it is on), «Update» when GitHub has a newer release, then the download's progress and the
 * restart (update.rs does the work, its steps come as `luxmorph://update` events).
 */
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { t } from "../common/i18n.ts";
import { call, tauri, type Settings, type UpdateCheck } from "./api.ts";
import { Check, LinkButton } from "./parts.tsx";

type State =
  | { kind: "idle" }
  | { kind: "checking"; quiet: boolean }
  | { kind: "latest" }
  | { kind: "available"; check: UpdateCheck }
  | { kind: "download"; percent: number }
  | { kind: "verify" }
  | { kind: "restart" }
  | { kind: "error"; message: string };

/** One quiet check per run of the app, not one per opening of the tab. */
let quietDone = false;

export function Updates(props: { version: string; s: Settings; change: (patch: Record<string, unknown>) => Promise<void> }) {
  const { version, s, change } = props;
  const [state, setState] = useState<State>({ kind: "idle" });
  const live = useRef(state);
  live.current = state;

  const check = (quiet: boolean): void => {
    setState({ kind: "checking", quiet });
    void call<UpdateCheck>("update_check")
      .then((c) => setState(c.newer ? { kind: "available", check: c } : quiet ? { kind: "idle" } : { kind: "latest" }))
      .catch((x) => setState(quiet ? { kind: "idle" } : { kind: "error", message: String(x instanceof Error ? x.message : x) }));
  };

  useEffect(() => {
    if (s.updates && !quietDone) {
      quietDone = true;
      check(true);
    }
    // the first opening of the settings only
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!tauri) return;
    const off = listen<{ phase: string; percent?: number; message?: string }>("luxmorph://update", (e) => {
      const p = e.payload;
      if (p.phase === "download") setState({ kind: "download", percent: p.percent ?? 0 });
      else if (p.phase === "verify") setState({ kind: "verify" });
      else if (p.phase === "restart") setState({ kind: "restart" });
    });
    return () => void off.then((f) => f());
  }, []);

  const install = (): void => {
    setState({ kind: "download", percent: 0 });
    void call("update_install").catch((x) => setState({ kind: "error", message: String(x instanceof Error ? x.message : x) }));
  };

  const busy = state.kind === "download" || state.kind === "verify" || state.kind === "restart";
  let action;
  if (state.kind === "available") {
    action = (
      <button type="button" onClick={install} className="h-7 bg-paper px-3 text-[12px] font-medium text-ink0 hover:bg-[#f6f2ec]">
        {t("updInstall")}
      </button>
    );
  } else if (busy) action = null;
  else action = <LinkButton onClick={() => check(false)}>{state.kind === "checking" && !state.quiet ? t("updChecking") : t("updCheck")}</LinkButton>;

  let line: string | null = null;
  if (state.kind === "latest") line = t("updLatest");
  else if (state.kind === "available") line = t("updAvailable", state.check.latest);
  else if (state.kind === "download") line = t("updDownloading", String(state.percent));
  else if (state.kind === "verify") line = t("updVerify");
  else if (state.kind === "restart") line = t("updRestart");

  return (
    <div className="mb-3">
      <div className="flex min-h-[26px] items-center justify-between gap-3 text-[12px]">
        <span className="text-paper">{t("updVersion", version)}</span>
        {action}
      </div>
      {line ? (
        <p className={`mt-1 mb-0 flex items-center gap-3 text-[12px] leading-[17px] ${state.kind === "available" ? "text-paper" : "text-ash"}`}>
          <span>{line}</span>
          {state.kind === "available" && state.check.page ? <LinkButton onClick={() => void call("open_path", { path: state.check.page })}>{t("updWhatsNew")}</LinkButton> : null}
        </p>
      ) : null}
      {state.kind === "download" ? (
        <div className="mt-1.5 h-[3px] w-full bg-ink3">
          <div className="h-full bg-paper transition-[width] duration-200" style={{ width: `${state.percent}%` }} />
        </div>
      ) : null}
      {state.kind === "error" ? <p className="mt-0.5 mb-0 text-[12px] leading-[17px] text-signal">{state.message}</p> : null}
      <div className="mt-3">
        <Check checked={s.updates} label={t("updAuto")} onChange={(v) => void change({ updates: v })} />
      </div>
      <p className="mt-1.5 mb-0 text-[11px] leading-[16px] text-ash">{t("updLine")}</p>
    </div>
  );
}
