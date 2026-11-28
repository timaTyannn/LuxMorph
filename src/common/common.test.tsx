/**
 * Tests of the pages' logic and shared components (`bun test`; `bun test --coverage` for coverage).
 * No browser: React components are rendered to markup on the server side.
 */
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { duration, extOf, baseName, dirName, files, getLang, kindCount, kindTitle, kindWords, KINDS, midEllipsis, missing, pages, plural, secs, setLang, size, t, when } from "./i18n.ts";
import { chip, keyName, record, type KeyLike } from "./keys.ts";
import { ICONS, iconBox } from "./icons.ts";
import { Icon, Kc, KeyButton, Logo } from "./ui.tsx";

const press = (code: string, mods: Partial<KeyLike> = {}): KeyLike => ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

describe("the words", () => {
  test("every key has both languages and no middle dot", () => {
    expect(missing()).toEqual([]);
  });
  test("the program never speaks of itself as «I» (only Lux does)", () => {
    const src = readFileSync(new URL("./i18n.ts", import.meta.url), "utf-8");
    // the dictionary's strings, then «я» as a word (JS's \b knows no Cyrillic) and «I» as a word
    const strings = src.match(/"[^"\n]*"/g) ?? [];
    const russian = /(?<![а-яё])(?:я|умею|покажу|добавлю|склею|конвертирую|смотрю)(?![а-яё])/i;
    const english = /\bI\b|\bI'll\b|\bmy\b/;
    expect(strings.filter((x) => russian.test(x) || english.test(x))).toEqual([]);
  });
  test("the language switches and fills the gaps", () => {
    setLang("ru");
    expect(getLang()).toBe("ru");
    expect(t("convertN", files(3))).toBe("Конвертировать 3 файла");
    expect(t("summary", 2, 3)).toBe("Готово 2 из 3");
    setLang("en");
    expect(t("convertN", files(1))).toBe("Convert 1 file");
    setLang("de");
    expect(getLang()).toBe("en");
  });
  test("Russian plurals", () => {
    expect([1, 2, 5, 11, 12, 21, 22, 25, 111].map((n) => plural(n, "файл", "файла", "файлов"))).toEqual(["файл", "файла", "файлов", "файлов", "файлов", "файл", "файла", "файлов", "файлов"]);
    setLang("ru");
    expect([pages(1), pages(3), pages(12)]).toEqual(["1 страница", "3 страницы", "12 страниц"]);
    expect([kindCount("image", 3), kindCount("doc", 1), kindCount("pdf", 2), kindCount("audio", 5)]).toEqual(["3 картинки", "1 документ", "2 PDF", "5 аудиофайлов"]);
    expect(kindWords(["image", "audio"])).toBe("картинка и аудио");
    expect(kindWords(["image", "video", "audio"])).toBe("картинка, видео и аудио");
    expect(kindWords(["doc"])).toBe("документ");
    setLang("en");
    expect([kindCount("image", 3), kindCount("video", 2), kindCount("image", 1)]).toEqual(["3 pictures", "2 video", "1 picture"]);
    expect(kindWords(["image", "audio"])).toBe("picture and audio");
  });
  test("every kind has a title in both languages", () => {
    for (const lang of ["ru", "en"]) {
      setLang(lang);
      for (const k of KINDS) expect(kindTitle(k).length).toBeGreaterThan(1);
    }
  });
  test("sizes, lengths, times", () => {
    setLang("ru");
    expect([size(512), size(2_516_582), size(150 * 1024 * 1024)]).toEqual(["512 Б", "2,4 МБ", "150 МБ"]);
    expect(secs(12)).toBe("12 с");
    setLang("en");
    expect(size(2_516_582)).toBe("2.4 MB");
    expect([duration(65), duration(3723), duration(0.4)]).toEqual(["1:05", "1:02:03", "0:00"]);
    const noon = new Date(2026, 10, 28, 12, 0).getTime();
    expect(when(new Date(2026, 10, 28, 9, 5).getTime(), noon)).toBe("09:05");
    expect(when(new Date(2026, 10, 27, 23, 59).getTime(), noon)).toBe("27.11");
  });
  test("names and paths", () => {
    expect(midEllipsis("short.png", 26)).toBe("short.png");
    const cut = midEllipsis("IMG_20261128_143255_very_long_name.webp", 26);
    expect(cut.length).toBe(26);
    expect(cut.endsWith("e.webp")).toBe(true);
    expect([baseName("C:\\a\\b\\photo.HEIC"), dirName("C:\\a\\b\\photo.HEIC"), extOf("C:\\a\\photo.heic"), extOf("noext")]).toEqual(["photo.HEIC", "C:\\a\\b", "HEIC", ""]);
  });
});

describe("recording the window's key", () => {
  test("combinations", () => {
    expect(record(press("KeyM", { ctrlKey: true, altKey: true }))).toEqual({ kind: "ok", label: "Ctrl+Alt+M" });
    expect(record(press("KeyA"))).toEqual({ kind: "needs-modifier" });
    expect(record(press("ControlLeft", { ctrlKey: true }))).toEqual({ kind: "wait" });
    expect(record(press("F9"))).toEqual({ kind: "ok", label: "F9" });
    expect(keyName("F25")).toBeNull();
  });
  test("chips", () => {
    expect(chip("Ctrl+Alt+M")).toBe("CTRL+ALT+M");
    expect(chip("Super+PrintScreen")).toBe("WIN+PRTSC");
  });
});

describe("icons and keys", () => {
  test("every icon has a path and a box with its line", () => {
    for (const [name, i] of Object.entries(ICONS)) {
      expect(i.d.length).toBeGreaterThan(5);
      const box = iconBox(name)!;
      expect(box.w).toBeCloseTo(i.w + (i.sw ?? 1.4));
    }
    expect(iconBox("nope")).toBeNull();
    for (const k of KINDS) expect(ICONS[k]).toBeDefined();
  });
  test("components render", () => {
    expect(renderToStaticMarkup(<Icon name="pdf" />)).toContain("<path");
    expect(renderToStaticMarkup(<Icon name="nope" />)).toBe("");
    expect(renderToStaticMarkup(<Icon name="doc" scale={2} />)).toContain('width="34.8"');
    const logo = renderToStaticMarkup(<Logo />);
    expect(logo.match(/<path/g)?.length).toBe(7);
    expect(logo).toContain("#e09d69");
    expect(renderToStaticMarkup(<Kc label="↑" />)).toContain('aria-label="up"');
    expect(renderToStaticMarkup(<Kc label="ENTER" variant="ink" />)).toContain("kc ink");
    expect(renderToStaticMarkup(<KeyButton keys={["CTRL+O"]} label="choose" />)).toContain("CTRL+O");
  });
});
