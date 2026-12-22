# My Rust Apps

A collection of lightweight, native Windows utilities built with Rust, `gpui`, `egui`, and `Slint`. These tools avoid embedded web browsers to guarantee instant launch times and minimal memory consumption.

## Workspace Overview

Unlike isolated projects, this repository uses a shared Cargo workspace at the root level. All member apps share dependencies and compile output inside a single `target/` folder to save disk space and speed up builds.

## Included Applications

- **Notepad** (`notepad/`): A fast, distraction-free plain text editor.

## Prerequisites

- 64-bit Windows 10 or Windows 11
- Stable Rust toolchain via `rustup`
- Microsoft C++ Build Tools (MSVC)

## Quick Start

Clone the source code and enter the workspace directory:

```bash
git clone https://github.com/minhtrong67/my-rust-apps.git
cd my-rust-apps
```

Launch a specific member package directly from the root folder:

```bash
cargo run --release -p notepad
```

Compile all workspace members into standalone binaries:

```bash
cargo build --release
```

Compiled executables are placed in `target/release/`.

## Directory Layout

```text
my-rust-apps/
├── notepad/          # Native text editor crate
├── Cargo.toml        # Root workspace configuration
├── Cargo.lock        # Shared dependency lockfile
└── README.md
```

## Contributing

1. Fork the project and create a feature branch.
2. Format your code with `cargo fmt` and lint with `cargo clippy`.
3. Submit a pull request detailing your changes.

## License

This repository does not currently include a license file.
