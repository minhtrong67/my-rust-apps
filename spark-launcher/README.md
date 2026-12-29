<p align="center"><img src="assets/logo.ico" width="96" alt="Spark"></p>
<h1 align="center">Spark</h1>
<p align="center">A fast native search launcher for Windows, written in pure Rust (egui). No webview, no Electron.<br>Open source under the MIT license.</p>
<p align="center"><a href="https://profound-melba-b00bfe.netlify.app"><b>Website</b></a> · <a href="https://github.com/minhtrong67/my-rust-apps/releases"><b>Download</b></a></p>

> **Note:** Releases are built locally and are **not code-signed**, so Windows SmartScreen will warn you. [Verify the checksum](#verify-your-download) or [build from source](#build-from-source).

## Screenshots
| | |
|---|---|
| ![Search](screenshots/img01.png) | ![General settings](screenshots/img02.png) |
| ![Appearance](screenshots/img03.png) | ![Tray menu](screenshots/img04.png) |

## Features
- Search Start Menu apps, plus files and folders on drives C and D
- Calculator, Google / YouTube / GitHub search, shell and system commands, process killer
- Recent items, system tray, start with Windows, start hidden
- System theme, Windows accent color, Acrylic/Mica, English and Vietnamese

## Requirements
Windows 10 or 11, 64-bit. Mica needs Windows 11.

## Install
1. Download `spark_<version>_x64-setup.exe` **only from this repository's Releases page**.
2. [Verify the checksum](#verify-your-download), then run the installer. No administrator rights needed.
3. To update, run the newer installer. It closes Spark, installs over the old version and keeps your settings.

## SmartScreen warning
Releases are built on the author's own computer and are **not signed with a code signing certificate**. Windows may show *"Windows protected your PC"*. If you have checked where the file came from and its checksum, click **More info → Run anyway**.

If **Smart App Control** is on (Windows 11), unsigned apps may be blocked with no option to continue. We do not recommend turning off Windows protection just to install an app.

## Verify your download

| File | SHA-256 |
|---|---|
| `spark_1.1.1_x64-setup.exe` | `866CCD48ED362C0F2E11AE5496E51860504D9634ADDCF8BC16AA4F339B0D2E45` |

Run this in PowerShell, in the folder containing the download:

```powershell
Get-FileHash .\spark_1.1.1_x64-setup.exe -Algorithm SHA256
```

The hash must match exactly. If it does not, do not run the file.

A matching hash shows the file is the one the author published. It does not prove the file was built from this source. For more assurance:
- Scan it with Windows Security or [VirusTotal](https://www.virustotal.com/).
- Read the code in `src/`, or build it yourself.

## What Spark does on your computer
| Area | Details |
|---|---|
| Network | Spark's own code sends and receives nothing: no telemetry, no auto-update. Web search only opens your browser. |
| Files | Reads file **names** and paths on C and D into an in-memory index; it does not index file contents. Skips Windows, Program Files, AppData, hidden/system files and build folders such as `node_modules` and `target`. |
| Storage | `%APPDATA%\Spark`: `prefs.txt` (settings), `history.txt` (recent items), `position.txt` (window position). |
| Registry | Writes `HKCU\...\Run\Spark` only if you enable start with Windows. The installer also adds its uninstall entry. |
| Privileges | Runs as a normal user. A UAC prompt appears when you press `Ctrl+Enter`. |
| External programs | `reg`, `tasklist`, `taskkill`, `shutdown`, `rundll32`, `cmd` and `explorer`, for the features you use. The installer uses `taskkill` to close Spark before updating. |

**Uninstall:** Windows Settings → Apps → Spark. The startup entry is removed; `%APPDATA%\Spark` is deleted only if you tick that option.

## Keyboard shortcuts
| Keys | Action |
|---|---|
| `Alt+Space` | Show or hide (configurable; another combination is tried if taken) |
| `↑` `↓` / `Enter` | Select / open |
| `Alt+1…9` | Open by number |
| `Ctrl+Enter` / `Shift+Enter` | Run as administrator / open containing folder |
| `Ctrl+Tab` / `Ctrl+,` / `Esc` | Autocomplete / settings / close |

## Search syntax
`folder: name` · `g` / `yt` / `gh query` · `> command` · `kill name` · `2*(3+4)` · `lock`, `sleep`, `restart`, `shutdown` · `reindex`

## Build from source
Requires [Rust](https://rustup.rs/) (MSVC toolchain) and Visual Studio C++ Build Tools.

```powershell
cargo build --release
```

Building the installer requires [cargo-packager](https://github.com/crabnebula-dev/cargo-packager), with the app folder inside a Cargo workspace (the configuration uses `../target`). From the workspace root:

```powershell
cargo packager --release -p spark   # output in target/packager/
```

Main dependencies: `eframe`, `tray-icon`, `window-vibrancy`, `memchr`, `windows-sys` (see `Cargo.toml`). `installer/installer.nsi` is adapted from the cargo-packager 0.11.8 template. While packaging, cargo-packager downloads NSIS plugins from Tauri's GitHub releases.

## Known limitations
- The index holds up to 800,000 items and covers drives C and D only. Type `reindex` to refresh it.
- Releases are not code-signed.

## Author and license
**minhtrong67** · AI support: **Claude Sonnet 5.6** · [MIT License](LICENSE)
