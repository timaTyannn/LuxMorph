/**
 * The light from above, as in Lux's hub (Lux design system «glow», v2): a fan of 11 apricot rays from one
 * point just over the top edge, plus a soft band at the source and a wide wash. The rays differ in width,
 * brightness and length and never cross; they breathe and sway slowly. 30 frames a second while the
 * window is visible, still when Windows asks for less motion.
 *
 * Numbers are in a 1920 × 1080 design space, scaled by the window's height. Drawn at half resolution:
 * the light is soft anyway, and blur is cheap there.
 */

/** th: degrees from straight down (+ right), w: width in degrees, a: peak alpha, L: length, blur, P / Q: breathing / sway periods (s), ph / ps: phases. */
const RAYS: Array<[number, number, number, number, number, number, number, number, number]> = [
  [-66.3, 5.3, 0.042, 827, 28, 9.9, 12.9, 5.39, 5.49],
  [-54.9, 3.9, 0.077, 959, 26, 10.1, 9.3, 3.31, 4.73],
  [-40.8, 9.7, 0.045, 896, 18, 9.0, 12.1, 2.62, 3.62],
  [-28.7, 3.0, 0.149, 1071, 21, 9.8, 11.4, 4.1, 1.88],
  [-18.3, 2.6, 0.131, 1072, 19, 6.6, 8.7, 1.77, 4.87],
  [-4.3, 12.4, 0.04, 942, 23, 10.2, 9.6, 0.69, 0.22],
  [12.9, 10.7, 0.096, 1033, 23, 8.1, 11.0, 1.73, 1.13],
  [24.9, 4.0, 0.073, 1158, 29, 6.3, 11.8, 4.16, 6.23],
  [34.6, 6.8, 0.076, 1059, 16, 11.7, 8.6, 4.51, 4.75],
  [51.9, 12.4, 0.128, 842, 15, 6.5, 9.2, 2.94, 5.27],
  [65.5, 6.5, 0.11, 856, 21, 6.5, 9.8, 2.35, 4.22],
];
const COLOR = [224, 157, 105];
const RES = 0.5;
const FPS = 30;
/** The hub's numbers are for a 1920 × 1080 window; a small settings window needs more light to show it. */
const GAIN = 2.4;
const MAX_ALPHA = 0.42;

/** Puts the light into `parent` (first child, behind everything); returns the way to take it out. */
export function mountGlow(parent: HTMLElement): () => void {
  const canvas = document.createElement("canvas");
  canvas.className = "glow";
  canvas.setAttribute("aria-hidden", "true");
  parent.prepend(canvas);
  const g = canvas.getContext("2d");
  if (!g) return () => canvas.remove();
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const born = performance.now();
  let last = 0;
  let frame = 0;

  const size = (): void => {
    canvas.width = Math.max(1, Math.round(parent.clientWidth * RES));
    canvas.height = Math.max(1, Math.round(parent.clientHeight * RES));
  };

  const paint = (time: number): void => {
    const W = canvas.width;
    const H = canvas.height;
    const k = H / 1080;
    const t = still.matches ? 0 : time / 1000;
    // the first 1.2 s fade in
    const fade = Math.min(1, (performance.now() - born) / 1200);
    const sx = W / 2;
    const sy = -24 * k;
    const [r, gr, b] = COLOR;
    const rgba = (a: number): string => `rgba(${r}, ${gr}, ${b}, ${Math.max(0, Math.min(MAX_ALPHA, a * GAIN * fade))})`;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, W, H);
    g.globalCompositeOperation = "lighter";

    // the wash: 1800 × 1100 at (960, -10), static
    ellipse(g, sx, -10 * k, 900 * k, 550 * k, [
      [0, rgba(0.05)],
      [0.5, rgba(0.0175)],
      [1, rgba(0)],
    ]);
    // the rays
    for (const [th0, w0, a0, L0, blur, P, Q, ph, ps] of RAYS) {
      const a = a0 * (0.7 + 0.3 * Math.sin((2 * Math.PI * t) / P + ph));
      const th = ((th0 + Math.sin((2 * Math.PI * t) / Q + ps)) * Math.PI) / 180;
      const w = ((w0 * (1 + 0.12 * Math.sin((2 * Math.PI * t) / P + ph + Math.PI / 2))) * Math.PI) / 180;
      const L = L0 * k;
      const dir = (ang: number): [number, number] => [Math.sin(ang), Math.cos(ang)];
      const [px, py] = [Math.cos(th), -Math.sin(th)];
      const half = 7 * k;
      const [lx, ly] = dir(th - w / 2);
      const [rx, ry] = dir(th + w / 2);
      g.save();
      g.filter = `blur(${Math.max(1, blur * k)}px)`;
      const grad = g.createRadialGradient(sx, sy, 0, sx, sy, L);
      grad.addColorStop(0, rgba(a));
      grad.addColorStop(0.45, rgba(a * 0.45));
      grad.addColorStop(1, rgba(0));
      g.fillStyle = grad;
      g.beginPath();
      g.moveTo(sx - px * half, sy - py * half);
      g.lineTo(sx + lx * L, sy + ly * L);
      g.lineTo(sx + rx * L, sy + ry * L);
      g.lineTo(sx + px * half, sy + py * half);
      g.closePath();
      g.fill();
      g.restore();
    }
    // the band at the source: 1100 × 240 at (960, 0), breathing
    const band = 0.13 * (0.85 + 0.15 * Math.sin((2 * Math.PI * t) / 8));
    g.save();
    g.filter = `blur(${Math.max(1, 24 * k)}px)`;
    ellipse(g, sx, 0, 550 * k, 120 * k, [
      [0, rgba(band)],
      [0.45, rgba(band * 0.4)],
      [1, rgba(0)],
    ]);
    g.restore();
    g.globalCompositeOperation = "source-over";
  };

  const tick = (now: number): void => {
    frame = 0;
    if (document.hidden) return;
    if (now - last >= 1000 / FPS - 2) {
      last = now;
      paint(now - born);
    }
    // a still glow needs no more frames once it has faded in
    if (!still.matches || now - born < 1300) frame = requestAnimationFrame(tick);
  };
  const start = (): void => {
    if (!frame && !document.hidden) frame = requestAnimationFrame(tick);
  };

  size();
  const resize = new ResizeObserver(() => {
    size();
    paint(performance.now() - born);
  });
  resize.observe(parent);
  document.addEventListener("visibilitychange", start);
  still.addEventListener("change", start);
  start();
  return () => {
    cancelAnimationFrame(frame);
    resize.disconnect();
    document.removeEventListener("visibilitychange", start);
    still.removeEventListener("change", start);
    canvas.remove();
  };
}

/** A radial ellipse at (cx, cy) with radii (rx, ry) and colour stops. */
function ellipse(g: CanvasRenderingContext2D, cx: number, cy: number, rx: number, ry: number, stops: Array<[number, string]>): void {
  g.save();
  g.translate(cx, cy);
  g.scale(rx, ry);
  const grad = g.createRadialGradient(0, 0, 0, 0, 0, 1);
  for (const [at, c] of stops) grad.addColorStop(at, c);
  g.fillStyle = grad;
  g.beginPath();
  g.arc(0, 0, 1, 0, Math.PI * 2);
  g.fill();
  g.restore();
}
