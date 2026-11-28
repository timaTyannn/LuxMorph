# Fetches PDFium (the PDF engine of Chromium) for LuxMorph's PDF pages and "One PDF".
#
# The build embeds vendor\pdfium\bin\pdfium.dll.gz into LuxMorph.exe (src-tauri/build.rs); the exe writes it
# to %LOCALAPPDATA%\LuxMorph\pdfium-<version>.dll the first time a PDF is touched. The binary comes from
# bblanchon/pdfium-binaries (PDFium: BSD-3-Clause; its third-party parts are listed in
# vendor\pdfium\LICENSE and THIRD-PARTY-NOTICES.md). The version must match pdfium-render's
# `pdfium_8125` feature in src-tauri/Cargo.toml.
#
#   powershell -ExecutionPolicy Bypass -File scripts\fetch-pdfium.ps1

$ErrorActionPreference = "Stop"
$version = "8125"
$url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/$version/pdfium-win-x64.tgz"
$sha256 = "9A964261760CFF52570AABF038AB346D3A5034DD8B30D0D5FE8861235D356B8B"

$root = Split-Path $PSScriptRoot -Parent
$dest = Join-Path $root "vendor\pdfium"
$dll = Join-Path $dest "bin\pdfium.dll"
if ((Test-Path "$dll.gz") -and ((Get-Content (Join-Path $dest "VERSION.txt") -ErrorAction SilentlyContinue) -eq $version)) {
  Write-Host "PDFium $version is already in $dest"
  exit 0
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) "luxmorph-pdfium-$version"
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
$tgz = Join-Path $tmp "pdfium-win-x64.tgz"
Write-Host "downloading $url"
Invoke-WebRequest -Uri $url -OutFile $tgz -UseBasicParsing
$got = (Get-FileHash $tgz -Algorithm SHA256).Hash
if ($got -ne $sha256) { throw "pdfium-win-x64.tgz: SHA-256 $got, expected $sha256" }

Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dest | Out-Null
tar -xzf $tgz -C $dest
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $dll)) { throw "pdfium-win-x64.tgz did not unpack to $dll" }
# the exe carries it gzipped (7 MB -> 3.6 MB) and unpacks it once
$gz = "$dll.gz"
$in = [IO.File]::OpenRead($dll)
$out = [IO.File]::Create($gz)
$zip = New-Object IO.Compression.GZipStream($out, [IO.Compression.CompressionLevel]::Optimal)
$in.CopyTo($zip)
$zip.Dispose(); $out.Dispose(); $in.Dispose()
Set-Content -Path (Join-Path $dest "VERSION.txt") -Value $version -Encoding ascii
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "PDFium $version in $dest ($([math]::Round((Get-Item $dll).Length / 1MB, 1)) MB, gzipped $([math]::Round((Get-Item $gz).Length / 1MB, 1)) MB)"
