# My Rust Apps

A **monorepo** containing a collection of lightweight, native Windows utilities built with Rust (`gpui`, `egui`, and `Slint`). These apps avoid embedded web browsers to keep launch times instant and memory usage low.

## Workspace Overview

This repository is structured as a Cargo workspace monorepo. All sub-projects live in their own folders, share dependencies through the root `Cargo.toml` / `Cargo.lock`, and compile into a single `target/` directory to save disk space and speed up builds.

## Included Applications

- **ClipX** (`clipx/`): A lightweight Windows utility with an emoji picker and app packaging support.

*(More apps can be added as new workspace members inside this repository.)*

## Prerequisites

- 64-bit Windows 10 or Windows 11
- Stable Rust toolchain via `rustup`
- Microsoft C++ Build Tools (MSVC)

## Quick Start

Clone the repository:

```bash
git clone [https://github.com/minhtrong67/my-rust-apps.git](https://github.com/minhtrong67/my-rust-apps.git)
cd my-rust-apps