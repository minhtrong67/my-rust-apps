<div align="center">

<img src="ui/logo.svg" width="120" alt="Rust Manager logo" />

# Rust Manager

**A fast, lightweight task manager for Windows. Pure Rust, no webview, no Electron.**

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Slint](https://img.shields.io/badge/Slint-2379F4?style=for-the-badge&logo=slint&logoColor=white)](https://slint.dev)
[![Material 3 Expressive](https://img.shields.io/badge/Material%203-Expressive-6750A4?style=for-the-badge&logo=materialdesign&logoColor=white)](https://m3.material.io)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows11&logoColor=white)](#-build-from-source)
[![Open Source](https://img.shields.io/badge/Open%20Source-MIT-3DA639?style=for-the-badge&logo=opensourceinitiative&logoColor=white)](LICENSE)

[Features](#-features) · [Screenshots](#-screenshots) · [Build](#-build-from-source) · [Design](#-design) · [Performance](#-performance) · [Roadmap](#-roadmap) · [Credits](#-credits)

</div>

---

## 📸 Screenshots

<table>
  <tr>
    <td><img src="screenshots/01-processes.png" alt="Processes" /></td>
    <td><img src="screenshots/02-performance.png" alt="Performance" /></td>
  </tr>
  <tr>
    <td><img src="screenshots/03-details.png" alt="Details" /></td>
    <td><img src="screenshots/04-settings.png" alt="Settings" /></td>
  </tr>
</table>

## ✨ Features

| | Feature | What you get |
|---|---|---|
| 🧩 | **Processes** | *Apps* and *Windows* tabs, grouped by app, real icons, usage heat map, search and sort |
| 🛡️ | **Safe by design** | Windows processes are view-only (shield badge). Ending an app asks first |
| 📊 | **Performance** | CPU per core, memory, disk read/write and network, with live graphs |
| 🕘 | **App history** | CPU time and disk usage per app |
| 🚀 | **Startup apps** | Registry and Startup folder entries with publisher, enable or disable |
| 👤 | **Users · Details · Services** | Per-user totals, full process table, start, stop and restart services |
| 🍃 | **Efficiency mode** | Lowers priority and enables EcoQoS for background apps |
| ▶️ | **Run new task** | Launch any program, folder or web address |
| 🪟 | **Integrated title bar** | Custom window controls, drag, resize and snap-friendly maximize |
| 📍 | **Status bar and toasts** | Live CPU, RAM, process count, uptime. Short messages that fade away |

## 🎨 Design

Built on **Material 3 Expressive**: pill buttons that reshape on press, springy motion, large rounded surfaces and tonal color.

- **Theme:** system, light or dark
- **Color:** 12 M3 accent colors, or **Material You** to follow your Windows accent
- **Language:** system, English or Vietnamese
- **Type:** small, medium or large, Roboto by default, optional system font
- **Frosted glass:** translucent surfaces with a soft color backdrop and a light edge. This is a visual emulation, not a real backdrop blur
- **Window:** always on top, remember size, always start maximized

## 🛠️ Build from source

**Requirements:** Windows 10 or 11, Rust (MSVC toolchain) and Visual Studio Build Tools with the *Desktop development with C++* workload.

```powershell
# 1. Install the toolchain (skip what you already have)
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --add Microsoft.VisualStudio.Workload.VCTools"
rustup default stable

# 2. Get the source
git clone <your-fork-url>
cd rust-manager

# 3. Run in release mode
cargo run --release

# 4. Or build only (output: target\release\rust-manager.exe)
cargo build --release
```

### 📦 Installer

```powershell
winget install JRSoftware.InnoSetup
powershell -ExecutionPolicy Bypass -File installer\build-installer.ps1
```

Output in `dist\`: `RustManager-Setup-0.1.0.exe` (installer) and `RustManager-portable.zip`.

Inside a Cargo workspace, add `-p rust-manager` to either command. The executable is then in the workspace `target\release` folder.

> Ending protected apps and starting or stopping services need **Administrator** rights.

## ⚡ Performance

| Choice | Why |
|---|---|
| Software renderer, no OpenGL | No GPU driver memory overhead |
| Lazy icons and descriptions | The window opens first, details load in the background |
| Row diffing and virtual lists | Only changed, visible rows are touched |
| Minimized mode | Stops drawing and trims the working set |
| Release profile | `lto`, `codegen-units = 1`, `panic = "abort"`, `strip` |

**Task Manager parity:** the *Memory* column is the **private working set**, like Windows Task Manager. App names come from each executable's file description.

## 🧰 Tech stack

<p>
  <img src="https://skillicons.dev/icons?i=rust,windows,github,vscode" alt="Rust, Windows, GitHub, VS Code" />
</p>

| Layer | Choice |
|---|---|
| UI | [Slint](https://slint.dev) with the software renderer |
| System data | [`sysinfo`](https://crates.io/crates/sysinfo) |
| Windows APIs | [`windows-sys`](https://crates.io/crates/windows-sys), [`winreg`](https://crates.io/crates/winreg) |
| Font | [Roboto](https://github.com/googlefonts/roboto) |

## 🗂️ Project structure

```text
rust-manager/
├── ui/            # app.slint, fonts (Roboto, Apache 2.0), logo (svg, png, ico)
├── src/           # main, data, guard, icons, services, startup, system, winapi
├── assets/store/  # Microsoft Store tiles and listing icons
├── installer/     # Inno Setup script and build script
├── screenshots/
├── build.rs       # Slint build and .exe icon, version info
└── Cargo.toml
```

## 🗺️ Roadmap

- [x] Processes, Performance, Details, Users, Services, Startup
- [x] Material 3 Expressive, Material You, EN and VI
- [x] Efficiency mode, Run new task, integrated title bar
- [ ] GPU usage
- [ ] Per-process network usage
- [ ] Startup impact
- [ ] MSIX package for the Microsoft Store

## 🤝 Contributing

Rust Manager is fully open source. Fork the repository, create a branch and open a pull request.

## 📄 License

Released under the [MIT License](LICENSE).

## 💜 Credits

| Role | Name |
|---|---|
| Author | [`minhtrong67`](https://github.com/minhtrong67) |
| AI support | `Claude Sonnet 5.5` by [Anthropic](https://www.anthropic.com) |
| Font | [Roboto](https://github.com/googlefonts/roboto), Apache 2.0 |
