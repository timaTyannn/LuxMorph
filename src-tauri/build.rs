use std::path::Path;

/// The app's own commands. Declaring them makes tauri-build generate `allow-<command>` permissions, so
/// each command is reachable only from the windows whose capability grants it (capabilities/*.json).
const COMMANDS: &[&str] = &[
    "app_view",
    "app_quit",
    "settings_set",
    "settings_pick_folder",
    "settings_keys_pause",
    "ffmpeg_check",
    "ffmpeg_install",
    "ffmpeg_pick",
    "files_pick",
    "files_take",
    "file_info",
    "convert_formats",
    "convert_run",
    "convert_cancel",
    "recent_list",
    "recent_forget",
    "reveal_path",
    "open_path",
    "licenses_open",
    "apps_running",
    "apps_pick",
    "update_check",
    "update_install",
    "ring_state",
    "ring_region",
    "ring_log",
    "ring_open",
];

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let pdfium = root.join("vendor/pdfium");
    let gz = pdfium.join("bin/pdfium.dll.gz");
    if !gz.is_file() {
        panic!("\n\nPDFium is not here yet: run\n    powershell -ExecutionPolicy Bypass -File scripts\\fetch-pdfium.ps1\n(it downloads PDFium 8125 for Windows x64 into vendor\\pdfium)\n\n");
    }
    println!("cargo:rerun-if-changed={}", gz.display());
    third_party(&root, &pdfium);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS))).expect("failed to run tauri-build");
}

/// One text with every licence LuxMorph.exe carries: PDFium and its parts, the two fonts.
fn third_party(root: &Path, pdfium: &Path) {
    let mut text = String::from(
        "LuxMorph carries these third-party works. LuxMorph itself is MIT-licensed (see LICENSE).\n\
         LuxMorph carries no FFmpeg: it uses the FFmpeg installed on the computer.\n\n",
    );
    let mut add = |title: &str, file: &Path| {
        if let Ok(body) = std::fs::read_to_string(file) {
            text.push_str(&format!("{}\n{title}\n{}\n\n{}\n\n", "=".repeat(78), "=".repeat(78), body.trim()));
        }
        println!("cargo:rerun-if-changed={}", file.display());
    };
    add("PDFium binaries (bblanchon/pdfium-binaries, chromium/8125)", &pdfium.join("LICENSE"));
    let mut parts: Vec<_> = std::fs::read_dir(pdfium.join("licenses")).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    parts.sort();
    for p in parts {
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        add(&format!("PDFium part: {name}"), &p);
    }
    let fonts = root.join("src/assets/fonts");
    add("Geologica (SIL Open Font License 1.1)", &fonts.join("OFL-Geologica.txt"));
    add("IBM Plex Mono (SIL Open Font License 1.1)", &fonts.join("OFL-IBMPlexMono.txt"));
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("third-party.txt");
    std::fs::write(out, text).expect("write third-party.txt");
}
