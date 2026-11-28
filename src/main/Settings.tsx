/**
 * The settings tab: what LuxMorph converts with (FFmpeg found or not, and how to get it; PDFium; the
 * Office programs), the ring at the cursor and its key, the window's global key, Windows and language,
 * the licences.
 */
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { t } from "../common/i18n.ts";
import { chip, record } from "../common/keys.ts";
import { Icon, Kc } from "../common/ui.tsx";
import { call, type View } from "./api.ts";
import { Check, Label, LinkButton, Section } from "./parts.tsx";

type Listening = { live: string; note: string } | null;

export function SettingsTab(props: { view: View; show: (v: View | null) => void; change: (patch: Record<string, unknown>) => Promise<void>; setError: (s: string) => void; error: string }) {
  const { view, show, change, setError, error } = props;
  const s = view.settings;
  const e = view.engine;
  const [listening, setListening] = useState<Listening>(null);
  const [checking, setChecking] = useState(false);
  const live = useRef(listening);
  live.current = listening;

  const stop = useCallback(async () => {
    setListening(null);
    await call("settings_keys_pause", { paused: false }).catch(() => null);
    show(await call<View>("app_view"));
  }, [show]);

  const listen = useCallback(async () => {
    setListening({ live: "", note: "" });
    await call("settings_keys_pause", { paused: true }).catch(() => null);
  }, []);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent): void => {
      const rec = live.current;
      if (!rec) return;
      ev.preventDefault();
      ev.stopPropagation();
      const plain = !ev.ctrlKey && !ev.altKey && !ev.shiftKey && !ev.metaKey;
      if (ev.key === "Escape" && plain) return void stop();
      if ((ev.key === "Backspace" || ev.key === "Delete") && plain) {
        void change({ key_open: "" }).then(stop);
        return;
      }
      const r = record(ev);
      if (r.kind === "wait") {
        const held = [ev.ctrlKey && "Ctrl", ev.altKey && "Alt", ev.shiftKey && "Shift", ev.metaKey && "Super"].filter(Boolean).join("+");
        setListening({ live: `${held}+…`, note: "" });
      } else if (r.kind === "needs-modifier") setListening({ live: "", note: t("keyNeedsModifier") });
      else if (r.kind === "ok") void change({ key_open: r.label }).then(stop);
    };
    const onBlur = (): void => void (live.current && stop());
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", onBlur);
    };
  }, [change, stop]);

  const act = (cmd: string): void => {
    void call<View | null>(cmd)
      .then((v) => v && show(v))
      .catch((x) => setError(String(x instanceof Error ? x.message : x)));
  };

  const check = (): void => {
    setChecking(true);
    void call<View>("ffmpeg_check")
      .then(show)
      .finally(() => setChecking(false));
  };

  let keyChip;
  if (listening) keyChip = <Kc label={listening.live ? chip(listening.live) : t("keyListen").toUpperCase()} variant="listen" />;
  else if (s.key_open) keyChip = <Kc label={chip(s.key_open)} variant={view.key_ok === false ? "danger" : ""} />;
  else keyChip = <Kc label={t("keyNone")} variant="ghost" />;

  return (
    <main className="flex min-h-0 flex-1 gap-8 pt-6 pr-7 pb-[18px] pl-9">
      <section className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <h1 className="m-0 text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
          LuxMorph <span className="font-normal text-ash">{t("setTitle")}</span>
        </h1>
        <p className="mt-1.5 mb-5 max-w-[560px] text-[13px] leading-[19px] text-ash">{t("setLead")}</p>
        <Label className="border-b border-l1 pb-2.5">{t("engines")}</Label>

        <Engine ok={e.ffmpeg} icon="video" title={e.ffmpeg ? t("ffFound", e.ffmpeg_version || "") : t("ffMissing")} line={e.ffmpeg ? t("ffFoundLine") : t("ffMissingLine")} path={e.ffmpeg ? e.ffmpeg_path : ""}>
          {!e.ffmpeg && e.winget ? (
            <button type="button" onClick={() => act("ffmpeg_install")} className="h-8 bg-paper px-3 text-[12px] font-medium text-ink0 hover:bg-[#f6f2ec]">
              {t("ffInstall")}
            </button>
          ) : null}
          <LinkButton onClick={() => act("ffmpeg_pick")}>{t("ffPick")}</LinkButton>
          {s.ffmpeg ? <LinkButton onClick={() => void change({ ffmpeg: "" })}>{t("ffReset")}</LinkButton> : null}
          <LinkButton onClick={check}>{checking ? "…" : t("ffCheck")}</LinkButton>
        </Engine>
        {!e.ffmpeg ? <p className="mt-0 mb-2 pl-[60px] text-[12px] text-ash">{e.winget ? t("ffInstallLine") : t("ffNoWinget")}</p> : null}

        <Engine ok={e.pdf} icon="pdf" title={e.pdf ? t("pdfOk") : t("pdfFail")} line={t("pdfOkLine")} />
        <Engine ok={e.office.length > 0} icon="doc" title={e.office.length ? `${t("office")}: ${e.office.join(", ")}` : t("office")} line={e.office.length ? t("officeLine") : t("officeNone")} />
      </section>

      <aside className="flex w-[380px] flex-none flex-col overflow-y-auto border border-l1 bg-ink0/85 px-[22px] pt-[18px] pb-4">
        <div className="pb-3.5">
          <Label>{t("ring")}</Label>
          <div className="flex items-center justify-between gap-3">
            <Check checked={s.ring} label={t("ringOn")} onChange={(v) => void change({ ring: v })} />
          </div>
          <div className={`mt-2 flex gap-1.5 ${s.ring ? "" : "opacity-50"}`}>
            {(["ctrl", "alt", "shift"] as const).map((k) => (
              <button
                key={k}
                type="button"
                onClick={() => void change({ ring_key: k })}
                className={`h-7 w-16 border font-mono text-[11px] font-semibold tracking-[0.06em] transition-colors ${s.ring_key === k ? "border-paper bg-paper text-ink0" : "border-l2 text-ash hover:border-ash hover:text-paper"}`}
              >
                {k.toUpperCase()}
              </button>
            ))}
          </div>
          <p className="mt-2 mb-0 text-[12px] leading-[17px] text-ash">{t("ringLine")}</p>
          <p className="mt-1 mb-0 text-[12px] leading-[17px] text-ash">{t("ringFlip")}</p>
        </div>

        <Section>
          <Label>{t("keyOpen")}</Label>
          <div className="flex items-center gap-3" data-listening={listening ? "" : undefined}>
            <button type="button" className="flex p-0" onClick={() => void listen()}>
              {keyChip}
            </button>
            <LinkButton onClick={() => void listen()}>{s.key_open ? t("change") : t("keySet")}</LinkButton>
          </div>
          {listening ? <div className="mt-1 text-[11px] text-paper">{listening.note || t("keyListenHint")}</div> : null}
          {!listening && s.key_open && view.key_ok === false ? <div className="mt-1 text-[11px] text-signal">{t("keyTaken")}</div> : null}
        </Section>

        <Section>
          <Label>{t("system")}</Label>
          <Check checked={s.autostart} label={t("autostart")} onChange={(v) => void change({ autostart: v })} />
          <div className="mt-2 flex items-center gap-3">
            <span className="text-[12px] text-ash">{t("language")}</span>
            <div className="flex border border-l2">
              {[
                ["auto", t("langAuto")],
                ["ru", "Русский"],
                ["en", "English"],
              ].map(([value, text], i) => (
                <button
                  key={value}
                  type="button"
                  onClick={() => void change({ lang: value })}
                  className={`h-[26px] px-2.5 text-[12px] whitespace-nowrap ${i ? "border-l border-l2" : ""} ${s.lang === value ? "bg-paper text-ink0" : "text-ash hover:text-paper"}`}
                >
                  {text}
                </button>
              ))}
            </div>
          </div>
        </Section>

        <Section>
          <Label>{t("about")}</Label>
          <p className="mt-0 mb-2 text-[12px] leading-[17px] text-ash">{t("aboutLine")}</p>
          <div className="flex gap-4">
            <LinkButton onClick={() => void call("licenses_open").catch((x) => setError(String(x)))}>{t("licenses")}</LinkButton>
            <LinkButton onClick={() => void call("open_path", { path: "https://github.com/timaTyannn/LuxMorph" }).catch((x) => setError(String(x)))}>github.com/timaTyannn/LuxMorph</LinkButton>
          </div>
        </Section>
        <div className="flex-1" />
        {error ? <p className="mt-2 mb-0 text-[12px] text-signal">{error}</p> : null}
      </aside>
    </main>
  );
}

function Engine(props: { ok: boolean; icon: string; title: string; line: string; path?: string; children?: ReactNode }) {
  const { ok, icon, title, line, path, children } = props;
  return (
    <div className="flex min-h-16 items-center gap-4 border-b border-l1 py-3 pr-3 pl-2">
      <span className={`grid h-11 w-11 flex-none place-items-center ${ok ? "bg-ink3 text-paper" : "bg-ink2 text-ash"}`}>
        <Icon name={icon} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <b className={`text-[15px] font-medium ${ok ? "" : "text-signal"}`}>{title}</b>
        <i className="text-[12px] text-ash not-italic">{line}</i>
        {path ? (
          <i className="truncate font-mono text-[11px] text-l2 not-italic" title={path}>
            {path}
          </i>
        ) : null}
        {children ? <span className="mt-1.5 flex flex-wrap items-center gap-4">{children}</span> : null}
      </span>
      <span className="grid w-6 flex-none place-items-center text-paper">{ok ? <Icon name="check" /> : null}</span>
    </div>
  );
}
