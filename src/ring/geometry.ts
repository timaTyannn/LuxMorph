/**
 * The ring's geometry without the DOM, so it can be tested: 320 × 320, centre (160, 160), sectors
 * between r 64 and r 130 with a constant 3 px gap, sector 0 centred on the top, clockwise. A sector is
 * chosen by its angle once the cursor is past r 64, up to the window's edge.
 */
export const SIDE = 320;
export const C = SIDE / 2;
export const R_OUT = 130;
export const R_IN = 64;
export const R_LABEL = 97;
export const GAP = 3;
export const PUSH = 6;

/** The sector of `n` under a point of the window, or -1 inside the centre. */
export function sectorAt(x: number, y: number, n: number): number {
  const dx = x - C;
  const dy = y - C;
  if (n <= 0 || Math.hypot(dx, dy) < R_IN) return -1;
  const step = (Math.PI * 2) / n;
  const a = (Math.atan2(dx, -dy) + Math.PI * 2 + step / 2) % (Math.PI * 2);
  return Math.floor(a / step) % n;
}

const pt = (r: number, a: number): string => `${(C + r * Math.sin(a)).toFixed(2)} ${(C - r * Math.cos(a)).toFixed(2)}`;

/** Sector i of n as an SVG path; one sector is the whole ring (a donut). */
export function sectorPath(i: number, n: number): string {
  if (n === 1) {
    return `M${C} ${C - R_OUT}A${R_OUT} ${R_OUT} 0 1 1 ${C - 0.01} ${C - R_OUT}ZM${C} ${C - R_IN}A${R_IN} ${R_IN} 0 1 0 ${C + 0.01} ${C - R_IN}Z`;
  }
  const step = (Math.PI * 2) / n;
  const a0 = (i - 0.5) * step;
  const a1 = (i + 0.5) * step;
  const so = Math.asin(GAP / 2 / R_OUT);
  const si = Math.asin(GAP / 2 / R_IN);
  const big = a1 - a0 - 2 * so > Math.PI ? 1 : 0;
  return `M${pt(R_OUT, a0 + so)}A${R_OUT} ${R_OUT} 0 ${big} 1 ${pt(R_OUT, a1 - so)}L${pt(R_IN, a1 - si)}A${R_IN} ${R_IN} 0 ${big} 0 ${pt(R_IN, a0 + si)}Z`;
}

/** Where a sector's label stands, and which way it pushes out on hover. */
export function labelAt(i: number, n: number): { x: number; y: number; dx: number; dy: number } {
  const a = i * ((Math.PI * 2) / n);
  return { x: C + R_LABEL * Math.sin(a), y: C - R_LABEL * Math.cos(a), dx: PUSH * Math.sin(a), dy: -PUSH * Math.cos(a) };
}

/** The small circle (44) and its plaque beside it, inside the window: where they stand, and if the
 * plaque goes left (no room on the right). */
export function placeSmall(at: { x: number; y: number }, plaqueW: number, plaqueH: number, circle = 44): { x: number; y: number; w: number; h: number; left: boolean } {
  const pw = Math.min(plaqueW, SIDE - circle - 16);
  const w = circle + 8 + pw;
  const h = Math.max(circle, plaqueH);
  const left = at.x + circle / 2 + 8 + pw > SIDE - 4 && at.x - circle / 2 - 8 - pw >= 4;
  let x = left ? at.x + circle / 2 - w : at.x - circle / 2;
  let y = at.y - h / 2;
  x = Math.max(4, Math.min(x, SIDE - w - 4));
  y = Math.max(4, Math.min(y, SIDE - h - 4));
  return { x, y, w, h, left };
}
