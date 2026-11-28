# Third-party notices

LuxMorph itself is under the [MIT License](LICENSE). `LuxMorph.exe` also carries the works below; their
full licence texts are inside the exe (Settings → Licences writes them to a text file and opens it).

## PDFium

The PDF engine of Chromium, built by [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
(release `chromium/8125`, `pdfium-win-x64.tgz`, fetched by `scripts/fetch-pdfium.ps1` and checked by
SHA-256). The exe carries `pdfium.dll` gzipped and unpacks it to `%LOCALAPPDATA%\LuxMorph`.

- PDFium: BSD-3-Clause (Copyright 2014 The PDFium Authors) with parts under the Apache License 2.0.
- pdfium-binaries' build scripts: MIT (Copyright 2014-2025 Benoit Blanchon).
- Libraries inside PDFium: Abseil (Apache-2.0), AGG 2.3, dragonbox (Apache-2.0 with LLVM exception /
  Boost), fast_float, FreeType (FreeType License), HarfBuzz (Old MIT), Highway (Apache-2.0), ICU
  (Unicode License), Little CMS (MIT), libjpeg-turbo (IJG / BSD-3-Clause / zlib), OpenJPEG
  (BSD-2-Clause), libpng (libpng License), LLVM libc (Apache-2.0 with LLVM exception), simdutf, zlib
  (zlib License).

## Rust crates

Built into the exe from [crates.io](https://crates.io): Tauri and its plugins (MIT / Apache-2.0),
pdfium-render (MIT / Apache-2.0), image (MIT / Apache-2.0), flate2 (MIT / Apache-2.0), windows and
windows-core (MIT / Apache-2.0), serde, serde_json and log (MIT / Apache-2.0), and their dependencies
(`src-tauri/Cargo.lock` lists every one).

## JavaScript packages

React and React DOM (MIT), @tauri-apps/api (MIT / Apache-2.0); built with Vite, Tailwind CSS and
TypeScript (MIT / Apache-2.0), which are not shipped.

## Fonts

- [Geologica](https://github.com/googlefonts/geologica), SIL Open Font License 1.1
  (`src/assets/fonts/OFL-Geologica.txt`).
- [IBM Plex Mono](https://github.com/IBM/plex), SIL Open Font License 1.1
  (`src/assets/fonts/OFL-IBMPlexMono.txt`).

## Not included

LuxMorph carries no FFmpeg and no Microsoft Office: it uses the ones installed on the computer.
