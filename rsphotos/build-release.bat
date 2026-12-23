@echo off
rem Builds rsphotos inside the workspace; output goes to the workspace root target folder.
cargo build --profile viewer -p rsphotos --manifest-path "%~dp0Cargo.toml" || exit /b 1
echo.
echo Done: %~dp0..\target\viewer\rsphotos.exe
