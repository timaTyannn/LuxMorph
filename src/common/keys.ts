/**
 * A key press → the global shortcut's label («Ctrl+Alt+S»), as the shell's parser takes it
 * (src-tauri/src/settings.rs `normalize_key`). No DOM here, so the tests run in plain Node.
 */
export interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export type Recorded =
  /** only modifiers so far: keep listening */
  | { kind: "wait" }
  /** a usable shortcut */
  | { kind: "ok"; label: string }
  /** a plain letter or digit, or Shift + one: it would eat ordinary typing */
  | { kind: "needs-modifier" }
  /** a key the shortcut parser does not know */
  | { kind: "unknown" };

const MODIFIERS = new Set(["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight", "OSLeft", "OSRight"]);
/** Keys that make a shortcut on their own. */
const ALONE = new Set(["PrintScreen", "Pause", "ScrollLock", "Insert"]);

/** The key's word in the label, or null when the parser would not take it. */
export function keyName(code: string): string | null {
  let m = /^Key([A-Z])$/.exec(code);
  if (m) return m[1];
  m = /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  m = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (m) return code;
  m = /^Numpad([0-9])$/.exec(code);
  if (m) return `Num${m[1]}`;
  const named: Record<string, string> = {
    PrintScreen: "PrintScreen",
    Pause: "Pause",
    ScrollLock: "ScrollLock",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    Space: "Space",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Minus: "-",
    Equal: "=",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Backquote: "`",
  };
  return named[code] ?? null;
}

export function record(e: KeyLike): Recorded {
  if (MODIFIERS.has(e.code)) return { kind: "wait" };
  const name = keyName(e.code);
  if (!name) return { kind: "unknown" };
  const strong = e.ctrlKey || e.altKey || e.metaKey;
  const fn = /^F\d+$/.test(name);
  if (!strong && !fn && !ALONE.has(name)) return { kind: "needs-modifier" };
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(name);
  return { kind: "ok", label: parts.join("+") };
}

/** «Ctrl+Alt+S» → «CTRL+ALT+S», «Super» shown as «WIN». */
export function chip(label: string): string {
  return label
    .split("+")
    .map((p) => (p === "Super" ? "WIN" : p === "PrintScreen" ? "PRTSC" : p.toUpperCase()))
    .join("+");
}
