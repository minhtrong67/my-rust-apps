#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_kit::assets::IconName as Lucide;
use std::path::PathBuf;

actions!(rseditor, [Open, Save, SaveAs]);

use serde_json::Value;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::collections::HashSet;
type Cfg = Value;
type Node = (usize, String, String, String, bool);

#[derive(Clone, Copy, PartialEq)]
enum Page { Home, Doc, Settings }

// (nhóm, khóa, nhãn, lựa chọn). Lựa chọn đầu tiên là mặc định.
const OPTS: &[(&str, &str, &str, &[&str])] = &[
    ("Giao diện", "lang", "Ngôn ngữ", &["Hệ thống", "Tiếng Việt", "English"]),
    ("Giao diện", "theme", "Chế độ", &["Tự động", "Sáng", "Tối"]),
    ("Giao diện", "skin", "Bộ màu", &["Mặc định", "GitHub Light", "GitHub Dark", "Dracula", "One Dark", "One Light", "Nord", "Monokai", "Night Owl", "Tokyo Night", "Tokyo Storm", "Catppuccin Mocha", "Catppuccin Latte", "Ayu Dark", "Gruvbox Dark", "Solarized Light", "Everforest Dark"]),
    ("Giao diện", "accent", "Màu nhấn", &["Tự động", "Cam", "Xanh dương", "Xanh lá", "Tím", "Hồng"]),
    ("Giao diện", "effect", "Hiệu ứng cửa sổ", &["Không", "Mica", "Kính mờ"]),
    ("Giao diện", "radius", "Bo góc", &["8", "0", "4", "12"]),
    ("Giao diện", "info", "Khung thông tin", &["Bật", "Tắt"]),
    ("Phông chữ", "font", "Font giao diện", &[]),
    ("Phông chữ", "code", "Font code", &[]),
    ("Phông chữ", "size", "Cỡ chữ", &["14", "13", "16", "18"]),
    ("JSON", "autofmt", "Tự động định dạng", &["Tắt", "Khi mở", "Khi lưu", "Cả hai"]),
    ("JSON", "jsonview", "Chế độ xem khi mở", &["Mã", "Cây"]),
    ("JSON", "indent", "Thụt lề khi định dạng", &["2 cách", "4 cách", "Tab"]),
    ("JSON", "sort", "Thứ tự khóa khi định dạng", &["Giữ nguyên", "A → Z"]),
    ("Markdown", "mdview", "Chế độ xem khi mở", &["Xem", "Chia đôi", "Mã nguồn"]),
    ("Markdown", "mdwidth", "Độ rộng trang đọc", &["Vừa", "Hẹp", "Toàn khung"]),
    ("CSV", "fit", "Độ rộng cột", &["Vừa nội dung", "150", "200", "300"]),
    ("CSV", "header", "Dòng đầu là tiêu đề", &["Có", "Không"]),
];

fn idx(cfg: &Cfg, key: &str) -> usize {
    let n = OPTS.iter().find(|o| o.1 == key).map_or(1, |o| o.3.len().max(1));
    cfg[key].as_u64().unwrap_or(0) as usize % n
}

fn opt(cfg: &Cfg, key: &str) -> &'static str {
    OPTS.iter().find(|o| o.1 == key).map_or("", |o| o.3[idx(cfg, key)])
}

fn cfg_path() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("RSEditor");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("settings-v2.json")
}

fn load_cfg() -> (Cfg, Vec<PathBuf>) {
    let v: Value = std::fs::read_to_string(cfg_path()).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let recent = v["recent"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(PathBuf::from)).collect();
    (v, recent)
}

static EN: AtomicBool = AtomicBool::new(false);

fn tr(s: &'static str) -> &'static str {
    if !EN.load(Ordering::Relaxed) { return s; }
    include_str!("en.txt").lines().filter_map(|l| l.split_once('=')).find(|(vi, _)| *vi == s).map_or(s, |(_, en)| en)
}

fn font(cfg: &Cfg, key: &str) -> String {
    cfg[key].as_str().unwrap_or(if key == "code" { "JetBrains Mono" } else { ".SystemUIFont" }).to_string()
}

fn system_accent() -> Option<u32> {
    #[cfg(windows)]
    {
        let v = windows_registry::CURRENT_USER.open("Software\\Microsoft\\Windows\\DWM").ok()?.get_u32("AccentColor").ok()?;
        return Some(((v & 0xff) << 16) | (v & 0xff00) | ((v >> 16) & 0xff));
    }
    #[allow(unreachable_code)]
    None
}

fn apply_style(cfg: &Cfg, mut window: Option<&mut Window>, cx: &mut gpui_kit::App) {
    EN.store(match idx(cfg, "lang") {
        1 => false,
        2 => true,
        _ => !sys_locale::get_locale().unwrap_or_default().starts_with("vi"),
    }, Ordering::Relaxed);
    let dark = match idx(cfg, "theme") {
        0 => matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        v => v == 2,
    };
    let skin = match idx(cfg, "skin") { 0 if dark => "RS Dark", 0 => "RS Light", _ => opt(cfg, "skin") };
    let found = [include_str!("../assets/themes/rs.json"), include_str!("../assets/themes/tokyonight.json"),
        include_str!("../assets/themes/catppuccin.json"), include_str!("../assets/themes/ayu.json"),
        include_str!("../assets/themes/gruvbox.json"), include_str!("../assets/themes/solarized.json"),
        include_str!("../assets/themes/everforest.json")].iter()
        .filter_map(|j| serde_json::from_str::<ThemeSet>(j).ok()).flat_map(|set| set.themes).find(|t| t.name.as_ref() == skin);
    if let Some(config) = found {
        Theme::change(config.mode, window.as_deref_mut(), cx);
        Theme::global_mut(cx).apply_config(&std::rc::Rc::new(config));
    }
    let accent = match idx(cfg, "accent") {
        0 if idx(cfg, "skin") == 0 => system_accent(),
        0 => None,
        n => Some([0xc2410c, 0x0078d4, 0x107c10, 0x7c5cd6, 0xd6336c][n - 1]),
    };
    let effect = idx(cfg, "effect");
    let t = Theme::global_mut(cx);
    if let Some(a) = accent {
        t.primary = rgb(a).into();
        t.primary_foreground = rgb(0xffffff).into();
    }
    t.primary_hover = t.primary.opacity(0.85);
    t.button_primary = t.primary;
    t.button_primary_hover = t.primary_hover;
    t.button_primary_active = t.primary;
    t.button_primary_foreground = t.primary_foreground;
    t.font_family = font(cfg, "font").into();
    t.mono_font_family = font(cfg, "code").into();
    let size: f32 = opt(cfg, "size").parse().unwrap_or(14.);
    t.font_size = px(size);
    t.mono_font_size = px(size - 1.);
    t.radius = px(opt(cfg, "radius").parse().unwrap_or(8.));
    if effect > 0 {
        t.background = t.background.opacity(0.82);
        t.title_bar = t.title_bar.opacity(0.4);
        t.tokens.background = transparent_black().into();
        t.tokens.title_bar = transparent_black().into();
    }
    if let Some(w) = window {
        w.set_background_appearance([WindowBackgroundAppearance::Opaque, WindowBackgroundAppearance::MicaBackdrop, WindowBackgroundAppearance::Blurred][effect]);
    }
    cx.refresh_windows();
}

fn sort_keys(v: &mut Value) {
    match v {
        Value::Object(m) => {
            let mut e: Vec<_> = std::mem::take(m).into_iter().collect();
            e.sort_by(|a, b| a.0.cmp(&b.0));
            *m = e.into_iter().map(|(k, mut v)| { sort_keys(&mut v); (k, v) }).collect();
        }
        Value::Array(a) => a.iter_mut().for_each(sort_keys),
        _ => {}
    }
}

fn flatten(v: &Value, key: String, path: String, depth: usize, closed: &HashSet<String>, out: &mut Vec<Node>) {
    if out.len() >= 100_000 { return; }
    let children: Vec<(String, &Value)> = match v {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => vec![],
    };
    let text = match v {
        Value::Object(_) => format!("{{ {} khóa }}", children.len()),
        Value::Array(_) => format!("[ {} phần tử ]", children.len()),
        _ => v.to_string(),
    };
    out.push((depth, key, text, path.clone(), !children.is_empty()));
    if !closed.contains(&path) {
        for (k, v) in children { let child = format!("{path}/{k}"); flatten(v, k, child, depth + 1, closed, out); }
    }
}

/// Ảnh mạng không tải được trong bản xem trước: đổi ảnh thành nhãn chữ, bỏ thẻ HTML.
fn preview_source(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.replace("![", "[🖼 ");
    while let Some(i) = rest.find('<') {
        let Some(n) = rest[i..].find('>') else { break };
        out.push_str(&rest[..i]);
        let tag = &rest[i..i + n + 1];
        if tag.starts_with("<img") {
            let alt = tag.split("alt=\"").nth(1).and_then(|a| a.split('"').next()).unwrap_or("ảnh");
            out.push_str(&format!(" `🖼 {alt}` "));
        } else if tag.starts_with("<http") {
            out.push_str(tag);
        }
        rest = rest[i + n + 1..].to_string();
    }
    out + &rest
}

fn file_icon(ext: &str) -> (Lucide, u32) {
    match kind_of(ext) {
        Kind::Json | Kind::JsonLoose | Kind::JsonLines => (Lucide::FileBraces, 0xd97706),
        Kind::Csv => (Lucide::Table, 0x15803d),
        Kind::Markdown => (Lucide::FileText, 0x2563eb),
        Kind::Text => (Lucide::File, 0x78716c),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind { Json, JsonLoose, JsonLines, Csv, Markdown, Text }

fn kind_of(ext: &str) -> Kind {
    match ext {
        "json" | "geojson" | "topojson" | "webmanifest" | "har" | "ipynb" | "map" => Kind::Json,
        "jsonc" | "json5" => Kind::JsonLoose,
        "jsonl" | "ndjson" => Kind::JsonLines,
        "csv" | "tsv" | "tab" | "psv" | "ssv" => Kind::Csv,
        "md" | "markdown" | "mdx" | "mdown" | "mkd" | "mkdn" | "mdwn" | "rmd" | "qmd" => Kind::Markdown,
        _ => Kind::Text,
    }
}

fn delimiter(ext: &str, text: &str) -> u8 {
    match ext {
        "tsv" | "tab" => b'\t',
        "psv" => b'|',
        "ssv" => b';',
        _ => {
            let head = text.lines().next().unwrap_or("");
            *b",;\t|".iter().rev().max_by_key(|d| head.matches(**d as char).count()).unwrap()
        }
    }
}

fn parse_csv(text: &str, d: u8) -> Result<Vec<Vec<String>>, csv::Error> {
    csv::ReaderBuilder::new().delimiter(d).has_headers(false).flexible(true)
        .from_reader(text.as_bytes())
        .records()
        .map(|r| r.map(|r| r.iter().map(String::from).collect()))
        .collect()
}

fn write_csv(rows: &[Vec<String>], d: u8) -> Option<String> {
    let mut w = csv::WriterBuilder::new().delimiter(d).flexible(true).from_writer(vec![]);
    for r in rows { w.write_record(r).ok()?; }
    String::from_utf8(w.into_inner().ok()?).ok()
}

fn validate(kind: Kind, text: &str) -> Result<(), String> {
    match kind {
        Kind::Json => serde_json::from_str::<serde_json::Value>(text).map(drop).map_err(|e| e.to_string()),
        Kind::JsonLoose => json5::from_str::<serde_json::Value>(text).map(drop).map_err(|e| e.to_string()),
        Kind::JsonLines => text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).try_for_each(|(i, l)| {
            serde_json::from_str::<serde_json::Value>(l).map(drop).map_err(|e| format!("Dòng {}: {e}", i + 1))
        }),
        _ => Ok(()),
    }
}

struct App {
    editor: Entity<EditorState>,
    cell: Entity<InputState>,
    path: Option<PathBuf>,
    ext: String,
    bom: bool,
    dirty: bool,
    view: usize,
    large: bool,
    raw: Option<String>,
    size: u64,
    delim: u8,
    lines: usize,
    md: String,
    widths: Vec<f32>,
    tree: Vec<Node>,
    closed: HashSet<String>,
    rows: Vec<Vec<String>>,
    editing: Option<(usize, usize)>,
    status: String,
    recent: Vec<PathBuf>,
    cfg: Cfg,
    page: Page,
    _subs: Vec<Subscription>,
}

impl App {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| EditorState::new(window, cx).language("json").line_number(true));
        let cell = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.subscribe_in(&editor, window, |this, _, e: &InputEvent, _, cx| {
                if let InputEvent::Change = e { this.dirty = true; this.refresh(cx); }
            }),
            cx.subscribe_in(&cell, window, |this, _, e: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = e { this.commit_cell(window, cx); }
            }),
        ];
        Self { editor, cell, path: None, ext: "json".into(), bom: false, dirty: false, view: 0, large: false, raw: None, size: 0, delim: b',', lines: 0, md: String::new(), widths: vec![], tree: vec![], closed: HashSet::new(),
            rows: vec![], editing: None, status: "Sẵn sàng".into(), recent: load_cfg().1, cfg: load_cfg().0, page: Page::Home, _subs: subs }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).value();
        let kind = kind_of(&self.ext);
        self.editing = None;
        self.lines = text.lines().count();
        self.delim = delimiter(&self.ext, &text);
        if kind == Kind::Markdown { self.md = preview_source(&text); }
        self.status = match kind {
            Kind::Csv => match parse_csv(&text, self.delim) {
                Ok(rows) => { self.rows = rows; format!("{} dòng", self.rows.len()) }
                Err(e) => { self.rows.clear(); e.to_string() }
            },
            _ => match validate(kind, &text) { Ok(()) => tr("Hợp lệ").into(), Err(e) => e },
        };
        self.fit();
        self.build_tree(&text);
        cx.notify();
    }

    fn build_tree(&mut self, text: &str) {
        self.tree.clear();
        if kind_of(&self.ext) == Kind::Json {
            if let Ok(v) = serde_json::from_str::<Value>(text) {
                flatten(&v, "gốc".into(), String::new(), 0, &self.closed, &mut self.tree);
            }
        }
    }

    fn fit(&mut self) {
        let cols = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let fixed: Option<f32> = opt(&self.cfg, "fit").parse().ok();
        self.widths = (0..cols).map(|c| fixed.unwrap_or_else(|| {
            let chars = self.rows.iter().take(1000).filter_map(|r| r.get(c)).map(|v| v.chars().count()).max().unwrap_or(0);
            (chars as f32 * 8.5 + 28.).clamp(70., 520.)
        })).collect();
    }

    fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.set_value(text, window, cx));
        self.refresh(cx);
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let discard = self.dirty.then(|| window.prompt(PromptLevel::Warning, "Bỏ thay đổi chưa lưu?", None, &["Bỏ", "Hủy"], cx));
        cx.spawn_in(window, async move |this, window| {
            if let Some(answer) = discard {
                if answer.await.ok()? != 0 { return None; }
            }
            let paths = window.update(|_, cx| cx.prompt_for_paths(PathPromptOptions {
                files: true, directories: false, multiple: false, prompt: Some(tr("Mở tệp").into()),
            })).ok()?;
            let path = paths.await.ok()?.ok()??.first()?.clone();
            this.update_in(window, |this, window, cx| this.load(path, window, cx)).ok()
        }).detach();
    }

    fn request(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dirty { return self.load(path, window, cx); }
        let answer = window.prompt(PromptLevel::Warning, "Bỏ thay đổi chưa lưu?", None, &["Bỏ", "Hủy"], cx);
        cx.spawn_in(window, async move |this, window| {
            if answer.await.ok()? != 0 { return None; }
            this.update_in(window, |this, window, cx| this.load(path, window, cx)).ok()
        }).detach();
    }

    fn store(&self) {
        let mut v = self.cfg.clone();
        v["recent"] = self.recent.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().into();
        let _ = std::fs::write(cfg_path(), v.to_string());
    }

    fn set_cfg(&mut self, key: &str, value: impl Into<Value>, window: &mut Window, cx: &mut Context<Self>) {
        self.cfg[key] = value.into();
        apply_style(&self.cfg, Some(window), cx);
        self.fit();
        self.store();
        cx.notify();
    }

    fn tree_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list("tree", self.tree.len(), cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range.map(|i| {
                let (depth, key, text, path, parent) = this.tree[i].clone();
                let mark = if !parent { " " } else if this.closed.contains(&path) { "▸" } else { "▾" };
                div().id(("node", i)).h_flex().gap_2().h(px(28.)).pl(px(12. + depth as f32 * 18.))
                    .hover(|d| d.bg(cx.theme().muted))
                    .child(div().w(px(12.)).child(mark))
                    .child(div().text_color(cx.theme().primary).child(key))
                    .child(div().truncate().child(text))
                    .on_click(cx.listener(move |t, _, _, cx| {
                        if !t.closed.remove(&path) { t.closed.insert(path.clone()); }
                        let source = t.editor.read(cx).value();
                        t.build_tree(&source);
                        cx.notify();
                    }))
            }).collect::<Vec<_>>()
        })).size_full()
    }

    fn nav(&self, id: impl Into<ElementId>, icon: Lucide, color: Hsla, label: String, active: bool, cx: &Context<Self>) -> Stateful<Div> {
        let bg = cx.theme().background;
        div().id(id).h_flex().gap_3().px_3().h(px(34.)).flex_shrink_0().rounded(cx.theme().radius)
            .hover(move |d| d.bg(bg)).when(active, move |d| d.bg(bg).shadow_sm())
            .child(Icon::new(icon).text_color(color))
            .child(div().flex_1().min_w_0().truncate().child(label))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = cx.theme().primary;
        let fg = cx.theme().foreground;
        let recent: Vec<_> = self.recent.iter().enumerate().map(|(i, path)| {
            let (icon, color) = file_icon(&path.extension().unwrap_or_default().to_string_lossy().to_lowercase());
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let target = path.clone();
            let active = self.page == Page::Doc && self.path.as_ref() == Some(path);
            self.nav(("recent", i), icon, rgb(color).into(), name, active, cx)
                .on_click(cx.listener(move |t, _, w, cx| {
                    if t.path.as_ref() == Some(&target) { t.page = Page::Doc; cx.notify(); } else { t.request(target.clone(), w, cx); }
                }))
        }).collect();
        div().v_flex().w(px(232.)).flex_shrink_0().h_full().px_2().gap_1()
            .child(self.nav("home", Lucide::House, accent, tr("Trang chủ").into(), self.page == Page::Home, cx)
                .on_click(cx.listener(|t, _, _, cx| { t.page = Page::Home; cx.notify(); })))
            .child(self.nav("open", Lucide::FolderOpen, accent, tr("Mở tệp…").into(), false, cx)
                .on_click(cx.listener(|t, _, w, cx| t.open(w, cx))))
            .child(div().mt_2().pt_2().px_3().border_t_1().border_color(cx.theme().border).text_xs()
                .text_color(cx.theme().muted_foreground).child(tr("Gần đây")))
            .child(div().id("recent-list").v_flex().flex_1().min_h_0().gap_1().overflow_y_scroll().children(recent))
            .child(self.nav("settings", Lucide::Settings, fg, tr("Cài đặt").into(), self.page == Page::Settings, cx)
                .on_click(cx.listener(|t, _, _, cx| { t.page = Page::Settings; cx.notify(); })))
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div().id("settings").v_flex().size_full().overflow_y_scroll().p_6().gap_2()
            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child(tr("Cài đặt")));
        let mut group = "";
        for &(g, key, label, options) in OPTS {
            if g != group {
                group = g;
                list = list.child(div().pt_4().flex_shrink_0().font_weight(FontWeight::SEMIBOLD).child(tr(g)));
            }
            let fonts = options.is_empty();
            let names: Vec<String> = if fonts {
                let mut v = cx.text_system().all_font_names();
                v.insert(0, if key == "code" { "JetBrains Mono" } else { ".SystemUIFont" }.into());
                v.dedup();
                v
            } else { options.iter().map(|o| tr(o).to_string()).collect() };
            let current = if fonts { font(&self.cfg, key) } else { names[idx(&self.cfg, key)].clone() };
            let app = cx.entity();
            let selected = current.clone();
            let picker = Button::new(key).outline().small().w(px(220.)).label(current).dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    menu = menu.scrollable(true).max_h(px(320.));
                    for (i, name) in names.iter().enumerate() {
                        let value: Value = if fonts { name.clone().into() } else { i.into() };
                        let app = app.clone();
                        menu = menu.item(PopupMenuItem::new(name.clone()).checked(*name == selected)
                            .on_click(move |_, window, cx| app.update(cx, |t, cx| t.set_cfg(key, value.clone(), window, cx))));
                    }
                    menu
                });
            list = list.child(div().h_flex().flex_shrink_0().justify_between().gap_4().px_4().py_2()
                .border_1().border_color(cx.theme().border).rounded(cx.theme().radius).child(tr(label)).child(picker));
        }
        list
    }

    fn info_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (icon, color) = file_icon(&self.ext);
        let path = self.path.clone().unwrap_or_default();
        let size = format!("{:.1} KB", self.size as f64 / 1024.);
        let muted = cx.theme().muted_foreground;
        let item = move |label: &'static str, value: String| div().v_flex()
            .child(div().text_xs().text_color(muted).child(label)).child(div().text_sm().child(value));
        div().v_flex().w(px(220.)).flex_shrink_0().h_full().p_4().gap_3().border_l_1().border_color(cx.theme().border)
            .child(div().h_flex().justify_center().py_6().rounded(cx.theme().radius).bg(cx.theme().muted)
                .child(Icon::new(icon).size_16().text_color(rgb(color))))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(path.file_name().unwrap_or_default().to_string_lossy().into_owned()))
            .child(item(tr("Loại"), self.ext.to_uppercase()))
            .child(item(tr("Kích thước trên đĩa"), size))
            .child(item(tr("Số dòng"), self.lines.to_string()))
            .child(item(tr("Vị trí"), path.parent().map(|p| p.display().to_string()).unwrap_or_default()))
    }

    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().v_flex().size_full().items_center().justify_center().gap_4()
            .child(div().h_flex().gap_4().children(["json", "csv", "md"].map(|e| {
                let (icon, color) = file_icon(e);
                div().v_flex().items_center().gap_2().w(px(110.)).py_5().rounded(cx.theme().radius).bg(cx.theme().muted)
                    .child(Icon::new(icon).size_10().text_color(rgb(color))).child(e.to_uppercase())
            })))
            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child("RSEditor"))
            .child(div().text_color(cx.theme().muted_foreground).child(tr("Kéo thả tệp vào đây hoặc nhấn Ctrl+O")))
            .child(Button::new("open-big").primary().icon(Lucide::FolderOpen).label(tr("Mở tệp"))
                .on_click(cx.listener(|t, _, w, cx| t.open(w, cx))))
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.status = tr("Đang mở…").into();
        cx.notify();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        cx.spawn_in(window, async move |this, window| {
            let (p, e) = (path.clone(), ext.clone());
            // Đọc và phân tích ở luồng nền để giao diện không bị đứng.
            let result = window.background_executor().spawn(async move {
                let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
                if text.contains('\0') { return Err("binary".to_string()); }
                let bom = text.starts_with('\u{feff}');
                let text = text.trim_start_matches('\u{feff}').to_string();
                let rows = if kind_of(&e) == Kind::Csv {
                    Some(parse_csv(&text, delimiter(&e, &text)).map_err(|e| e.to_string())?)
                } else { None };
                Ok((text, bom, rows))
            }).await;
            this.update_in(window, |this, window, cx| match result {
                Ok((text, bom, rows)) => this.loaded(path, ext, text, bom, rows, window, cx),
                Err(e) => { this.status = format!("{}: {e}", tr("Không mở được (chỉ hỗ trợ văn bản UTF-8)")); cx.notify(); }
            }).ok()
        }).detach();
    }

    fn loaded(&mut self, path: PathBuf, ext: String, text: String, bom: bool, rows: Option<Vec<Vec<String>>>, window: &mut Window, cx: &mut Context<Self>) {
        self.ext = ext;
        self.bom = bom;
        self.size = text.len() as u64;
        let kind = kind_of(&self.ext);
        let lang = match kind {
            Kind::Json | Kind::JsonLoose | Kind::JsonLines => "json",
            Kind::Markdown => "markdown",
            _ => match self.ext.as_str() {
                "rs" => "rust", "py" => "python", "js" | "mjs" | "cjs" | "jsx" => "javascript", "ts" | "tsx" => "typescript",
                "yml" | "yaml" => "yaml", "sh" => "bash", "h" => "c", "htm" | "xml" | "svg" => "html",
                "toml" | "html" | "css" | "sql" | "go" | "java" | "c" | "cpp" | "php" | "diff" => self.ext.as_str(),
                _ => "text",
            },
        }.to_string();
        self.editor.update(cx, |e, cx| e.set_highlighter(lang, cx));
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(12);
        self.path = Some(path);
        self.page = Page::Doc;
        self.view = match kind { Kind::Markdown => idx(&self.cfg, "mdview"), Kind::Json => idx(&self.cfg, "jsonview"), _ => 0 };
        self.closed.clear();
        self.editing = None;
        self.large = rows.is_some();
        self.raw = None;
        if let Some(rows) = rows {
            // CSV: chỉ nạp vào trình soạn thảo khi xem mã nguồn.
            self.delim = delimiter(&self.ext, &text);
            self.lines = text.lines().count();
            self.status = format!("{} {}", rows.len(), tr("dòng"));
            self.rows = rows;
            self.raw = Some(text);
            self.editor.update(cx, |e, cx| e.set_value(String::new(), window, cx));
            self.fit();
        } else {
            self.set_text(text, window, cx);
            if kind == Kind::Json && matches!(idx(&self.cfg, "autofmt"), 1 | 3) { self.reformat(true, window, cx); }
        }
        self.dirty = false;
        self.store();
        cx.notify();
    }

    fn ensure_source(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.large { return true; }
        if self.size > 2_000_000 { self.status = tr("Tệp quá lớn để xem mã nguồn").into(); return false; }
        let Some(text) = self.raw.take().or_else(|| write_csv(&self.rows, self.delim)) else { return false };
        self.large = false;
        self.set_text(text, window, cx);
        true
    }

    fn save(&mut self, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell(window, cx);
        if kind_of(&self.ext) == Kind::Json && matches!(idx(&self.cfg, "autofmt"), 2 | 3) { self.reformat(true, window, cx); }
        match self.path.clone() {
            Some(path) if !save_as => self.write(path, cx),
            current => {
                let dir = current.as_ref().and_then(|p| p.parent()).map(PathBuf::from).unwrap_or_default();
                let target = cx.prompt_for_new_path(&dir, None);
                cx.spawn(async move |this, cx| {
                    let path = target.await.ok()?.ok()??;
                    this.update(cx, |this, cx| this.write(path, cx)).ok()
                }).detach();
            }
        }
    }

    fn write(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let mut text = if self.large {
            let Some(t) = self.raw.clone().or_else(|| write_csv(&self.rows, self.delim)) else { return };
            t
        } else { self.editor.read(cx).value().to_string() };
        if self.bom { text.insert(0, '\u{feff}'); }
        match std::fs::write(&path, text) {
            Ok(()) => { self.dirty = false; self.status = tr("Đã lưu").into(); self.path = Some(path); }
            Err(e) => self.status = format!("Lỗi lưu: {e}"),
        }
        cx.notify();
    }

    fn reformat(&mut self, pretty: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).value();
        let kind = kind_of(&self.ext);
        let unit = ["  ", "    ", "\t"][idx(&self.cfg, "indent")];
        let sort = idx(&self.cfg, "sort") == 1;
        let one = |src: &str, pretty: bool| -> Result<String, String> {
            let mut v: Value = if kind == Kind::JsonLoose { json5::from_str(src).map_err(|e| e.to_string())? }
                else { serde_json::from_str(src).map_err(|e| e.to_string())? };
            if sort { sort_keys(&mut v); }
            if !pretty { return Ok(v.to_string()); }
            let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            Ok(out.lines().map(|l| {
                let body = l.trim_start_matches(' ');
                format!("{}{body}", unit.repeat((l.len() - body.len()) / 2))
            }).collect::<Vec<_>>().join("\n"))
        };
        let result = if kind == Kind::JsonLines {
            text.lines().filter(|l| !l.trim().is_empty()).map(|l| one(l, false)).collect::<Result<Vec<_>, _>>().map(|v| v.join("\n"))
        } else { one(&text, pretty) };
        match result {
            Ok(out) => if out != text.as_ref() { self.set_text(out, window, cx); self.dirty = true; },
            Err(e) => { self.status = e; cx.notify(); }
        }
    }

    fn commit_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((r, c)) = self.editing.take() else { return };
        let value = self.cell.read(cx).value().to_string();
        if self.rows[r][c] != value {
            self.rows[r][c] = value;
            if self.large { self.raw = None; self.dirty = true; }
            else if let Some(out) = write_csv(&self.rows, self.delim) { self.set_text(out, window, cx); self.dirty = true; }
        }
        cx.notify();
    }

    fn table(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cols = self.widths.len();
        let header = idx(&self.cfg, "header") == 0;
        div().id("hscroll").size_full().overflow_x_scroll().child(
            uniform_list("rows", self.rows.len(), cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.map(|r| {
                    div().id(("row", r)).h_flex().h(px(36.)).hover(|d| d.bg(cx.theme().muted)).border_b_1().border_color(cx.theme().border)
                        .when(header && r == 0, |d| d.bg(cx.theme().muted).font_weight(FontWeight::SEMIBOLD))
                        .child(div().w(px(52.)).flex_shrink_0().px_3().text_color(cx.theme().muted_foreground).child(if header && r == 0 { "#".to_string() } else if header { r.to_string() } else { (r + 1).to_string() }))
                        .children((0..this.rows[r].len()).map(|c| {
                            let base = div().id(("cell", r * cols + c)).w(px(this.widths.get(c).copied().unwrap_or(150.))).flex_shrink_0().px_2().truncate();
                            if this.editing == Some((r, c)) {
                                base.child(Input::new(&this.cell))
                            } else {
                                base.child(this.rows[r][c].clone()).on_click(cx.listener(move |this, _, window, cx| {
                                    this.commit_cell(window, cx);
                                    let Some(v) = this.rows.get(r).and_then(|row| row.get(c)).cloned() else { return };
                                    this.cell.update(cx, |i, cx| { i.set_value(v, window, cx); i.focus(window, cx); });
                                    this.editing = Some((r, c));
                                    cx.notify();
                                }))
                            }
                        }))
                }).collect::<Vec<_>>()
            })).h_full().w(px(self.widths.iter().sum::<f32>() + 52.)),
        )
    }
}

impl Render for App {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = kind_of(&self.ext);
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "RSEditor".into());
        let empty = self.page != Page::Doc;
        let source = || Editor::new(&self.editor).bordered(false).h_full();
        let body = match kind {
            _ if self.page == Page::Settings => self.settings(cx).into_any_element(),
            _ if empty => self.welcome(cx).into_any_element(),
            Kind::Csv if self.view == 0 => self.table(cx).into_any_element(),
            Kind::Json if self.view == 1 => self.tree_view(cx).into_any_element(),
            Kind::Markdown if self.view < 2 => {
                let max = [860., 640., 4000.][idx(&self.cfg, "mdwidth")];
                let page = div().h_flex().justify_center().flex_1().min_w_0().h_full().child(
                    div().w_full().max_w(px(max)).h_full().px_6().py_4()
                        .child(TextView::markdown("md", self.md.clone()).selectable(true).scrollable(true)));
                if self.view == 0 { page.into_any_element() } else {
                    div().h_flex().size_full().child(div().w_1_2().h_full().child(source())).child(page).into_any_element()
                }
            }
            _ => source().into_any_element(),
        };
        let tool = |id: &'static str, icon: Lucide, tip: &'static str| Button::new(id).ghost().icon(icon).tooltip(tip);
        let (icon, color) = file_icon(&self.ext);
        let toolbar = div().h_flex().gap_1().px_3().py_2().border_b_1().border_color(cx.theme().border)
            .child(Icon::new(icon).text_color(rgb(color)))
            .child(div().flex_1().min_w_0().truncate().px_3().py_1().rounded(cx.theme().radius).bg(cx.theme().muted)
                .child(format!("{}{}  ›  {name}", if self.dirty { "● " } else { "" }, self.path.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy())))
            .when((!self.large || kind == Kind::Csv) && kind != Kind::Text && kind != Kind::JsonLoose && kind != Kind::JsonLines, |d| {
                let modes: &[(usize, &'static str)] = match kind {
                    Kind::Markdown => &[(0, "Xem"), (1, "Chia đôi"), (2, "Mã nguồn")],
                    Kind::Json => &[(0, "Mã"), (1, "Cây")],
                    _ => &[(0, "Bảng"), (1, "Mã nguồn")],
                };
                let mut bar = div().h_flex().p_0p5().rounded(cx.theme().radius).bg(cx.theme().muted);
                for &(value, label) in modes {
                    let b = Button::new(label).small().label(tr(label));
                    let b = if self.view == value { b.primary() } else { b.ghost() };
                    bar = bar.child(b.on_click(cx.listener(move |t, _, w, cx| { t.commit_cell(w, cx); if kind == Kind::Csv && value == 1 && !t.ensure_source(w, cx) { cx.notify(); return; } t.view = value; cx.notify(); })));
                }
                d.child(bar)
            })
            .when(kind == Kind::Markdown, |d| d.child(tool("tidy", Lucide::WandSparkles, "Dọn khoảng trắng cuối dòng")
                .on_click(cx.listener(|t, _, w, cx| {
                    // Giữ hai dấu cách cuối dòng vì đó là ngắt dòng trong Markdown.
                    let text = t.editor.read(cx).value();
                    let out: String = text.split_inclusive('\n').map(|l| {
                        let body = l.trim_end();
                        let br = if l.trim_end_matches(['\r', '\n']).ends_with("  ") { "  " } else { "" };
                        format!("{body}{br}{}", if l.ends_with('\n') { "\n" } else { "" })
                    }).collect();
                    if out != text.as_ref() { t.set_text(out, w, cx); t.dirty = true; }
                }))))
            .when(matches!(kind, Kind::Json | Kind::JsonLoose | Kind::JsonLines), |d| d
                .child(tool("fmt", Lucide::Braces, tr("Định dạng")).on_click(cx.listener(|t, _, w, cx| t.reformat(true, w, cx))))
                .child(tool("min", Lucide::Minimize2, tr("Thu gọn")).on_click(cx.listener(|t, _, w, cx| t.reformat(false, w, cx)))))
            .child(tool("info", Lucide::PanelRight, tr("Khung thông tin")).on_click(cx.listener(|t, _, w, cx| { let v = 1 - idx(&t.cfg, "info"); t.set_cfg("info", v, w, cx) })))
            .child(tool("save", Lucide::Save, tr("Lưu (Ctrl+S)")).on_click(cx.listener(|t, _, w, cx| t.save(false, w, cx))))
            .child(tool("as", Lucide::SaveAll, tr("Lưu thành (Ctrl+Shift+S)")).on_click(cx.listener(|t, _, w, cx| t.save(true, w, cx))));
        let card = div().v_flex().flex_1().min_w_0().h_full().overflow_hidden().rounded(cx.theme().radius)
            .border_1().border_color(cx.theme().border).bg(cx.theme().background)
            .when(!empty, |d| d.child(toolbar))
            .child(div().h_flex().flex_1().min_h_0().child(div().flex_1().min_w_0().h_full().child(body))
                .when(!empty && idx(&self.cfg, "info") == 0, |d| d.child(self.info_panel(cx))))
            .when(!empty, |d| d.child(div().h_flex().justify_between().px_3().py_1().text_xs().text_color(cx.theme().muted_foreground)
                .border_t_1().border_color(cx.theme().border).child(self.status.clone()).child(self.ext.to_uppercase())));
        div().key_context("RSEditor").v_flex().size_full().bg(cx.theme().title_bar).text_color(cx.theme().foreground)
            .on_action(cx.listener(|t, _: &Open, w, cx| t.open(w, cx)))
            .on_action(cx.listener(|t, _: &Save, w, cx| t.save(false, w, cx)))
            .on_action(cx.listener(|t, _: &SaveAs, w, cx| t.save(true, w, cx)))
            .on_drop(cx.listener(|t, files: &ExternalPaths, w, cx| {
                if let Some(path) = files.paths().first() { t.request(path.clone(), w, cx); }
            }))
            .child(TitleBar::new()
                .child(div().h_flex().gap_2().child(img(std::sync::Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec()))).size_4()).child("RSEditor"))
                .child(Button::new("theme").ghost().small().icon(Lucide::SunMoon).tooltip(tr("Sáng/Tối"))
                    .on_click(cx.listener(|t, _, w, cx| { let v = if cx.theme().mode.is_dark() { 1 } else { 2 }; t.cfg["skin"] = 0.into(); t.set_cfg("theme", v, w, cx) }))))
            .child(div().h_flex().flex_1().min_h_0().pr_2().pb_2().child(self.sidebar(cx)).child(card))
    }
}

fn main() {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(|cx| {
        gpui_kit::init(cx);
        cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!("../assets/JetBrainsMono-Regular.ttf").as_slice())]).ok();
        apply_style(&load_cfg().0, None, cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-o", Open, None),
            KeyBinding::new("ctrl-s", Save, None),
            KeyBinding::new("ctrl-shift-s", SaveAs, None),
        ]);
        let options = WindowOptions {
            titlebar: Some(TitleBar::title_bar_options()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1040.), px(660.)), cx))),
            window_min_size: Some(size(px(760.), px(480.))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| App::new(window, cx));
            apply_style(&load_cfg().0, Some(window), cx);
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                if !weak.upgrade().is_some_and(|v| v.read(cx).dirty) { return true; }
                let answer = window.prompt(PromptLevel::Warning, "Thoát mà không lưu?", None, &["Thoát", "Hủy"], cx);
                window.spawn(cx, async move |window| {
                    if answer.await.ok() == Some(0) { window.update(|window, _| window.remove_window()).ok(); }
                }).detach();
                false
            });
            view
        }).detach_and_log_err(cx);
    });
}
