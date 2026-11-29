# Fluent File (Rust + Slint) - feature matrix

Legend: ✅ ported (code written)  🟡 ported with a reduction  ⏳ not yet ported

## Shell / window
- ✅ Two-level layout: command bar, sidebar, panes, details pane, status bar
- ✅ Light / dark / follow-system theme, Windows accent colour, 22 swatches + custom hex
- ✅ UI font size, list font size, font family, comfortable / compact density
- ✅ EN / VI (580 strings, switch live)
- 🟡 Native window frame instead of the custom title bar + Mica (Slint has no stable API for it)
- ✅ Fullscreen (F11), remembers size, optional start maximised
- ✅ Tray icon + global shortcut Ctrl+Alt+E (Windows)
- ✅ New window (separate process), command-line start path

## Navigation
- ✅ Home page (greeting, quick access, frequent folders, tags, recent files, drives), This PC page
- ✅ Address bar: breadcrumbs, folder drop-down per crumb, click to type a path
- ✅ Back / forward / up + history menus, mouse back/forward buttons
- ✅ Tabs (new, close, duplicate, move, middle-click close, restore session)
- ✅ Dual pane (Tab to switch, copy/move to other pane)
- ✅ Sidebar: quick access (pin / unpin / reorder / restore), drive tree, Recycle Bin
- ✅ Folder watcher (auto refresh), frequent folders

## File list
- ✅ Details view (sortable / resizable / hideable columns, auto-fit) and icon views (small / medium / large)
- ✅ Virtualised lazy rows: only visible rows exist in memory
- ✅ Sort, group (name / type / date / size), filter by kind / tag, quick filter box
- ✅ Folder sizes computed in the background, natural sort
- ✅ Thumbnails (Windows shell thumbnails + decoder fallback), real exe / lnk icons
- ✅ Checkboxes mode, show hidden / extensions
- ✅ Per-folder layout memory
- ✅ Selection: click, Ctrl, Shift, select all, invert, group header, keyboard, type-ahead
- 🟡 Rubber-band (marquee) selection ⏳

## File operations
- ✅ Cut / copy / paste with progress card, cancel, conflict dialog (replace / skip / keep both)
- ✅ Drag & drop between rows / panes (same drive = move, other drive = copy, Ctrl = copy)
- ⏳ Dropping files from / dragging files to other applications (needs OLE drop target)
- ✅ Delete (Recycle Bin / permanent), undo (rename, move, create, trash)
- ✅ New folder / text / markdown / json / html / csv, inline rename, batch rename with live preview, random rename styles
- ✅ ZIP (native) + RAR/7z via WinRAR / 7-Zip, extract here / to folder
- ✅ Properties, drive properties, copy path, reveal, open with terminal / PowerShell / VS Code / Notepad / WinRAR, set wallpaper

## Tools
- ✅ Command palette (Ctrl+K), advanced search (regex, kind, size, date, saved + history)
- ✅ Duplicate finder, disk usage map, system tools launcher, temp cleaner
- ✅ Quick look (images with zoom / pan, text), details pane preview
- 🟡 Folder designer: colours + glyph from the bundled icon set (not the 3 000 emoji / logo library)
- ✅ Tags (6 colours, renameable), custom context-menu commands, context-menu toggles

## Settings
- ✅ Appearance, General, Files & view, Context menu, About - every key of the web version except those listed above
