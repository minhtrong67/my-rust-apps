# ClipX

A fast, lightweight clipboard manager for Windows that replaces the built-in **Win + V** panel. Written in Rust on the raw Win32 API: no Electron, no WebView, no account, no network access.

**[Website](https://merry-granita-7e19d3.netlify.app/)** · **[Download the latest installer](https://github.com/minhtrong67/my-rust-apps/releases)**

| History | Emoji |
|---|---|
| ![History](screenshots/img01.png) | ![Emoji](screenshots/img02.png) |
| **Settings** | **Tray menu** |
| ![Settings](screenshots/img03.png) | ![Tray menu](screenshots/img04.png) |

## Features
- Text, image and file history that survives restarts (200 / 1000 / 5000 / unlimited items)
- Pinned items, tabs (All, Pinned, Text, Emoji, Images, Files)
- Instant search, ignores Vietnamese diacritics
- Color emoji picker with search (English names and a few Vietnamese keywords)
- Dark / light / system theme, accent color (including your Windows accent)
- Adjustable width, height, scale and text size
- English and Vietnamese interface
- Skips content that password managers mark as excluded from clipboard monitoring

## Install
Run `clipx_<version>_x64-setup.exe`. It installs for the current user only and needs no administrator rights. Turn on **Settings → Start with Windows** to keep recording after a reboot.

## Checksum
| File | SHA-256 |
|---|---|
| `clipx_0.1.0_x64-setup.exe` | `1ABEFA14C08ED3772093071C057C62684F427E0F678134DB8B9AB0E5D323EF5E` |

```powershell
(Get-FileHash .\clipx_0.1.0_x64-setup.exe -Algorithm SHA256).Hash -eq "1ABEFA14C08ED3772093071C057C62684F427E0F678134DB8B9AB0E5D323EF5E"
```
`True` means your download is identical to the published file. `False` means do not run it.

## Windows SmartScreen warning
ClipX is **not code signed** (certificates are paid), and releases are built on the author's own machine, not by CI. Windows will therefore show *"Windows protected your PC"*. To continue: **More info → Run anyway**.

You do not have to take our word for it:
1. **Read the source.** Everything is in this folder.
2. **Check the file hash** against the [checksum](#checksum) above. A matching hash shows the file is the one that was published; it does not prove how it was built.
3. **Scan it** with your antivirus or [VirusTotal](https://www.virustotal.com).
4. **Build it yourself** (below) and use your own binary.

## What ClipX does on your PC
| Behaviour | Why | Source |
|---|---|---|
| Low-level keyboard hook | Intercepts **Win + V** only; other keys are passed through and nothing is logged | `hook` in `src/main.rs` |
| Listens for clipboard changes | Builds the history | `read` in `src/main.rs` |
| Sends Ctrl + V | Pastes the item you pick | `send` in `src/main.rs` |
| Writes `HKCU\...\Run` | Only when you enable Start with Windows | `autostart` in `src/main.rs` |
| Network | None. Links open in your browser only when you click them | |

Antivirus tools may be cautious about clipboard and keyboard-hook programs; that is why the points above are spelled out.

## Your data
Stored in `%APPDATA%`: `clipx.bin` (history), `clipx-img\` (images), `clipx.cfg` (settings), `clipx-crash.log` (errors, no clipboard content).
**History is not encrypted.** Delete sensitive items, or pause recording from the tray menu. Uninstalling keeps these files; delete them yourself for a clean removal, and turn off Start with Windows before uninstalling.

## Shortcuts
| Key | Action |
|---|---|
| Win + V | Open / close |
| Enter, click | Paste |
| Ctrl + 1…9 | Quick paste |
| Ctrl + C | Copy without pasting |
| Ctrl + U / L / T | Paste as UPPERCASE / lowercase / trimmed |
| Ctrl + P, right click | Pin / unpin |
| Delete, middle click | Remove |
| Ctrl + Delete / Ctrl + Shift + Delete | Clear (keep pinned) / clear all |
| Ctrl + O | Open link |
| Tab, ← → | Switch tab |
| Ctrl + A | Select the search text |

To paste into an app running as administrator, ClipX must run as administrator too.

## Build from source
Requires Windows 10/11, Rust (MSVC toolchain) and the Windows SDK. This crate is part of a Cargo workspace; from the workspace root:
```powershell
cargo build --release -p clipx
cargo install cargo-packager --locked   # once
cargo packager --release -p clipx
```

## License
[MIT](LICENSE) © [minhtrong67](https://github.com/minhtrong67)
