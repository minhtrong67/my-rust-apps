# Builds the setup.exe into ..\dist (run: powershell -ExecutionPolicy Bypass -File build.ps1)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot)
cargo packager --release -p context-menu
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Get-ChildItem dist -Filter *setup*.exe | Select-Object FullName, Length
