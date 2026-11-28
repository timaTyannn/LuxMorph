# Builds the release exe into release\LuxMorph-<version>-windows-x64.exe (and, with -Installer, the NSIS
# installer next to it).
#
# Rust keeps source paths in a binary (panic messages, debug info). The paths of this machine (the user
# folder, the Cargo and rustup homes, the project folder) are rewritten to neutral names here, and the
# finished exe is searched for the user folder's path: the build fails if it is still there.
# PDFium is fetched first if it is not here yet (scripts\fetch-pdfium.ps1, pinned version and SHA-256).
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 [-Installer]
#
# -Installer also makes an NSIS installer (Tauri downloads the NSIS tools the first time).

param([switch]$Installer)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

& powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "fetch-pdfium.ps1")
if ($LASTEXITCODE -ne 0) { throw "PDFium was not fetched" }

$userDir = [Environment]::GetFolderPath("UserProfile")
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $userDir ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $userDir ".rustup" }

# the last matching prefix wins, so the general one goes first
$flags = @(
  "--remap-path-prefix=$userDir=~",
  "--remap-path-prefix=$cargoHome=cargo",
  "--remap-path-prefix=$rustupHome=rustup",
  "--remap-path-prefix=$root=luxmorph",
  # the PDB's name only, not its full path
  "-Clink-arg=/PDBALTPATH:%_PDB%"
)
# one flag per field: paths with spaces stay whole
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue

if (-not (Test-Path node_modules)) { bun install --frozen-lockfile }
if ($Installer) { bun run tauri build } else { bun run tauri build --no-bundle }
if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
New-Item -ItemType Directory -Force release | Out-Null
$out = Join-Path release "LuxMorph-$version-windows-x64.exe"
Copy-Item src-tauri\target\release\LuxMorph.exe $out -Force
if ($Installer) {
  Get-ChildItem src-tauri\target\release\bundle\nsis\*.exe | Copy-Item -Destination release -Force
}

# no path of this machine inside (the exe, and the installer when there is one)
$check = @($out)
if ($Installer) { $check += (Get-ChildItem release\*setup*.exe | ForEach-Object { $_.FullName }) }
foreach ($file in $check) {
  $bytes = [IO.File]::ReadAllBytes((Resolve-Path $file))
  $ascii = [Text.Encoding]::ASCII.GetString($bytes)
  $wide = [Text.Encoding]::Unicode.GetString($bytes)
  foreach ($needle in @($userDir, $userDir.Replace("\", "/"), $userDir.Replace("\", "\\"))) {
    if ($ascii.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $wide.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
      throw "$file still contains the user folder path ($needle)"
    }
  }
}

# GitHub shows each release file's SHA-256 itself; the hash is only printed here
$hash = (Get-FileHash $out -Algorithm SHA256).Hash
Write-Host "built $out ($([math]::Round((Get-Item $out).Length / 1MB, 1)) MB), sha256 $hash"
