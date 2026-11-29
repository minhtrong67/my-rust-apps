# Fluent File - Rust + Slint

Native rewrite of the Tauri/React file manager. No WebView2, no Electron: one Rust executable with a Slint UI.

## Build (Windows)
```
rustup default stable-x86_64-pc-windows-msvc
cargo run --release            # software renderer (lowest RAM, default)
cargo run --release -- --gl    # OpenGL renderer (femtovg)
```
`tools/gen_icons.py` regenerates `ui/icons.slint` if you add SVGs to `assets/icons`.
`python tools/check_braces.py` is a quick bracket sanity check.

## Why it is light
* Software renderer by default: no GPU context or texture atlas.
* `ListView` + lazy `slint::Model`: a folder with 100 000 files only materialises the visible rows.
* Thumbnails: 2 worker threads, LIFO queue, 500-item LRU of 96 px bitmaps.
* Settings are written only when changed; no polling except a 15 s theme check and a 20 s drive refresh on Home / This PC.

## Status
This code was written without access to a Rust toolchain, so it has **never been compiled**.
Expect a first round of compiler errors (mostly Slint syntax / generated-API names); send them back and they get fixed quickly.
See `FEATURES.md` for the feature matrix.
