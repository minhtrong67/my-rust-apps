# rsphotos (Rust Photos)

**A native photo viewer, powered by Rust.** Windows 10/11, UI built entirely with GPUI through
[GPUI Kit](https://gpui-kit.com) 1.1 (GPUI 0.3). No web technology. UI in English and Vietnamese.

## Build on Windows

1. Install [Rust](https://rustup.rs) (latest stable; developed with 1.100, MSVC toolchain).
2. Install **Visual Studio Build Tools** with *Desktop development with C++* and a **Windows 10/11 SDK**.
   Release builds compile GPUI's shaders with `fxc.exe` from that SDK. If the build cannot find it,
   set `GPUI_FXC_PATH` to its full path.
3. Put the `rsphotos` folder inside your Cargo workspace (`members = ["*"]` picks it up).
   Build profiles and `Cargo.lock` belong to the workspace root, and output goes to the root `target/`.
4. Build and run from the workspace root:

```bat
cargo run --profile viewer -p rsphotos -- "C:\path\to\photo.jpg"
rsphotos\build-release.bat rem produces target\viewer\rsphotos.exe (profile in the root Cargo.toml)
cargo test -p rsphotos     rem unit tests
```

The first build takes several minutes. The release exe is self-contained (icons are embedded).

To set rsphotos as the default viewer: put the exe in its final folder, open **Settings → File
associations → Register**, then choose rsphotos in the Windows *Default apps* page that opens.

## Features

- Fit / fill / 100 % view, zoom at the cursor, drag to pan, double-click toggle, fullscreen with auto-hiding controls
- Folder browsing with natural sort, wrap-around, neighbour preload, live folder watching, drag and drop
- Virtualised filmstrip with background thumbnails
- Rotate, flip, crop (free, 1:1, 4:3, 3:2, 16:9), brightness, contrast, saturation, exposure, temperature
- Non-destructive: the original is only written if you choose it in **Save as** (JPEG, PNG, WebP, BMP, TIFF)
- Delete to Recycle Bin, rename, move, copy image/path, wallpaper, Properties, Open with, show in Explorer
- Favorites, information panel with EXIF and GPS, light/dark/system theme, accent color, Mica option

Formats: JPEG, PNG, WebP, BMP, GIF (first frame), TIFF, ICO, QOI, TGA, DDS, SVG.
AVIF and HEIC/HEIF use Windows codecs (install *AV1 Video Extension* / *HEIF Image Extensions*).

## Keyboard shortcuts

| Key | Action |
|---|---|
| ← / → (also mouse back/forward) | Previous / next |
| + or = , − | Zoom in / out |
| 0 , 1 | Fit / actual size |
| Mouse wheel (Ctrl swaps behaviour) | Zoom or navigate |
| F11 , Esc | Fullscreen / leave |
| Ctrl+O , Ctrl+Shift+O | Open image / folder |
| Ctrl+C , Ctrl+Shift+C | Copy image / path |
| Ctrl+I , Ctrl+E , Ctrl+S | Information / edit / save as |
| Ctrl+R , Ctrl+Shift+R | Rotate right / left |
| F2 , Delete or Ctrl+D | Rename / delete |
| Space , F | Filmstrip / favorite |
| Ctrl+, , F1 | Settings / shortcut list |

## Layout

```
src/app/         state, loading and caches (mod.rs), user commands
src/ui/          title bar, viewer, toolbar, filmstrip, side panel, dialogs, context menu
src/imaging/     decoding, LRU cache, edits/export, EXIF
src/filesystem/  folder scan, safe rename/move, watcher
src/platform/    Windows API (clipboard, recycle bin, wallpaper, WIC, registry)
src/settings/    config and favorites (%APPDATA%\rsphotos)
```

## Verification status

- Type-checked for `x86_64-pc-windows-gnu` with no errors or warnings; unit tests pass.
- The UI was exercised on a Linux virtual display (same GPUI code, stubbed Windows calls).
- **Not yet run on real Windows**, and no release exe was linked. Please test there: clipboard, recycle bin,
  wallpaper, Properties, file registration, WIC (HEIC/AVIF), Mica, fullscreen, drag and drop, native dialogs.

## Known limitations

- Animated GIF/WebP show the first frame.
- Export does not carry over EXIF metadata.
- Images larger than 8192 px on a side are downscaled for display (export keeps full resolution).
- Slider preview uses a copy of at most 2048 px, so it is slightly softer while adjustments are active.
- Thumbnails and images are cached in memory only.
- Unsaved edits last until the app closes (it asks before closing).

Logs: `%APPDATA%\rsphotos\rsphotos.log`.
