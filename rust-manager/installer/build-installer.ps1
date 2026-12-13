# Builds the release exe, a portable zip and the Setup installer into .\dist
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

# Static CRT: the exe runs on a clean Windows without the VC++ Redistributable.
# A separate target folder avoids rebuilding other projects in a shared workspace.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) "target"
cargo build --release
$target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$release = Join-Path $target "release"

New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive -Force -Path (Join-Path $release "rust-manager.exe") -DestinationPath "dist\RustManager-portable.zip"

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $iscc) { throw "Inno Setup not found. Run: winget install JRSoftware.InnoSetup" }
& $iscc "/DBuildDir=$release" "installer\rust-manager.iss"
Write-Host "Done. See the dist folder."
