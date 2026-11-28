/**
 * Small pieces both tabs use: the MICRO label, a section with a hairline, the hub's square check box
 * and radio, a quiet text button.
 */
import type { ReactNode } from "react";

export function Label({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`mb-2.5 text-[10px] font-medium tracking-[0.14em] text-ash ${className}`}>{children}</div>;
}

export function Section({ children }: { children: ReactNode }) {
  return <div className="border-t border-l1 py-3.5">{children}</div>;
}

/** A square box: a radio or a checkbox, as the hub's (14, with a 6 square inside when on). */
export function Check({ checked, label, onChange, round = false }: { checked: boolean; label: string; onChange: (v: boolean) => void; round?: boolean }) {
  return (
    <label className="group flex h-[26px] cursor-pointer items-center gap-2.5 text-[13px]">
      <input type={round ? "radio" : "checkbox"} className="peer sr-only" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span
        className={`relative h-3.5 w-3.5 flex-none border peer-focus-visible:outline peer-focus-visible:outline-1 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-paper ${checked ? "border-paper" : "border-l2 group-hover:border-ash"}`}
      >
        {checked ? <span className="absolute inset-[3px] bg-paper" /> : null}
      </span>
      {label}
    </label>
  );
}

export function LinkButton({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="p-0 text-[12px] whitespace-nowrap text-ash transition-colors hover:text-paper">
      {children}
    </button>
  );
}

