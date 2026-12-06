# LuxMorph

A file converter for Windows. Pictures, video, sound, PDF and Office documents into the format you need,
in a batch, offline. Drop files on its window, or drag them anywhere with `Ctrl` held: a ring of formats
opens right at the cursor, and you drop the files on the one you want. LuxMorph has no account, no upload
and no telemetry. It goes online for two things only: asking GitHub for a new version of LuxMorph (see
[Updates](#updates), can be turned off), and «Install with winget», if you press it, which runs winget
to download FFmpeg.

<p align="center">
  <img src="docs/screenshots/en/window.png" width="880" alt="The LuxMorph window: five files, a row of formats for each kind, quality and where the results go">
</p>
<p align="center">
  <img src="docs/screenshots/en/ring.png" width="300" alt="The ring of formats at the cursor while dragging an MKV, MP4 under the cursor">
  <img src="docs/screenshots/en/converting.png" width="560" alt="A batch converting, each file with its progress">
</p>

The current version is **0.2.0**: LuxMorph now checks GitHub for a new version and updates itself from
«Settings → About» (see [Updates](#updates)). Download it from [Releases](../../releases/latest).

[Русская версия](README.ru.md)

## What it does

- **The ring at the cursor.** Drag files from Explorer, the desktop or a browser and hold `Ctrl` (it can
  come during the drag). A ring of the formats every file can become opens around the cursor; drop on one
  and the ring shrinks into a small circle of progress, then a tick with the result's name. A click on it
  shows the file in Explorer. `Tab`, the wheel or the right button turn the ring over to «Open in
  LuxMorph». Release the key before you reach the ring, or drop in its centre, and nothing happens.
- **The window.** Drop files or press `Ctrl+O`. Each kind gets its row of formats, there is a quality
  slider for lossy formats, and the results go next to the sources or into a folder you choose. The list
  shows a small picture, the size, the picture size or the length, and the progress of each file.
- **Pictures:** PNG, JPG, WebP, AVIF, ICO, BMP and PDF, from HEIC, WebP, AVIF, TIFF, PNG, JPEG and more.
  Transparency becomes white in JPEG.
- **Video:** MP4, WebM, GIF, MOV, and the sound alone as MP3, WAV or M4A. MKV into MP4 copies the picture
  as it is when MP4 can hold it: seconds instead of minutes, and no loss.
- **Audio:** MP3, WAV, OGG, FLAC, M4A, Opus.
- **PDF:** pages into PNG or JPG (a folder «name (PNG)» for several pages), into DOCX through Word, and
  «One PDF»: PDFs and pictures joined in the order of the list (`Alt+↑↓` moves a file).
- **Documents:** Word, Excel and PowerPoint files into PDF, DOC / RTF / ODT into DOCX, through the
  Microsoft Office on your computer. LuxMorph starts a hidden instance of its own and never closes an
  Office window you have open.
- **Recent:** the last results, a click shows them in Explorer.
- **Programs:** the ring and the window key work everywhere, everywhere but the programs you list, or
  only in them. In a program left out the ring does not open and the key goes to the program itself.
- **Updates:** «Check for updates» in the settings; a newer release is downloaded, checked against
  GitHub's SHA-256 and put in place of the running copy.
- **Tray and a global key** (`Ctrl+Alt+M`) for the window. **Russian and English** interface.

A name is never overwritten: `photo.jpg` becomes `photo (2).jpg` when it is taken.

## FFmpeg

Pictures, video and sound are converted by [FFmpeg](https://ffmpeg.org), which LuxMorph does **not**
include (FFmpeg's builds are GPL or LGPL; LuxMorph stays MIT and small). LuxMorph uses the FFmpeg on
your computer: in `PATH`, installed by winget, Scoop or Chocolatey, next to `LuxMorph.exe`, or a
`ffmpeg.exe` you point to in the settings. Without it, the settings offer «Install with winget», which
opens a console running

```powershell
winget install --id Gyan.FFmpeg -e --source winget
```

PDF and documents work without FFmpeg (except HEIC, AVIF, WebP or TIFF pictures going into a PDF).
If an FFmpeg lacks an encoder (an LGPL build without x264 or LAME, say), the formats it cannot make
are simply not offered; MP4 then uses Windows' own H.264 encoder when there is one.

## Updates

«Settings → About» shows the version and «Check for updates». When the settings open, LuxMorph asks
GitHub for its latest release (`api.github.com`, nothing about you is sent; «Check for updates» turns
this off). If there is a newer one, «Update» downloads its portable exe next to the running one, checks
it against the SHA-256 GitHub gives for the file (no match, nothing is replaced), puts it in place of
the running exe and starts it. The installed copy's entry in *Settings → Apps* gets the new version.

## Install

The [Releases](../../releases) page has two files, pick one:

- `LuxMorph_<version>_x64-setup.exe`, the installer: no administrator rights, a Start menu shortcut,
  removal from *Settings → Apps*. Removing it also drops «Start with Windows», and with «Delete the
  application data» ticked, the settings, the recent list and the logs.
- `LuxMorph-<version>-windows-x64.exe`, one portable file: put it anywhere and run it.

On start the window opens and LuxMorph appears in the tray; closing the window keeps it in the tray.
Windows SmartScreen may warn about an unknown publisher, because the files are not code-signed: choose
«More info», then «Run anyway».

Requirements: Windows 10 version 2004 or later, or Windows 11, with the WebView2 runtime (built into
Windows 11). Microsoft Office only for documents.

## Keys

| Where | Key | What |
|---|---|---|
| anywhere | drag files + `Ctrl` | the ring of formats (in the settings `Alt`, `Shift` or a combination, held together) |
| the ring | `Tab`, wheel, right button | turn it over |
| the ring | `Esc` | close it |
| anywhere | `Ctrl+Alt+M` | open the window (changeable in the settings) |
| the window | `Q` `E` | the converter, the settings |
| the window | `Ctrl+O` | choose files |
| the window | `Enter` | convert |
| the window | `↑` `↓`, `Del` | pick a file, remove it |
| the window | `Alt+↑` `Alt+↓` | move a file (the order of «One PDF») |
| the window | `Esc` | hide to the tray (from the settings: back) |

## Settings

<p align="center">
  <img src="docs/screenshots/en/settings.png" width="880" alt="The settings: FFmpeg, PDFium and Office found, where the keys work, the ring's keys, the window key, updates">
</p>

The settings tab shows what LuxMorph converts with (FFmpeg and its path, PDFium, the Office programs it
found), where the keys work, the ring and its keys, the window's key, starting with Windows, the
language, the version and updates. They are kept in `%APPDATA%\LuxMorph\settings.json`, the recent
list in `%APPDATA%\LuxMorph\recent.json`, the log in `%APPDATA%\LuxMorph\logs`. PDFium is unpacked once
to `%LOCALAPPDATA%\LuxMorph`.

## Build from source

You need [Rust](https://rustup.rs) 1.90 or later with the MSVC toolchain (Visual Studio Build Tools,
«Desktop development with C++») and [Bun](https://bun.sh) 1.2 or later. The pages are React with
Tailwind CSS (the ring is plain TypeScript), built by Vite; the shell is Tauri 2 in Rust.

PDFium is not in the repository. Fetch it once (a pinned build of
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries), checked by SHA-256):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fetch-pdfium.ps1
```

Then:

```powershell
bun install
bun run tauri dev
```

The pages alone run in a browser too, with stand-ins for the shell: `bun run dev`, then
`http://127.0.0.1:1431/` (the window) or `/ring.html?files=3&kind=video` (the ring; the mouse plays the
drag, `Tab` turns it over; `kind` is `image`, `video`, `audio`, `doc` or `mixed`, add `&busy=1`,
`&fail=one` or `&hover=0`). The window takes `?files=1` (a batch in the list), `&run=1` (it converts),
`?tab=settings`, `&apps=except` and `&update=1` (a newer version to offer). `&fonts=open` keeps to the
bundled fonts and `&still=1` turns transitions off: the pictures here are made that way, in headless
Edge.

The release exe (and with `-Installer` the NSIS installer):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Installer
```

It lands in `release\`. The script rewrites the build machine's paths out of the binary and checks that
none are left.

Checks:

```powershell
bun test
bun run typecheck
cd src-tauri
cargo test
cargo test -- --ignored
```

`bun test` checks the pages' logic without a browser: the words in both languages, the list and its
jobs, the ring's geometry, key recording, icons. `cargo test` drives the shell on tauri's mock runtime,
with no window: the table of formats, FFmpeg's arguments and the copy of MKV into MP4, a real conversion
when FFmpeg is installed, PDFium both ways (pictures into one PDF and its pages back), whole batches on
the job thread, «Recent», the settings file, the global key, the updater offline (versions, the release's
exe and digest, SHA-256, the swap of the exe) and that every command is granted to a window.
`cargo test -- --ignored` also converts an RTF with Word, when Word is installed, and asks GitHub for the
latest release and downloads its exe into a temp folder, checking the digest (network).

## How it is put together

| Path | What |
|---|---|
| `src-tauri/src/main.rs` | the app: tray, window, commands |
| `src-tauri/src/formats.rs` | what can become what, and what this PC can make |
| `src-tauri/src/convert.rs` | batches on their own thread, progress, cancel, «Recent» |
| `src-tauri/src/ffmpeg.rs` | finding FFmpeg, its encoders, the arguments, running it |
| `src-tauri/src/pdf.rs` | PDFium: pages into pictures, «One PDF» |
| `src-tauri/src/office.rs` | Word, Excel, PowerPoint by COM automation |
| `src-tauri/src/ring.rs` | the ring's window, the mouse and keyboard hooks, its OLE drop target |
| `src-tauri/src/files.rs` | file details and small pictures for the list |
| `src-tauri/src/apps.rs` | where the keys work: the program in front, the program a drag starts in |
| `src-tauri/src/update.rs` | updates from GitHub: the latest release, the download, its SHA-256, the swap |
| `src/main/` | the window (React) |
| `src/ring/` | the ring (plain TypeScript and SVG) |
| `src/common/` | words in both languages, the Tailwind theme, icons, keys |

The ring's window is made once and never hidden for real: it is «parked» with an empty window region,
so WebView2 keeps it awake and it appears at once. It never takes the focus (Explorer's drag would
break). While a drag is on, a plain window of LuxMorph's own stands over the ring, invisible (layered at
alpha 1 of 255), and takes the drop: under the ring is WebView2's render window, which lives in
WebView2's process, and Windows would hand it the files instead. Right after the ring shows, the cursor
is nudged a pixel aside and, 30 ms later, back, so OLE looks under it at once.

## Credits

- The ring follows the behaviour of [Filee](https://github.com/KnifeLemon/Filee) (MIT); the code is
  LuxMorph's own.
- LuxMorph grew out of Lux, a personal assistant, and keeps its look; its siblings are
  [LuxShot](https://github.com/timaTyannn/LuxShot) (screenshots) and
  [LuxCast](https://github.com/timaTyannn/LuxCast) (screen recording).
- [PDFium](https://pdfium.googlesource.com/pdfium/) through
  [pdfium-render](https://github.com/ajrcarey/pdfium-render) and
  [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries); see
  [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
- Fonts: [Geologica](https://github.com/googlefonts/geologica) and [IBM Plex Mono](https://github.com/IBM/plex),
  both under the SIL Open Font License 1.1 (`src/assets/fonts`). Where Windows has Lux's own YFF Zusker
  and Disket Mono installed, LuxMorph takes those instead; they are not part of it.

## License

[MIT](LICENSE). PDFium and the fonts keep their own licences ([THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md));
the exe carries their texts (Settings → Licences).
