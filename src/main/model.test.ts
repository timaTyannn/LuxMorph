/** The converter window's logic (`model.ts`), without the DOM. */
import { describe, expect, test } from "bun:test";
import { kindOf } from "./api.ts";
import { addPaths, chosen, finish, groups, lossless, move, officeOf, progress, reopen, startRows, summary, tabKey, toggleRingKey, toRun, type Row } from "./model.ts";

const list = (...paths: string[]): Row[] => addPaths([], paths, kindOf).rows;

describe("the list", () => {
  test("files come in once, unknown ones are skipped", () => {
    const { rows, skipped } = addPaths([], ["C:\\a.HEIC", "C:\\b.zip", "C:\\c.mkv", "c:\\A.heic"], kindOf);
    expect(rows.map((r) => [r.path, r.kind])).toEqual([
      ["C:\\a.HEIC", "image"],
      ["C:\\c.mkv", "video"],
    ]);
    expect(skipped).toEqual(["C:\\b.zip"]);
    const many = addPaths([], Array.from({ length: 120 }, (_, i) => `C:\\${i}.png`), kindOf);
    expect(many.rows.length).toBe(100);
  });
  test("grouped by kind in the panel's order", () => {
    const rows = list("C:\\v.mkv", "C:\\a.png", "C:\\d.docx", "C:\\b.jpg", "C:\\s.mp3");
    expect(groups(rows).map((g) => [g.kind, g.paths.length])).toEqual([
      ["image", 2],
      ["video", 1],
      ["audio", 1],
      ["doc", 1],
    ]);
  });
  test("rows move (the merge order)", () => {
    expect(move([1, 2, 3, 4], 0, 2)).toEqual([2, 3, 1, 4]);
    expect(move([1, 2, 3, 4], 3, 0)).toEqual([4, 1, 2, 3]);
    expect(move([1, 2, 3], 1, 1)).toEqual([1, 2, 3]);
    expect(move([1, 2, 3], 5, 0)).toEqual([1, 2, 3]);
    expect(move([1, 2, 3], 0, 99)).toEqual([2, 3, 1]);
  });
});

describe("formats", () => {
  test("the remembered format when offered, else the first", () => {
    expect(chosen("webp", ["png", "jpg", "webp"])).toBe("webp");
    expect(chosen("mp3", ["png", "jpg"])).toBe("png");
    expect(chosen(undefined, ["merge"])).toBeNull();
    expect(chosen("jpg", [])).toBeNull();
  });
  test("Office's jobs and lossless targets", () => {
    expect([officeOf("doc", "pdf"), officeOf("sheet", "pdf"), officeOf("slides", "pdf"), officeOf("pdf", "docx"), officeOf("image", "pdf"), officeOf("pdf", "png")]).toEqual(["Word", "Excel", "PowerPoint", "Word", "", ""]);
    expect([lossless("png"), lossless("flac"), lossless("jpg"), lossless("mp4")]).toEqual([true, true, false, false]);
  });
});

describe("a job's life", () => {
  test("start, progress, results", () => {
    let rows = list("C:\\a.png", "C:\\b.png", "C:\\c.mp3");
    rows = startRows(rows, ["C:\\a.png", "C:\\b.png"], 1000);
    expect(rows.map((r) => r.status)).toEqual(["work", "work", "wait"]);
    expect(rows[0].started).toBe(1000);
    rows = progress(rows, "C:\\a.png", 40);
    rows = progress(rows, "C:\\a.png", 30);
    expect(rows[0].percent).toBe(40);
    rows = progress(rows, "C:\\a.png", 100);
    expect(rows[0].percent).toBe(99);
    rows = finish(
      rows,
      ["C:\\a.png", "C:\\b.png"],
      [
        { src: "C:\\a.png", dst: "C:\\a.jpg", ok: true, error: null },
        { src: "C:\\b.png", dst: null, ok: false, error: "broken" },
      ],
      false,
    );
    expect(rows.map((r) => [r.status, r.dst ?? null, r.error ?? null])).toEqual([
      ["done", "C:\\a.jpg", null],
      ["error", null, "broken"],
      ["wait", null, null],
    ]);
    expect(summary(rows)).toEqual({ total: 3, done: 1, errors: 1, working: 0 });
    expect(toRun(rows).map((r) => r.path)).toEqual(["C:\\b.png", "C:\\c.mp3"]);
  });
  test("a stopped job: rows still working get its reason", () => {
    let rows = startRows(list("C:\\a.png", "C:\\b.png"), ["C:\\a.png", "C:\\b.png"], 0);
    rows = finish(
      rows,
      ["C:\\a.png", "C:\\b.png"],
      [
        { src: "C:\\a.png", dst: "C:\\a.jpg", ok: true, error: null },
        { src: null, dst: null, ok: false, error: "Stopped" },
      ],
      false,
    );
    expect(rows.map((r) => [r.status, r.error ?? null])).toEqual([
      ["done", null],
      ["error", "Stopped"],
    ]);
  });
  test("«One PDF»: one result for every file", () => {
    const paths = ["C:\\a.pdf", "C:\\b.png"];
    const rows = finish(startRows(list(...paths), paths, 0), paths, [{ src: "C:\\a.pdf", dst: "C:\\a и ещё 1.pdf", ok: true, error: null, pages: 5 }], true);
    expect(rows.every((r) => r.status === "done" && r.dst === "C:\\a и ещё 1.pdf" && r.pages === 5)).toBe(true);
    const failed = finish(startRows(list(...paths), paths, 0), paths, [{ src: "C:\\a.pdf", dst: null, ok: false, error: "password" }], true);
    expect(failed.every((r) => r.status === "error" && r.error === "password")).toBe(true);
  });
  test("a new format opens finished rows again", () => {
    const paths = ["C:\\a.png", "C:\\c.mp3"];
    let rows = finish(
      startRows(list(...paths), paths, 0),
      paths,
      [
        { src: "C:\\a.png", dst: "C:\\a.jpg", ok: true, error: null },
        { src: "C:\\c.mp3", dst: "C:\\c.wav", ok: true, error: null },
      ],
      false,
    );
    rows = reopen(rows, ["image"]);
    expect(rows.map((r) => r.status)).toEqual(["wait", "done"]);
    expect(reopen(rows, "all").every((r) => r.status === "wait" && !r.dst)).toBe(true);
  });
});

describe("the header's keys", () => {
  const key = (code: string, more: Partial<{ ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; repeat: boolean }> = {}) => ({
    code,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    repeat: false,
    ...more,
  });
  test("Q and E step through the tabs, on any layout", () => {
    expect(tabKey(key("KeyQ"), false)).toBe("convert");
    expect(tabKey(key("KeyE"), false)).toBe("settings");
    expect(tabKey(key("KeyW"), false)).toBeNull();
  });
  test("not with a modifier, a held key or in a field", () => {
    expect(tabKey(key("KeyE", { ctrlKey: true }), false)).toBeNull();
    expect(tabKey(key("KeyE", { altKey: true }), false)).toBeNull();
    expect(tabKey(key("KeyQ", { shiftKey: true }), false)).toBeNull();
    expect(tabKey(key("KeyQ", { repeat: true }), false)).toBeNull();
    expect(tabKey(key("KeyE"), true)).toBeNull();
  });
});

describe("the ring's keys", () => {
  test("chips add and remove keys, in one order, never none", () => {
    expect(toggleRingKey("ctrl", "shift")).toBe("ctrl+shift");
    expect(toggleRingKey("shift", "ctrl")).toBe("ctrl+shift");
    expect(toggleRingKey("ctrl+alt", "ctrl")).toBe("alt");
    expect(toggleRingKey("alt", "alt")).toBe("alt");
    expect(toggleRingKey("nonsense", "shift")).toBe("shift");
  });
});
