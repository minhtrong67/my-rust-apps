<div align="center">

<img src="assets/icon.png" width="112" alt="Context Menu Manager logo">

# Context Menu Manager

**Take back your right-click menu.** Show or hide the entries that third-party apps add to Windows.

![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)
![GPUI](https://img.shields.io/badge/GPUI-084C99?style=for-the-badge&logo=zedindustries&logoColor=white)
![Windows](https://img.shields.io/badge/Windows_10_|_11-0078D4?style=for-the-badge&logo=windows11&logoColor=white)
![License](https://img.shields.io/badge/Open_Source-MIT-2EA44F?style=for-the-badge&logo=opensourceinitiative&logoColor=white)

[🌐 Website](https://sparkling-zuccutto-ba4355.netlify.app) · [⬇️ Download](https://github.com/minhtrong67/my-rust-apps/releases) · [💻 Source](https://github.com/minhtrong67/my-rust-apps)

</div>

---

## 📑 Contents

[Screenshots](#-screenshots) · [Features](#-features) · [Installation](#-installation) · [Usage](#-usage) · [How it works](#-how-it-works) · [Build](#-build-from-source) · [Troubleshooting](#-troubleshooting) · [Contributing](#-contributing)

## 📸 Screenshots

| | |
|:---:|:---:|
| ![Screenshot 1](screenshots/img01.png) | ![Screenshot 2](screenshots/img02.png) |
| ![Screenshot 3](screenshots/img03.png) | ![Screenshot 4](screenshots/img04.png) |

## ✨ Features

| Feature | Description |
|---|---|
| 🔀 **One-click toggle** | Turn commands, shell extensions and *New* menu items on or off |
| 🎯 **Third-party focus** | Windows built-in entries are filtered out by program location |
| 🪟 **Windows 11 entries** | Reads packaged apps that add to the modern menu |
| 🖼️ **App icons** | See which program owns each entry |
| 🔍 **Search** | Filter by name with a standard text box |
| 🔄 **Auto refresh** | Rescans when you return to the window |
| 🌗 **Fluent style** | Light, dark or system theme |
| 🌐 **Bilingual** | English, Vietnamese or system language |
| ⚡ **Native** | Pure Rust with GPUI, no webview |

## 📦 Installation

1. Open [**Releases**](https://github.com/minhtrong67/my-rust-apps/releases) and download the setup file.
2. Run it and choose to install for yourself or for all users.
3. Start **Context Menu Manager** from the Start menu.

**Requirements:** Windows 10 or 11.

> [!IMPORTANT]
> The installer is not code-signed, so SmartScreen may warn you. Only run files downloaded from the link above.

## 🧭 Usage

1. Pick a category: **All**, **Commands**, **Extensions** or **New menu**.
2. Flip the switch next to an entry.
3. If the menu has not changed, click **Restart Explorer**. This closes open File Explorer windows.

Entries marked **Admin** need **Settings → Run as Admin**.

| Shortcut | Action |
|---|---|
| `Ctrl` + `F` | Focus the search box |
| `Ctrl` + `A` / `C` / `X` / `V` | Select all, copy, cut, paste |
| `Esc` | Clear the search |

## ⚙️ How it works

Nothing is uninstalled. Each change can be reverted from the app.

| Entry type | What disabling does |
|---|---|
| Command | Adds a `LegacyDisable` value to the verb's registry key |
| Shell extension | Adds its CLSID to `Shell Extensions\Blocked` for the current user |
| New menu item | Renames `ShellNew` to `ShellNew.disabled` |

App settings are stored in `HKCU\Software\gnort67\ContextMenuManager`.

## 🛠 Build from source

You need the stable [Rust](https://rustup.rs) toolchain (MSVC) and Visual Studio C++ Build Tools. Run these from the workspace root:

```sh
# run
cargo run --release -p context-menu

# build the NSIS installer into dist/
cargo install cargo-packager --locked
cargo packager --release -p context-menu
```

```text
context-menu/
├── assets/          # icon and installer images
├── screenshots/     # img01.png … img04.png
├── src/
│   ├── main.rs      # window and UI
│   ├── registry.rs  # scanning and toggling
│   ├── icons.rs     # icon extraction
│   └── search.rs    # search box
├── build.rs         # embeds the exe icon
├── build.ps1        # installer shortcut
└── installer.nsi    # NSIS template
```

## 🩺 Troubleshooting

| Problem | Try this |
|---|---|
| "Failed (try Admin)" | Run as Admin. Some keys are protected by Windows. |
| Entry still appears | Restart Explorer or sign out and back in. |
| New app is missing | Click **Rescan**. If it is still missing, open an issue with the app name. |

> [!TIP]
> Disabled entries stay disabled after uninstalling. Use **Settings → Re-enable all** first. Note that this also enables entries that were disabled before you used the app.

## 🤝 Contributing

This project is **fully open source**. Fork it, create a branch, and open a pull request. Bug reports are welcome in [Issues](https://github.com/minhtrong67/my-rust-apps/issues).

## 👤 Credits

- **Author:** [minhtrong67](https://github.com/minhtrong67)
- **AI support:** Claude Sonnet 5.6
- **License:** [MIT](LICENSE)
- Search box adapted from the GPUI input example (Apache-2.0)
