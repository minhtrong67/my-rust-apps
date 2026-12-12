<div align="center">

<img src="ui/logo.svg" width="128" alt="Rust Manager logo" />

# Rust Manager

**A fast, lightweight task manager for Windows. Pure Rust, no webview, no Electron.**

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Slint](https://img.shields.io/badge/Slint-2379F4?style=for-the-badge&logo=slint&logoColor=white)](https://slint.dev)
[![Material 3 Expressive](https://img.shields.io/badge/Material%203-Expressive-6750A4?style=for-the-badge&logo=materialdesign&logoColor=white)](https://m3.material.io)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows11&logoColor=white)](#-getting-started)
[![Open Source](https://img.shields.io/badge/Open%20Source-MIT-3DA639?style=for-the-badge&logo=opensourceinitiative&logoColor=white)](LICENSE)

[Features](#-features) · [Screenshots](#-screenshots) · [Getting started](#-getting-started) · [Performance](#-performance) · [Roadmap](#-roadmap) · [Credits](#-credits)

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

| | Feature | Description |
|---|---|---|
| 🧩 | **Processes** | Split into *Apps* and *Windows*, grouped by app, real app icons, search and sort |
| 🛡️ | **Safe by design** | Windows processes are view-only (shield badge). Ending an app asks for confirmation |
| 📊 | **Performance** | CPU (per core), memory, disk and network with live graphs |
| 🕘 | **App history** | CPU time and disk usage per app since launch |
| 🚀 | **Startup apps** | Registry and Startup folder entries, enable or disable in one click |
| 👤 | **Users, Details, Services** | Per-user totals, full process table, start and stop services |
| 🎨 | **Material 3 Expressive** | 12 accent colors, Material You (Windows accent), light, dark or system theme |
| 🌐 | **Language and type** | English, Vietnamese or system language, three font sizes, optional system font |
| 💾 | **Professional units** | B, KB, MB, GB and TB, formatted consistently |

## 🧰 Tech stack

<p>
  <img src="https://skillicons.dev/icons?i=rust,windows,github,vscode" alt="Rust, Windows, GitHub, VS Code" />
</p>

| Layer | Choice |
|---|---|
| Language | [Rust](https://www.rust-lang.org) (2021 edition) |
| UI | [Slint](https://slint.dev) with the software renderer |
| System data | [`sysinfo`](https://crates.io/crates/sysinfo) |
| Windows APIs | [`windows-sys`](https://crates.io/crates/windows-sys), [`winreg`](https://crates.io/crates/winreg) |
| Design | [Material 3 Expressive](https://m3.material.io) and Roboto |

## 🚀 Getting started

**Requirements:** Windows 10 or 11, the latest stable Rust (MSVC toolchain) and Visual Studio Build Tools with the *Desktop development with C++* workload.

```powershell
git clone <your-fork-url>
cd rust-manager
cargo run --release
```

Part of a Cargo workspace? Run it from the workspace root instead:

```powershell
cargo run --release -p rust-manager
```

> Some actions (ending protected apps, starting or stopping services) need **Administrator** rights.

## ⚡ Performance

| Choice | Why it matters |
|---|---|
| Software renderer, no OpenGL | Avoids the driver memory overhead of GPU backends |
| Row diffing | Only rows whose data changed are updated |
| Virtualized lists | Only visible rows are drawn |
| Minimized mode | Stops drawing, samples less often and trims the working set |
| Release profile | `lto`, `codegen-units = 1`, `panic = "abort"`, `strip` |

**Matching Windows Task Manager:** the *Memory* column uses the **private working set**, the same figure Task Manager shows. App names come from each executable's file description. Per-process network usage is not shown yet.

## 🗂️ Project structure

```text
rust-manager/
├── ui/
│   ├── app.slint        # Material 3 Expressive UI
│   ├── fonts/           # Roboto
│   └── logo.*           # App logo (svg, png, ico)
├── src/
│   ├── main.rs          # State, rendering, events
│   ├── data.rs          # CPU, memory, disk, network sampling
│   ├── guard.rs         # Windows process and service protection
│   ├── icons.rs         # Executable icons
│   ├── winapi.rs        # Private working set, file descriptions
│   ├── startup.rs       # Startup entries
│   ├── services.rs      # Windows services
│   ├── system.rs        # System language and accent color
│   └── memory.rs        # Working set trimming
├── screenshots/
├── build.rs
└── Cargo.toml
```

## 🗺️ Roadmap

- [x] Processes, Performance, Details, Users, Services, Startup
- [x] Material 3 Expressive theming and Material You
- [x] English and Vietnamese
- [ ] Per-process network usage
- [ ] GPU usage
- [ ] Efficiency mode
- [ ] Run new task

## 🤝 Contributing

Rust Manager is fully open source. Issues and pull requests are welcome: fork the repository, create a branch and open a PR.

## 📄 License

Released under the [MIT License](LICENSE).

## 💜 Credits

| Role | Name |
|---|---|
| Author | [`minhtrong67`](https://github.com/minhtrong67) |
| AI support | `Claude Sonnet 5.5` by [Anthropic](https://www.anthropic.com) |
| Fonts | [Roboto](https://github.com/googlefonts/roboto) (Apache 2.0) |
