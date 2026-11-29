/**
 * The interface's words in Russian and English. The shell resolves «auto» and tells each page its
 * language (`app_view().lang`, `convert_formats().lang`); a page opened in a plain browser (`bun run dev`)
 * follows the browser. No «·» anywhere: commas.
 */
export type Lang = "ru" | "en";

const D = {
  // the window
  subtitle: ["конвертер", "converter"],
  lead: ["Картинки, видео, аудио, PDF и документы в нужный формат. Пачкой, без интернета.", "Pictures, video, audio, PDF and documents into the format you need. In a batch, offline."],
  tabConvert: ["КОНВЕРТЕР", "CONVERTER"],
  tabSettings: ["НАСТРОЙКИ", "SETTINGS"],
  minimize: ["Свернуть", "Minimise"],
  hideToTray: ["Свернуть в трей", "Hide to the tray"],
  quit: ["Выйти из LuxMorph", "Quit LuxMorph"],
  // the drop zone
  dropTitle: ["Перетащи файлы сюда или нажми, чтобы выбрать", "Drop files here or click to choose"],
  dropKinds: ["КАРТИНКИ  ВИДЕО  АУДИО  PDF  ДОКУМЕНТЫ", "PICTURES  VIDEO  AUDIO  PDF  DOCUMENTS"],
  dropRelease: ["Отпусти, чтобы добавить {0}", "Release to add {0}"],
  dropRing: ["В любом окне: тащи файлы с зажатым {0}, у курсора откроется круг форматов.", "In any window: drag files holding {0} and a ring of formats opens at the cursor."],
  dropSkipped: ["Не поддерживается: {0}", "Not supported: {0}"],
  // the list
  clear: ["Очистить", "Clear"],
  remove: ["Убрать", "Remove"],
  show: ["Показать", "Show"],
  retry: ["Повторить", "Retry"],
  error: ["Ошибка", "Error"],
  pagesIn: ["{0} в папке", "{0} in a folder"],
  // the panel
  format: ["ФОРМАТ", "FORMAT"],
  allFiles: ["ВСЕ ФАЙЛЫ", "ALL FILES"],
  onePdf: ["Один PDF", "One PDF"],
  onePdfLine: ["Склеится по порядку списка. ALT+↑↓ двигает файл.", "Joined in the order of the list. ALT+↑↓ moves a file."],
  noTargets: ["Общего формата нет", "No common format"],
  noFormatsYet: ["Добавь файлы, и здесь появятся форматы", "Add files to see the formats"],
  needFfmpeg: ["Нужен FFmpeg: картинки, видео и аудио конвертирует он.", "FFmpeg is needed: it converts pictures, video and audio."],
  setUpFfmpeg: ["Настроить", "Set up"],
  quality: ["КАЧЕСТВО", "QUALITY"],
  qualityLine: ["Чем выше, тем лучше и тем больше файл.", "Higher is better and bigger."],
  where: ["КУДА", "WHERE"],
  near: ["Рядом с исходником", "Next to the source"],
  toFolder: ["В папку", "To a folder"],
  noFolder: ["Папка не выбрана", "No folder chosen"],
  choose: ["Выбрать", "Choose"],
  change: ["Изменить", "Change"],
  open: ["Открыть", "Open"],
  convertN: ["Конвертировать {0}", "Convert {0}"],
  joinN: ["Склеить в один PDF", "Join into one PDF"],
  cancel: ["Отменить", "Cancel"],
  retryN: ["Повторить {0}", "Retry {0}"],
  openFolder: ["Открыть папку", "Open folder"],
  summary: ["Готово {0} из {1}", "Done {0} of {1}"],
  summaryErrors: ["{0}. Не вышло: {1}", "{0}. Failed: {1}"],
  working: ["Конвертация {0} из {1}", "Converting {0} of {1}"],
  via: ["через {0}", "via {0}"],
  // «Recent»
  recent: ["НЕДАВНО", "RECENT"],
  recentEmpty: ["Здесь появятся готовые файлы.", "Finished files appear here."],
  recentOpen: ["Открыть", "Open"],
  recentShow: ["Показать в папке", "Show in folder"],
  recentForget: ["Убрать из списка", "Remove from the list"],
  // the footer
  footConvert: ["КОНВЕРТИРОВАТЬ", "CONVERT"],
  footRetry: ["ПОВТОРИТЬ", "RETRY"],
  footRemove: ["УБРАТЬ", "REMOVE"],
  footPick: ["ВЫБРАТЬ ФАЙЛЫ", "CHOOSE FILES"],
  footHide: ["В ТРЕЙ", "TO THE TRAY"],
  footOrder: ["ПОРЯДОК", "ORDER"],
  footBack: ["НАЗАД", "BACK"],
  // the settings
  setTitle: ["настройки", "settings"],
  setLead: ["Работает в трее: окно открывается клавишей, из круга у курсора или по значку.", "Runs in the tray: the window opens with a key, from the ring or from the icon."],
  engines: ["ЧТО КОНВЕРТИРУЕТ", "WHAT CONVERTS"],
  ffFound: ["FFmpeg {0}", "FFmpeg {0}"],
  ffFoundLine: ["Картинки, видео и аудио.", "Pictures, video and audio."],
  ffMissing: ["FFmpeg не найден", "FFmpeg not found"],
  ffMissingLine: ["Без него не работают картинки, видео и аудио. PDF и документы работают.", "Without it pictures, video and audio do not work. PDF and documents do."],
  ffInstall: ["Установить через winget", "Install with winget"],
  ffInstallLine: ["Откроется окно winget, после установки вернись сюда.", "A winget window opens; come back here when it is done."],
  ffPick: ["Указать ffmpeg.exe", "Point to ffmpeg.exe"],
  ffCheck: ["Проверить снова", "Check again"],
  ffReset: ["Искать самому", "Find it myself"],
  ffNoWinget: ["Нет winget: скачай FFmpeg с ffmpeg.org и укажи ffmpeg.exe.", "No winget: get FFmpeg from ffmpeg.org and point to ffmpeg.exe."],
  pdfOk: ["PDFium", "PDFium"],
  pdfOkLine: ["Страницы PDF в картинки и «Один PDF». Встроен.", "PDF pages into pictures and «One PDF». Built in."],
  pdfFail: ["PDFium не загрузился", "PDFium did not load"],
  office: ["Microsoft Office", "Microsoft Office"],
  officeWord: ["документы в PDF, PDF в DOCX", "documents into PDF, PDF into DOCX"],
  officeExcel: ["таблицы в PDF", "sheets into PDF"],
  officePowerPoint: ["презентации в PDF", "slides into PDF"],
  officeLine: ["Конвертирует {0}.", "Converts {0}."],
  officeMissing: ["{0} не найден: {1} не конвертируются.", "{0} not found: {1} are not converted."],
  officeNone: ["Нет Word, Excel и PowerPoint: документы не конвертируются.", "No Word, Excel or PowerPoint: documents are not converted."],
  ring: ["КРУГ У КУРСОРА", "RING AT THE CURSOR"],
  ringOn: ["Держи клавишу и тащи файлы", "Hold the key and drag files"],
  ringLine: ["Тащишь файлы из Проводника, с рабочего стола или из браузера, жмёшь клавишу, бросаешь на формат.", "Drag files from Explorer, the desktop or a browser, press the key, drop on a format."],
  ringKeysLine: ["Можно выбрать несколько клавиш: держать их нужно вместе.", "Several keys can be chosen: hold them together."],
  ringFlip: ["TAB, колесо или правая кнопка переворачивают круг.", "TAB, the wheel or the right button turn the ring over."],
  keyOpen: ["КЛАВИША ОКНА", "WINDOW KEY"],
  keyNone: ["НЕ ЗАДАНА", "NOT SET"],
  keySet: ["Задать", "Set"],
  keyListen: ["Нажми сочетание", "Press the keys"],
  keyListenHint: ["ESC отмена, BACKSPACE убрать", "ESC cancel, BACKSPACE clear"],
  keyTaken: ["Занята другой программой", "Taken by another program"],
  keyNeedsModifier: ["Нужен Ctrl, Alt или Win", "Needs Ctrl, Alt or Win"],
  apps: ["ГДЕ РАБОТАЮТ КЛАВИШИ", "WHERE THE KEYS WORK"],
  appsLine: ["Круг и клавиша окна: во всех программах или только в части из них.", "The ring and the window key: in every program, or only in some."],
  appsAll: ["Везде", "Everywhere"],
  appsExcept: ["Везде, кроме", "Everywhere but"],
  appsOnly: ["Только в", "Only in"],
  appsExceptLine: ["В этих программах круг не откроется, а клавиша окна достанется самой программе.", "In these programs the ring does not open, and the window key goes to the program itself."],
  appsOnlyLine: ["Круг и клавиша окна работают только в этих программах.", "The ring and the window key work only in these programs."],
  appsEmpty: ["Список пуст: добавь программу.", "The list is empty: add a program."],
  appsAdd: ["Добавить из открытых", "Add from the open ones"],
  appsAddHide: ["Скрыть открытые", "Hide the open ones"],
  appsPick: ["Выбрать .exe", "Choose an .exe"],
  appsNoneOpen: ["Открытых программ не видно.", "No open programs to show."],
  appsRemove: ["Убрать", "Remove"],
  appsListed: ["в списке", "listed"],
  system: ["СИСТЕМА", "SYSTEM"],
  autostart: ["Запускать вместе с Windows", "Start with Windows"],
  language: ["Язык", "Language"],
  langAuto: ["Как в Windows", "System"],
  about: ["О ПРОГРАММЕ", "ABOUT"],
  aboutLine: ["Открытый код, лицензия MIT. FFmpeg не входит в LuxMorph и ставится отдельно.", "Open source, MIT licence. FFmpeg is not part of LuxMorph and is installed separately."],
  source: ["Исходный код", "Source code"],
  updVersion: ["Версия {0}", "Version {0}"],
  updCheck: ["Проверить обновления", "Check for updates"],
  updChecking: ["Проверка…", "Checking…"],
  updLatest: ["У тебя последняя версия.", "This is the latest version."],
  updAvailable: ["Доступна версия {0}.", "Version {0} is out."],
  updWhatsNew: ["Что нового", "What's new"],
  updInstall: ["Обновить", "Update"],
  updDownloading: ["Загрузка {0} %", "Downloading {0} %"],
  updVerify: ["Проверка файла…", "Checking the file…"],
  updRestart: ["Перезапуск…", "Restarting…"],
  updAuto: ["Проверять обновления", "Check for updates"],
  updLine: ["При открытии настроек спрашивает GitHub о новом выпуске, о тебе ничего не передаёт. Скачанный файл сверяется с контрольной суммой GitHub.", "When the settings open, asks GitHub for a new release; nothing about you is sent. A download is checked against GitHub's checksum."],
  licensesLine: ["PDFium (BSD-3), шрифты Geologica и IBM Plex Mono (OFL 1.1)", "PDFium (BSD-3), the Geologica and IBM Plex Mono fonts (OFL 1.1)"],
  licenses: ["Лицензии", "Licences"],
  licensesOpen: ["Открыть", "Open"],
  errorTitle: ["Не получилось", "Didn't work"],
  // the ring
  ringLooking: ["Проверка файлов", "Checking the files"],
  ringDrop: ["Брось на формат", "Drop on a format"],
  ringDropAll: ["брось на круг", "drop on the ring"],
  ringMore: ["ещё", "more"],
  ringFormats: ["форматы", "formats"],
  ringOther: ["другие действия", "other actions"],
  ringBusy: ["Конвертация ещё идёт", "Still converting"],
  ringJoin: ["склеится по порядку", "joined in order"],
  ringPerPage: ["{0}, по странице", "{0}, a page each"],
  ringNearOne: ["рядом с файлом", "next to the file"],
  ringNearMany: ["рядом с файлами", "next to the files"],
  ringInFolder: ["в папку {0}", "into {0}"],
  ringOpen: ["Открыть в LuxMorph", "Open in LuxMorph"],
  ringOf: ["{0} из {1}", "{0} of {1}"],
  ringAndMore: ["и ещё {0}", "and {0} more"],
  ringPartly: ["{0} не вышло: {1}", "{0} failed: {1}"],
  ringFailed: ["Не получилось", "Didn't work"],
  ringSilent: ["LuxMorph не отвечает", "LuxMorph does not answer"],
  ringSound: ["ЗВУК", "SOUND"],
} as const;

export type Key = keyof typeof D;

let lang: Lang = typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("ru") ? "ru" : "en";

export function setLang(code: string | undefined): void {
  lang = code === "ru" ? "ru" : "en";
  if (typeof document !== "undefined") document.documentElement.lang = lang;
}

export function getLang(): Lang {
  return lang;
}

/** The word for `key`; `{0}`, `{1}` are filled from `args`. */
export function t(key: Key, ...args: Array<string | number>): string {
  const pair = D[key];
  const text: string = lang === "ru" ? pair[0] : pair[1];
  return args.reduce<string>((s, a, i) => s.replace(`{${i}}`, String(a)), text);
}

/** Every key has both languages and no «·» (the test checks it). */
export function missing(): string[] {
  return Object.entries(D)
    .filter(([, v]) => !v[0] || !v[1] || v[0].includes("·") || v[1].includes("·"))
    .map(([k]) => k);
}

/** Russian plural: 1 файл, 2 файла, 5 файлов. */
export function plural(n: number, one: string, few: string, many: string): string {
  const a = n % 10;
  const b = n % 100;
  return a === 1 && b !== 11 ? one : a >= 2 && a <= 4 && (b < 12 || b > 14) ? few : many;
}

/** «3 файла» / «3 files». */
export function files(n: number): string {
  return lang === "ru" ? `${n} ${plural(n, "файл", "файла", "файлов")}` : `${n} ${n === 1 ? "file" : "files"}`;
}

/** «12 страниц» / «12 pages». */
export function pages(n: number): string {
  return lang === "ru" ? `${n} ${plural(n, "страница", "страницы", "страниц")}` : `${n} ${n === 1 ? "page" : "pages"}`;
}

export type KindCode = "image" | "gif" | "video" | "audio" | "pdf" | "doc" | "sheet" | "slides";
export const KINDS: KindCode[] = ["image", "gif", "video", "audio", "pdf", "doc", "sheet", "slides"];

/** The kind's name for a row of the panel: «Картинки», «Видео»… */
export function kindTitle(kind: KindCode): string {
  const ru: Record<KindCode, string> = { image: "Картинки", gif: "GIF", video: "Видео", audio: "Аудио", pdf: "PDF", doc: "Документы", sheet: "Таблицы", slides: "Презентации" };
  const en: Record<KindCode, string> = { image: "Pictures", gif: "GIF", video: "Video", audio: "Audio", pdf: "PDF", doc: "Documents", sheet: "Sheets", slides: "Slides" };
  return (lang === "ru" ? ru : en)[kind];
}

/** «3 картинки», «1 документ», «2 PDF» / «3 pictures»… */
export function kindCount(kind: KindCode, n: number): string {
  if (lang === "en") {
    const one: Record<KindCode, string> = { image: "picture", gif: "GIF", video: "video", audio: "audio file", pdf: "PDF", doc: "document", sheet: "sheet", slides: "presentation" };
    const word = one[kind];
    const same = n === 1 || kind === "gif" || kind === "pdf" || kind === "video";
    return `${n} ${same ? word : `${word}s`}`;
  }
  const forms: Record<KindCode, [string, string, string]> = {
    image: ["картинка", "картинки", "картинок"],
    gif: ["GIF", "GIF", "GIF"],
    video: ["видео", "видео", "видео"],
    audio: ["аудиофайл", "аудиофайла", "аудиофайлов"],
    pdf: ["PDF", "PDF", "PDF"],
    doc: ["документ", "документа", "документов"],
    sheet: ["таблица", "таблицы", "таблиц"],
    slides: ["презентация", "презентации", "презентаций"],
  };
  const [a, b, c] = forms[kind];
  return `${n} ${plural(n, a, b, c)}`;
}

/** «картинка и звук» for the ring's «no common format». */
export function kindWords(kinds: KindCode[]): string {
  const ru: Record<KindCode, string> = { image: "картинка", gif: "GIF", video: "видео", audio: "аудио", pdf: "PDF", doc: "документ", sheet: "таблица", slides: "презентация" };
  const en: Record<KindCode, string> = { image: "picture", gif: "GIF", video: "video", audio: "audio", pdf: "PDF", doc: "document", sheet: "sheet", slides: "slides" };
  const words = [...new Set(kinds.map((k) => (lang === "ru" ? ru : en)[k]))];
  if (words.length < 2) return words[0] ?? "";
  return `${words.slice(0, -1).join(", ")} ${lang === "ru" ? "и" : "and"} ${words[words.length - 1]}`;
}

/** «2,4 МБ» / «2.4 MB». */
export function size(bytes: number): string {
  const units = lang === "ru" ? ["Б", "КБ", "МБ", "ГБ"] : ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  const num = i === 0 || v >= 100 ? String(Math.round(v)) : v.toFixed(1);
  return `${lang === "ru" ? num.replace(".", ",") : num} ${units[i]}`;
}

/** «1:05», «1:02:03». */
export function duration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
}

/** «12 с» / «12 s». */
export function secs(n: number): string {
  return `${n} ${lang === "ru" ? "с" : "s"}`;
}

/** «14:32» today, «28.11» before. */
export function when(ms: number, now = Date.now()): string {
  const d = new Date(ms);
  const today = new Date(now);
  const same = d.getFullYear() === today.getFullYear() && d.getMonth() === today.getMonth() && d.getDate() === today.getDate();
  const two = (n: number): string => String(n).padStart(2, "0");
  return same ? `${two(d.getHours())}:${two(d.getMinutes())}` : `${two(d.getDate())}.${two(d.getMonth() + 1)}`;
}

/** A long name cut in the middle, the end kept: «IMG_2026…_очень.webp». */
export function midEllipsis(name: string, max: number): string {
  if (name.length <= max) return name;
  const tail = Math.max(6, Math.floor(max * 0.4));
  return `${name.slice(0, max - tail - 1)}…${name.slice(-tail)}`;
}

export const baseName = (p: string): string => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const dirName = (p: string): string => p.replace(/[\\/][^\\/]*$/, "");
export const extOf = (p: string): string => (/\.([a-z0-9]{1,6})$/i.exec(p)?.[1] ?? "").toUpperCase();
