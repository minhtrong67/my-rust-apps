//! Pane state, sorting / grouping and the lazy list models handed to Slint.
//! Slint's ListView only asks `row_data` for the rows that are on screen, so even a folder with
//! 100 000 files only ever materialises a few dozen `FileRow`s - that is where the low RAM use comes from.
use crate::{
    fmt::{self, natural_cmp},
    fsops::{Drive, Entry},
    i18n::I18n,
    settings::{pk, Layout, Settings},
    thumbs::{self, Lru, Queue},
    FileRow, GridRow,
};
use slint::{Color, Image, Model, ModelNotify, ModelRc, ModelTracker, SharedString};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

pub const HOME: &str = "@home";
pub fn is_virtual(p: &str) -> bool {
    p.is_empty() || p == HOME
}

/* ------------------------------------------------------------ file categories */

const CATS: &[(&str, &str)] = &[
    ("image", "png jpg jpeg gif webp bmp svg ico avif tif tiff heic jfif"),
    ("video", "mp4 mkv avi mov wmv webm flv m4v mpg mpeg"),
    ("audio", "mp3 wav flac aac ogg m4a wma opus"),
    ("archive", "zip rar 7z tar gz bz2 xz iso cab tgz"),
    ("doc", "doc docx pdf odt rtf"),
    ("sheet", "xls xlsx csv ods tsv"),
    ("slide", "ppt pptx odp"),
    ("code", "js ts jsx tsx html htm css json xml py rs go java c cpp h hpp cs php rb sh bat cmd ps1 yml yaml toml md ini sql vue lua kt swift"),
    ("exe", "exe msi apk dll com"),
    ("text", "txt log"),
];

pub fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}
pub fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}
pub fn cat_of_ext(ext: &str) -> Option<&'static str> {
    CATS.iter().find(|(_, l)| l.split(' ').any(|e| e == ext)).map(|(c, _)| *c)
}
pub fn cat_of(name: &str, is_dir: bool) -> &'static str {
    if is_dir { "folder" } else { cat_of_ext(&ext_of(name)).unwrap_or("file") }
}
pub fn icon_of_cat(cat: &str) -> &'static str {
    match cat {
        "image" => "image",
        "video" => "video",
        "audio" => "music",
        "archive" => "archive",
        "doc" | "text" => "file-text",
        "sheet" => "sheet",
        "slide" => "slides",
        "code" => "code",
        "exe" => "app",
        "folder" => "folder",
        _ => "file",
    }
}
pub fn cat_color(cat: &str, dark: bool) -> Color {
    let (l, d) = match cat {
        "image" => ((0x2E, 0x9E, 0x5B), (0x6C, 0xCB, 0x8B)),
        "video" => ((0xD6, 0x40, 0x9F), (0xFF, 0x74, 0xC0)),
        "audio" => ((0xE0, 0x53, 0x3D), (0xFF, 0x8A, 0x78)),
        "archive" => ((0xB7, 0x79, 0x1F), (0xE6, 0xB4, 0x50)),
        "doc" => ((0x2F, 0x6F, 0xDB), (0x6F, 0xA8, 0xFF)),
        "sheet" => ((0x1E, 0x8A, 0x4C), (0x5F, 0xD0, 0x8B)),
        "slide" => ((0xD4, 0x57, 0x1A), (0xFF, 0x9D, 0x5C)),
        "code" => ((0x7A, 0x4F, 0xD1), (0xB5, 0x8C, 0xFF)),
        "exe" => ((0x56, 0x65, 0x7D), (0x9F, 0xB0, 0xC8)),
        _ => ((0x5C, 0x5C, 0x5C), (0xC8, 0xC8, 0xC8)),
    };
    let (r, g, b) = if dark { d } else { l };
    Color::from_rgb_u8(r, g, b)
}
pub fn kind_exts(kind: &str) -> Vec<String> {
    let cats: &[&str] = match kind {
        "docs" => &["doc", "sheet", "slide", "text"],
        "images" => &["image"],
        "video" => &["video"],
        "audio" => &["audio"],
        "archives" => &["archive"],
        "code" => &["code", "exe"],
        _ => &[],
    };
    CATS.iter().filter(|(c, _)| cats.contains(c)).flat_map(|(_, l)| l.split(' ').map(|s| s.to_string())).collect()
}
pub fn is_archive(name: &str) -> bool {
    cat_of_ext(&ext_of(name)) == Some("archive")
}
pub fn type_label(e: &Entry, tr: &I18n) -> String {
    if e.is_dir {
        return tr.t("type.folder");
    }
    let ext = ext_of(&e.name);
    if ext.is_empty() {
        return tr.t("type.plain");
    }
    match cat_of_ext(&ext) {
        Some(c) => tr.tv("type.cat", &[("ext", ext.to_uppercase()), ("cat", tr.t(&format!("cat.{c}")))]),
        None => tr.tv("type.file", &[("ext", ext.to_uppercase())]),
    }
}
pub fn is_thumb(name: &str) -> bool {
    thumbs::THUMB_EXT.contains(&ext_of(name).as_str())
}
pub fn has_native_icon(name: &str) -> bool {
    thumbs::NATIVE_ICON_EXT.contains(&ext_of(name).as_str())
}

/* ------------------------------------------------------------ pane */

#[derive(Clone, Default)]
pub struct Tab {
    pub path: Option<String>,
    pub back: Vec<String>,
    pub fwd: Vec<String>,
}

pub enum Disp {
    Header(usize),
    Item(usize),
}
pub struct Group {
    pub label: String,
    pub count: usize,
    pub start: usize,
}
pub enum GridDef {
    Header(usize),
    Cells { start: usize, count: usize },
}

pub struct Pane {
    pub path: Option<String>,
    pub entries: Vec<Entry>,
    pub order: Vec<u32>,
    pub groups: Vec<Group>,
    pub disp: Vec<Disp>,
    pub disp_of_order: Vec<u32>,
    pub grid: Vec<GridDef>,
    pub index: HashMap<String, usize>,
    pub selected: HashSet<String>,
    pub anchor: Option<String>,
    pub focus: Option<String>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub filter: String,
    pub kind: String,
    pub search: Option<String>,
    pub renaming: Option<String>,
    pub token: u64,
    pub loading: bool,
    pub cols: usize,
    pub sig: u64,
    pub dir_sizes: HashMap<String, u64>,
    pub watch: Option<crate::tools::Watch>,
}

impl Pane {
    pub fn new() -> Pane {
        Pane {
            path: None,
            entries: vec![],
            order: vec![],
            groups: vec![],
            disp: vec![],
            disp_of_order: vec![],
            grid: vec![],
            index: HashMap::new(),
            selected: HashSet::new(),
            anchor: None,
            focus: None,
            tabs: vec![Tab::default()],
            active: 0,
            filter: String::new(),
            kind: "all".into(),
            search: None,
            renaming: None,
            token: 0,
            loading: false,
            cols: 6,
            sig: 0,
            dir_sizes: HashMap::new(),
            watch: None,
        }
    }
    pub fn entry_at_order(&self, oi: usize) -> Option<&Entry> {
        self.order.get(oi).and_then(|i| self.entries.get(*i as usize))
    }
    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.order.iter().filter_map(|i| self.entries.get(*i as usize)).filter(|e| self.selected.contains(&e.path)).collect()
    }
}

#[derive(Clone)]
pub struct EffLayout {
    pub view: String,
    pub sort_key: String,
    pub sort_asc: bool,
    pub group_by: String,
}
pub fn layout_of(s: &Settings, path: Option<&str>) -> EffLayout {
    let l: Option<&Layout> = match path {
        Some(p) if s.remember_layouts && !is_virtual(p) => s.layouts.get(&pk(p)),
        _ => None,
    };
    EffLayout {
        view: l.and_then(|l| l.view.clone()).unwrap_or_else(|| s.view.clone()),
        sort_key: l.and_then(|l| l.sort_key.clone()).unwrap_or_else(|| s.sort_key.clone()),
        sort_asc: l.and_then(|l| l.sort_asc).unwrap_or(s.sort_asc),
        group_by: l.and_then(|l| l.group_by.clone()).unwrap_or_else(|| s.group_by.clone()),
    }
}

fn group_of(e: &Entry, by: &str, tr: &I18n) -> (String, String) {
    match by {
        "name" => {
            let c = e.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "#".into());
            let letter = c.chars().next().map(|c| c.is_alphabetic()).unwrap_or(false);
            let l = if letter { c } else { "#".into() };
            (format!("{}{}", if l == "#" { "0" } else { "1" }, l), l)
        }
        "type" => {
            let l = type_label(e, tr);
            (format!("{}{}", if e.is_dir { "0" } else { "1" }, l.to_lowercase()), l)
        }
        "modified" => {
            let today = fmt::day_start(fmt::now_ms());
            let diff = e.modified.map(|m| (today - fmt::day_start(m)) / 86_400_000).unwrap_or(99_999);
            let b = if diff <= 0 { 0 } else if diff == 1 { 1 } else if diff < 7 { 2 } else if diff < 30 { 3 } else if diff < 365 { 4 } else { 5 };
            let k = ["grp.today", "grp.yesterday", "grp.week", "grp.month", "grp.year", "grp.old"][b];
            (b.to_string(), tr.t(k))
        }
        "size" => {
            let s = e.size;
            let b = if e.is_dir { 0 } else if s == 0 { 1 } else if s < 16_384 { 2 } else if s < 1_048_576 { 3 } else if s < 134_217_728 { 4 } else if s < 1_073_741_824 { 5 } else if s < 4_294_967_296 { 6 } else { 7 };
            let k = ["grp.unspecified", "grp.empty", "grp.tiny", "grp.small", "grp.medium", "grp.large", "grp.huge", "grp.gigantic"][b];
            (b.to_string(), tr.t(k))
        }
        _ => (String::new(), String::new()),
    }
}

/// Filters, sorts and groups `pane.entries` and rebuilds the display lists.
pub fn rebuild_view(pane: &mut Pane, s: &Settings, tr: &I18n) {
    let lay = layout_of(s, pane.path.as_deref());
    let q = pane.filter.to_lowercase();
    let kind = pane.kind.clone();
    let exts = kind_exts(&kind);
    let mut order: Vec<u32> = (0..pane.entries.len() as u32)
        .filter(|&i| {
            let e = &pane.entries[i as usize];
            if !s.show_hidden && e.hidden {
                return false;
            }
            if !q.is_empty() && !e.name.to_lowercase().contains(&q) {
                return false;
            }
            match kind.as_str() {
                "all" => true,
                "folders" => e.is_dir,
                "tagged" => s.tags.get(&pk(&e.path)).copied().unwrap_or(0) != 0,
                k if k.starts_with("tag-") => {
                    let bit = tag_bit(&k[4..]);
                    s.tags.get(&pk(&e.path)).copied().unwrap_or(0) & bit != 0
                }
                _ => e.is_dir || exts.contains(&ext_of(&e.name)),
            }
        })
        .collect();
    let ents = &pane.entries;
    let dir = if lay.sort_asc { 1i64 } else { -1 };
    order.sort_by(|&a, &b| {
        let (a, b) = (&ents[a as usize], &ents[b as usize]);
        if a.is_dir != b.is_dir {
            return if a.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        let mut r = match lay.sort_key.as_str() {
            "modified" => a.modified.unwrap_or(0).cmp(&b.modified.unwrap_or(0)),
            "created" => a.created.unwrap_or(0).cmp(&b.created.unwrap_or(0)),
            "type" => ext_of(&a.name).cmp(&ext_of(&b.name)),
            "size" => {
                let (sa, sb) = (if a.is_dir { *pane.dir_sizes.get(&a.path).unwrap_or(&0) } else { a.size }, if b.is_dir { *pane.dir_sizes.get(&b.path).unwrap_or(&0) } else { b.size });
                sa.cmp(&sb)
            }
            _ => std::cmp::Ordering::Equal,
        };
        if r == std::cmp::Ordering::Equal {
            r = natural_cmp(&a.name, &b.name);
        }
        if dir < 0 { r.reverse() } else { r }
    });
    pane.groups.clear();
    if lay.group_by != "none" {
        let mut keyed: Vec<(String, String, u32)> = order.iter().map(|&i| {
            let (k, l) = group_of(&ents[i as usize], &lay.group_by, tr);
            (k, l, i)
        }).collect();
        keyed.sort_by(|a, b| { let r = a.0.cmp(&b.0); if lay.sort_asc { r } else { r.reverse() } });
        order = keyed.iter().map(|k| k.2).collect();
        let mut prev: Option<&str> = None;
        for (i, k) in keyed.iter().enumerate() {
            if prev != Some(k.0.as_str()) {
                prev = Some(k.0.as_str());
                pane.groups.push(Group { label: k.1.clone(), count: 0, start: i });
            }
            if let Some(g) = pane.groups.last_mut() {
                g.count += 1;
            }
        }
    }
    pane.order = order;
    pane.index = pane.order.iter().enumerate().map(|(i, &e)| (pane.entries[e as usize].path.clone(), i)).collect();
    // list (details) display rows
    pane.disp.clear();
    pane.disp_of_order = vec![0; pane.order.len()];
    let mut gi = 0usize;
    for oi in 0..pane.order.len() {
        if gi < pane.groups.len() && pane.groups[gi].start == oi {
            pane.disp.push(Disp::Header(gi));
            gi += 1;
        }
        pane.disp_of_order[oi] = pane.disp.len() as u32;
        pane.disp.push(Disp::Item(oi));
    }
    rebuild_grid(pane);
}

pub fn rebuild_grid(pane: &mut Pane) {
    let cols = pane.cols.max(1);
    pane.grid.clear();
    if pane.groups.is_empty() {
        let n = pane.order.len();
        let mut i = 0;
        while i < n {
            let c = cols.min(n - i);
            pane.grid.push(GridDef::Cells { start: i, count: c });
            i += c;
        }
    } else {
        for (gi, g) in pane.groups.iter().enumerate() {
            pane.grid.push(GridDef::Header(gi));
            let mut i = 0;
            while i < g.count {
                let c = cols.min(g.count - i);
                pane.grid.push(GridDef::Cells { start: g.start + i, count: c });
                i += c;
            }
        }
    }
}

pub const TAG_IDS: [&str; 6] = ["star", "red", "orange", "green", "blue", "purple"];
pub fn tag_bit(id: &str) -> u32 {
    TAG_IDS.iter().position(|t| *t == id).map(|i| 1 << i).unwrap_or(0)
}
pub fn tag_color(id: &str) -> Color {
    match id {
        "star" => Color::from_rgb_u8(0xFF, 0xB9, 0x00),
        "red" => Color::from_rgb_u8(0xE7, 0x48, 0x56),
        "orange" => Color::from_rgb_u8(0xF7, 0x63, 0x0C),
        "green" => Color::from_rgb_u8(0x10, 0x89, 0x3E),
        "blue" => Color::from_rgb_u8(0x00, 0x78, 0xD4),
        _ => Color::from_rgb_u8(0x87, 0x64, 0xB8),
    }
}

/* ------------------------------------------------------------ shared app state */

pub struct AppState {
    pub s: Settings,
    pub tr: I18n,
    pub dark: bool,
    pub panes: [Pane; 2],
    pub active: usize,
    pub places: Vec<(String, String)>,
    pub drives: Vec<Drive>,
    pub clip: Option<(Vec<String>, bool)>,
    pub undo: Vec<UndoOp>,
    pub tree_open: HashSet<String>,
    pub tree_cache: HashMap<String, Vec<(String, String)>>,
    pub thumbs: Lru<Image>,
    pub pending: RefCell<HashSet<String>>,
    pub queue: Option<Arc<Queue>>,
    pub next_toast: i32,
}

#[derive(Clone)]
pub enum UndoOp {
    Rename { from: String, to: String },
    RenameMany(Vec<(String, String)>),
    Move(Vec<(String, String)>),
    Create(Vec<String>),
    Trash(Vec<String>),
}

impl AppState {
    pub fn layout(&self, p: usize) -> EffLayout {
        layout_of(&self.s, self.panes[p].path.as_deref())
    }
    pub fn folder_style(&self, path: &str) -> Option<&crate::settings::FolderStyle> {
        self.s.folder_styles.get(&pk(path))
    }
}

pub fn parse_color(hex: &str) -> Option<Color> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color::from_rgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Builds the UI row for entry `oi` (index into `pane.order`).
pub fn build_row(st: &AppState, p: usize, oi: usize) -> FileRow {
    let pane = &st.panes[p];
    let Some(e) = pane.entry_at_order(oi) else { return FileRow::default() };
    let cat = cat_of(&e.name, e.is_dir);
    let ext = ext_of(&e.name);
    let tags = st.s.tags.get(&pk(&e.path)).copied().unwrap_or(0);
    let mut row = FileRow {
        header: false,
        name: SharedString::from(if e.is_dir || st.s.show_ext { e.name.as_str() } else { stem_of(&e.name) }),
        path: SharedString::from(e.path.as_str()),
        ext: SharedString::from(ext.to_uppercase()),
        is_dir: e.is_dir,
        selected: pane.selected.contains(&e.path),
        focused: pane.focus.as_deref() == Some(e.path.as_str()),
        hidden: e.hidden,
        renaming: pane.renaming.as_deref() == Some(e.path.as_str()),
        cut: false,
        modified: SharedString::from(fmt::fmt_date(e.modified, &st.s)),
        created: SharedString::from(fmt::fmt_date(e.created, &st.s)),
        kind: SharedString::from(type_label(e, &st.tr)),
        icon: SharedString::from(icon_of_cat(cat)),
        icon_color: cat_color(cat, st.dark),
        tags: tags as i32,
        folder_c1: Color::from_rgb_u8(0xFF, 0xE9, 0xA6),
        folder_c2: Color::from_rgb_u8(0xFF, 0xC8, 0x3D),
        ..Default::default()
    };
    if row.renaming {
        row.name = SharedString::from(e.name.as_str());
    }
    if let Some((paths, true)) = &st.clip {
        row.cut = paths.iter().any(|c| c == &e.path);
    }
    if e.is_dir {
        let sz = if st.s.folder_sizes { pane.dir_sizes.get(&e.path).copied() } else { None };
        row.size = SharedString::from(sz.map(|s| fmt::fmt_size(s, false)).unwrap_or_default());
        if let Some(fs) = st.folder_style(&e.path) {
            row.custom_folder = true;
            if let Some(c) = parse_color(&fs.c1) { row.folder_c1 = c; }
            if let Some(c) = parse_color(&fs.c2) { row.folder_c2 = c; }
            row.folder_glyph = SharedString::from(fs.glyph.as_str());
        }
    } else {
        row.size = SharedString::from(fmt::fmt_size(e.size, false));
        // thumbnails / shell icons
        let want_thumb = st.s.thumbnails && is_thumb(&e.name);
        let want_icon = has_native_icon(&e.name);
        if want_thumb || want_icon {
            let key = format!("{}|{}", e.path, if want_icon { "i" } else { "t" });
            if let Some(img) = st.thumbs.get(&key) {
                row.thumb = img.clone();
                row.has_thumb = true;
            } else if st.pending.borrow_mut().insert(key) {
                if let Some(q) = &st.queue {
                    q.push(thumbs::Job { path: e.path.clone(), icon: want_icon, size: 96 });
                }
            }
        }
    }
    row
}

/* ------------------------------------------------------------ lazy models */

pub type Shared = Rc<RefCell<AppState>>;

pub struct LazyRows {
    pub st: Shared,
    pub pane: usize,
    pub notify: ModelNotify,
}

impl Model for LazyRows {
    type Data = FileRow;
    fn row_count(&self) -> usize {
        self.st.try_borrow().map(|s| s.panes[self.pane].disp.len()).unwrap_or(0)
    }
    fn row_data(&self, row: usize) -> Option<FileRow> {
        let st = self.st.try_borrow().ok()?;
        match st.panes[self.pane].disp.get(row)? {
            Disp::Header(g) => {
                let gr = &st.panes[self.pane].groups[*g];
                Some(FileRow { header: true, label: SharedString::from(gr.label.as_str()), count: gr.count as i32, ..Default::default() })
            }
            Disp::Item(oi) => Some(build_row(&st, self.pane, *oi)),
        }
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// The cells of one icon-grid row (also lazy, and cached so selection changes update cells in place).
pub struct Cells {
    pub st: Shared,
    pub pane: usize,
    pub start: usize,
    pub count: usize,
    pub notify: ModelNotify,
}
impl Model for Cells {
    type Data = FileRow;
    fn row_count(&self) -> usize {
        self.count
    }
    fn row_data(&self, row: usize) -> Option<FileRow> {
        let st = self.st.try_borrow().ok()?;
        (row < self.count).then(|| build_row(&st, self.pane, self.start + row))
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

pub struct LazyGrid {
    pub st: Shared,
    pub pane: usize,
    pub notify: ModelNotify,
    pub cache: RefCell<HashMap<usize, Rc<Cells>>>,
}
impl LazyGrid {
    pub fn reset(&self) {
        self.cache.borrow_mut().clear();
        self.notify.reset();
    }
    /// Re-reads the cell of order index `oi` (used when its selection / thumbnail changed).
    pub fn cell_changed(&self, oi: usize) {
        let Ok(st) = self.st.try_borrow() else { return };
        let grid = &st.panes[self.pane].grid;
        let pos = grid.iter().position(|g| matches!(g, GridDef::Cells { start, count } if oi >= *start && oi < start + count));
        drop(st);
        if let Some(r) = pos {
            if let Some(c) = self.cache.borrow().get(&r) {
                if let Ok(st) = self.st.try_borrow() {
                    if let Some(GridDef::Cells { start, .. }) = st.panes[self.pane].grid.get(r) {
                        c.notify.row_changed(oi - start);
                    }
                }
            }
        }
    }
}
impl Model for LazyGrid {
    type Data = GridRow;
    fn row_count(&self) -> usize {
        self.st.try_borrow().map(|s| s.panes[self.pane].grid.len()).unwrap_or(0)
    }
    fn row_data(&self, row: usize) -> Option<GridRow> {
        enum Def {
            Header(String, usize),
            Cells(usize, usize),
        }
        let def = {
            let st = self.st.try_borrow().ok()?;
            match st.panes[self.pane].grid.get(row)? {
                GridDef::Header(g) => {
                    let gr = &st.panes[self.pane].groups[*g];
                    Def::Header(gr.label.clone(), gr.count)
                }
                GridDef::Cells { start, count } => Def::Cells(*start, *count),
            }
        };
        match def {
            Def::Header(label, count) => Some(GridRow { header: true, label: SharedString::from(label.as_str()), count: count as i32, cells: ModelRc::default() }),
            Def::Cells(start, count) => {
                let mut cache = self.cache.borrow_mut();
                let cells = cache.entry(row).or_insert_with(|| Rc::new(Cells { st: self.st.clone(), pane: self.pane, start, count, notify: ModelNotify::default() })).clone();
                Some(GridRow { header: false, label: SharedString::default(), count: 0, cells: ModelRc::from(cells) })
            }
        }
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}
