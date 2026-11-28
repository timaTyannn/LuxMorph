/**
 * Shared pieces of LuxMorph's interface: icons, the mark, and Lux's LUX/Button keys (styles: theme.css).
 */
import { ICONS, iconBox } from "./icons.ts";

export function Icon({ name, className = "", scale = 1 }: { name: string; className?: string; scale?: number }) {
  const i = ICONS[name];
  const box = iconBox(name);
  if (!i || !box) return null;
  return (
    <svg className={`ico ${className}`} width={box.w * scale} height={box.h * scale} viewBox={`${-box.pad} ${-box.pad} ${box.w} ${box.h}`} aria-hidden="true">
      <path d={i.d} fill="none" stroke="currentColor" strokeWidth={box.sw} strokeLinecap="round" strokeLinejoin="round" strokeDasharray={i.dash} />
      {i.fill ? <path d={i.fill} fill="currentColor" /> : null}
    </svg>
  );
}

/** A ring sector between r 64 % and r 100 % of `r`, centred on angle `a` (0 at the top, clockwise). */
function sector(c: number, rOut: number, rIn: number, i: number, n: number, gap: number): string {
  const step = (Math.PI * 2) / n;
  const a0 = (i - 0.5) * step;
  const a1 = (i + 0.5) * step;
  const so = Math.asin(gap / 2 / rOut);
  const si = Math.asin(gap / 2 / rIn);
  const pt = (r: number, a: number): string => `${(c + r * Math.sin(a)).toFixed(2)} ${(c - r * Math.cos(a)).toFixed(2)}`;
  return `M${pt(rOut, a0 + so)}A${rOut} ${rOut} 0 0 1 ${pt(rOut, a1 - so)}L${pt(rIn, a1 - si)}A${rIn} ${rIn} 0 0 0 ${pt(rIn, a0 + si)}Z`;
}

/** LuxMorph's mark: the ring of formats, one sector lit, around Lux's spark (as the app icon). */
export function Logo({ size = 22 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      {Array.from({ length: 6 }, (_, i) => (
        <path key={i} d={sector(12, 11, 7, i, 6, 1.3)} fill={i === 1 ? "#ede8e1" : "#8c867e"} />
      ))}
      <path d="M12 8.6c.2 1.8 1.5 3.2 3.4 3.4-1.9.2-3.2 1.6-3.4 3.4-.2-1.8-1.5-3.2-3.4-3.4 1.9-.2 3.2-1.6 3.4-3.4Z" fill="#e09d69" />
    </svg>
  );
}

/** Arrows as the hub draws them: a chevron 6 × 3.5, 1.4 px, on a key of its own. */
const ARROW: Record<string, [number, number, string, string]> = {
  "↑": [6, 3.5, "M0 3.5L3 0L6 3.5", "up"],
  "↓": [6, 3.5, "M0 0L3 3.5L6 0", "down"],
  "←": [3.5, 6, "M3.5 0L0 3L3.5 6", "left"],
  "→": [3.5, 6, "M0 0L3.5 3L0 6", "right"],
};

/** One LUX/Button key: `label` is its caption («ENTER», «CTRL+O», «↑»). */
export function Kc({ label, variant = "" }: { label: string; variant?: "" | "ink" | "danger" | "ghost" | "listen" }) {
  const arrow = ARROW[label];
  return (
    <kbd className={`kc${variant ? ` ${variant}` : ""}`} aria-label={arrow ? arrow[3] : label}>
      {arrow ? (
        <svg width={arrow[0] + 1.4} height={arrow[1] + 1.4} viewBox={`-0.7 -0.7 ${arrow[0] + 1.4} ${arrow[1] + 1.4}`} aria-hidden="true">
          <path d={arrow[2]} />
        </svg>
      ) : (
        label
      )}
    </kbd>
  );
}

/** Keys and a caps label after them, 8 px away (LUX/Button). */
export function KeyButton({ keys, label }: { keys: string[]; label: string }) {
  return (
    <span className="btn-key inline-flex items-center gap-2 text-[11px] tracking-[0.08em] uppercase text-paper">
      {keys.map((k) => (
        <Kc key={k} label={k} />
      ))}
      <span>{label}</span>
    </span>
  );
}
