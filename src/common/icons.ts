/**
 * Icons, drawn as in Lux's design system: 16 × 16 with a 1.4 px line, round caps and joins (the kinds
 * and «One PDF» are the vectors of DesignHub's frame И-15; the picture, video and note glyphs are the
 * shtorka's). Drawn by `<Icon>` (ui.tsx) in `currentColor`. The ring draws the same paths in its SVG.
 */
export type IconData = { w: number; h: number; d: string; sw?: number; fill?: string; dash?: string };

export const ICONS: Record<string, IconData> = {
  // the kinds (И-15 and the shtorka)
  image: { w: 16, h: 16, d: "M2 2.5H14V13.5H2ZM2 11L6 7.5 9 10 11 8.5 14 11M10.5 5.5h.1" },
  gif: { w: 16, h: 16, d: "M2 2.5H14V13.5H2ZM5 6.5V9.5M7.5 6.5H10.5M7.5 8H9.5M7.5 6.5V9.5" },
  video: { w: 16, h: 16, d: "M2 4H11V12H2ZM11 7L14.5 5V11L11 9" },
  audio: { w: 16, h: 16, d: "M6 12.5A2 2 0 1 1 2 12.5 2 2 0 0 1 6 12.5ZM6 12.5V2.5L13.5 1.5V10.5M13.5 10.5A2 2 0 1 1 9.5 10.5 2 2 0 0 1 13.5 10.5Z" },
  pdf: { w: 16, h: 16, d: "M3.5 1.5H9.5L12.5 4.5V14.5H3.5ZM9.5 1.5V4.5H12.5M6.5 12.5V7.5H8.6C9.6 7.5 10.3 8.2 10.3 9.1 10.3 10 9.6 10.7 8.6 10.7H6.5" },
  doc: { w: 16, h: 16, d: "M3.5 1.5H9.5L12.5 4.5V14.5H3.5ZM9.5 1.5V4.5H12.5M5.5 7.5H10.5M5.5 10H10.5M5.5 12.5H8.5" },
  sheet: { w: 16, h: 16, d: "M2 2.5H14V13.5H2ZM2 6H14M2 9.75H14M6.5 2.5V13.5" },
  slides: { w: 16, h: 16, d: "M1.5 2.5H14.5V10.5H1.5ZM8 10.5V12.5M5.5 14.5L8 12.5 10.5 14.5M4.5 8L6.75 5.75 8.75 7.25 11.5 4.5" },
  merge: { w: 16, h: 16, d: "M6 1.5H11.5L14 4V11.5M3.5 4H9L11.5 6.5V14.5H3.5ZM5.5 9.5H9.5M5.5 12H8" },
  // the converter: two arrows going round
  convert: { w: 16, h: 16, d: "M13.5 7A5.5 5.5 0 0 0 3.6 4.6M2.5 9A5.5 5.5 0 0 0 12.4 11.4M3.2 1.8V4.9H6.3M12.8 14.2V11.1H9.7" },
  // «Open in LuxMorph»: a square with an arrow out of its corner (DesignHub, 28.11)
  open: { w: 16, h: 16, d: "M7 2.5H2.5V13.5H13.5V9M9.5 2.5H13.5V6.5M13.5 2.5L7.5 8.5" },
  // a file going down into a tray (the drop zone, 24 across)
  drop: { w: 22, h: 22, d: "M11 1V13M6.5 8.5L11 13 15.5 8.5M1 14V20H21V14" },
  folder: { w: 13, h: 10.5, d: "M0 0H4.5L6 1.5H13V10.5H0Z" },
  arrow: { w: 12, h: 8, d: "M0 4H11.5M8 0.5L11.5 4 8 7.5" },
  check: { w: 11, h: 9, d: "M1 5l3 3 6-7", sw: 2 },
  x: { w: 8, h: 8, d: "M8 0L0 8M0 0L8 8" },
  gear: { w: 16, h: 16, d: "M2 5H14M2 11H14M5.5 3V7M10.5 9V13" },
  // the window's own buttons (as the hub's header: thin, 10 px)
  minus: { w: 10, h: 1, d: "M0 0.5H10", sw: 1.2 },
  close: { w: 10, h: 10, d: "M0 0L10 10M10 0L0 10", sw: 1.2 },
};

/** The drawn size of an icon: its own size plus its line, so the line is never cut. */
export function iconBox(name: string): { w: number; h: number; pad: number; sw: number } | null {
  const i = ICONS[name];
  if (!i) return null;
  const sw = i.sw ?? 1.4;
  return { w: +(i.w + sw).toFixed(2), h: +(i.h + sw).toFixed(2), pad: sw / 2, sw };
}
