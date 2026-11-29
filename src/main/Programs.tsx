/**
 * «Where the keys work» on the settings tab: everywhere, everywhere but the listed programs, or only in
 * them (apps.rs decides; the ring looks at the program the drag starts in, the window key at the one in
 * front). Programs come from the ones open now or from an .exe picked on disk.
 */
import { useState } from "react";
import { t } from "../common/i18n.ts";
import { Icon } from "../common/ui.tsx";
import { call, type Running, type Settings, type View } from "./api.ts";
import { Label, LinkButton } from "./parts.tsx";

const MODES: Array<[Settings["apps_mode"], "appsAll" | "appsExcept" | "appsOnly"]> = [
  ["all", "appsAll"],
  ["except", "appsExcept"],
  ["only", "appsOnly"],
];

export function Programs(props: { s: Settings; change: (patch: Record<string, unknown>) => Promise<void>; show: (v: View | null) => void; setError: (s: string) => void }) {
  const { s, change, show, setError } = props;
  const [open, setOpen] = useState<Running[] | null>(null);
  const listed = new Set(s.apps);

  const add = (exe: string): void => {
    if (!listed.has(exe)) void change({ apps: [...s.apps, exe] });
  };
  const remove = (exe: string): void => void change({ apps: s.apps.filter((a) => a !== exe) });
  const browse = (): void => {
    if (open) return setOpen(null);
    void call<Running[]>("apps_running")
      .then((list) => setOpen(list ?? []))
      .catch((x) => setError(String(x)));
  };
  const pick = (): void => {
    void call<View | null>("apps_pick")
      .then((v) => v && show(v))
      .catch((x) => setError(String(x instanceof Error ? x.message : x)));
  };

  return (
    <div className="mt-6">
      <Label className="border-b border-l1 pb-2.5">{t("apps")}</Label>
      <p className="mt-0 mb-3 text-[12px] leading-[17px] text-ash">{t("appsLine")}</p>
      <div className="flex w-fit border border-l2">
        {MODES.map(([mode, key], i) => (
          <button
            key={mode}
            type="button"
            onClick={() => void change({ apps_mode: mode })}
            className={`h-[28px] px-3 text-[12px] whitespace-nowrap ${i ? "border-l border-l2" : ""} ${s.apps_mode === mode ? "bg-paper text-ink0" : "text-ash hover:text-paper"}`}
          >
            {t(key)}
          </button>
        ))}
      </div>
      {s.apps_mode === "all" ? null : (
        <>
          <p className="mt-2.5 mb-2 text-[12px] leading-[17px] text-ash">{s.apps_mode === "except" ? t("appsExceptLine") : t("appsOnlyLine")}</p>
          {s.apps.length ? (
            <ul className="m-0 max-w-[560px] list-none p-0">
              {s.apps.map((exe) => (
                <li key={exe} className="flex h-9 items-center gap-3 border-b border-l1 pr-1 pl-2">
                  <span className="min-w-0 flex-1 truncate text-[13px] text-paper">{exe}</span>
                  <button type="button" title={t("appsRemove")} aria-label={`${t("appsRemove")} ${exe}`} onClick={() => remove(exe)} className="grid h-7 w-7 place-items-center text-ash hover:text-paper">
                    <Icon name="x" />
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="mt-0 mb-0 text-[12px] text-paper">{t("appsEmpty")}</p>
          )}
          <div className="mt-2.5 flex items-center gap-4">
            <LinkButton onClick={browse}>{open ? t("appsAddHide") : t("appsAdd")}</LinkButton>
            <LinkButton onClick={pick}>{t("appsPick")}</LinkButton>
          </div>
          {open ? (
            <div className="mt-2 max-h-[220px] max-w-[560px] overflow-y-auto border border-l1 bg-ink0/85">
              {open.length ? (
                open.map((r) => (
                  <button
                    key={r.exe}
                    type="button"
                    disabled={listed.has(r.exe)}
                    onClick={() => add(r.exe)}
                    className="flex h-9 w-full items-center gap-3 border-b border-l1 px-3 text-left last:border-b-0 enabled:hover:bg-ink2 disabled:cursor-default"
                  >
                    <span className={`w-[160px] flex-none truncate text-[13px] ${listed.has(r.exe) ? "text-ash" : "text-paper"}`}>{r.exe}</span>
                    <span className="min-w-0 flex-1 truncate text-[12px] text-ash">{r.title}</span>
                    {listed.has(r.exe) ? <span className="flex-none text-[11px] text-ash">{t("appsListed")}</span> : null}
                  </button>
                ))
              ) : (
                <p className="m-0 px-3 py-2.5 text-[12px] text-ash">{t("appsNoneOpen")}</p>
              )}
            </div>
          ) : null}
        </>
      )}
    </div>
  );
}
