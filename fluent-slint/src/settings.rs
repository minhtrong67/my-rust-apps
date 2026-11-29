//! Persistent settings (JSON in the user's config folder). Mirrors the web version's settings store.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct FolderStyle {
    pub c1: String,
    pub c2: String,
    pub glyph: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Layout {
    pub view: Option<String>,
    pub sort_key: Option<String>,
    pub sort_asc: Option<bool>,
    pub group_by: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct CustomCmd {
    pub id: String,
    pub label: String,
    pub program: String,
    pub args: String,
    pub scope: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct RStyle {
    pub id: String,
    pub label: String,
    pub pattern: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct SavedSearch {
    pub name: String,
    pub q: String,
    pub regex: bool,
    pub kind: String,
    pub min: String,
    pub max: String,
    pub after: String,
    pub before: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub theme: String,       // light | dark | system
    pub seed: String,        // "auto" or #RRGGBB
    pub font: String,
    pub color_icons: bool,
    pub unpinned: Vec<String>,
    pub date_fmt: String,
    pub date_custom: String,
    pub time_fmt: String,
    pub show_seconds: bool,
    pub auto_fit_cols: bool,
    pub sidebar_w: f32,
    pub quick_order: Vec<String>,
    pub ui_font: u32,
    pub list_font: u32,
    pub start_tab: String,
    pub start_path: String,
    pub folder_sizes: bool,
    pub menu: HashMap<String, bool>,
    pub custom_menu: Vec<CustomCmd>,
    pub random_styles: Vec<RStyle>,
    pub density: String,
    pub lang: String,
    pub view: String,
    pub sort_key: String,
    pub sort_asc: bool,
    pub group_by: String,
    pub show_hidden: bool,
    pub show_ext: bool,
    pub show_checks: bool,
    pub show_nav: bool,
    pub show_details: bool,
    pub auto_expand_tree: bool,
    pub confirm_delete: bool,
    pub thumbnails: bool,
    pub remember_layouts: bool,
    pub restore_tabs: bool,
    pub tray: bool,
    pub global_shortcut: bool,
    pub dual_pane: bool,
    pub window_mode: String, // remember | maximized
    pub win_w: f32,
    pub win_h: f32,
    pub cols: Vec<String>,
    pub col_w: HashMap<String, f32>,
    pub pinned: Vec<String>,
    pub recent: Vec<(String, i64)>,
    pub frequent: HashMap<String, u32>,
    pub tags: HashMap<String, u32>,
    pub tag_names: HashMap<String, String>,
    pub folder_styles: HashMap<String, FolderStyle>,
    pub search_history: Vec<String>,
    pub saved_searches: Vec<SavedSearch>,
    pub layouts: HashMap<String, Layout>,
    pub session: Vec<String>,
    pub session_active: usize,
}

impl Default for Settings {
    fn default() -> Self {
        let lang = std::env::var("LANG")
            .ok()
            .or_else(|| std::env::var("LANGUAGE").ok())
            .map(|l| if l.to_lowercase().starts_with("vi") { "vi" } else { "en" })
            .unwrap_or("en");
        let mut col_w = HashMap::new();
        col_w.insert("modified".to_string(), 170.0);
        col_w.insert("created".to_string(), 170.0);
        col_w.insert("type".to_string(), 160.0);
        col_w.insert("size".to_string(), 100.0);
        Settings {
            theme: "system".into(),
            seed: "auto".into(),
            font: "system".into(),
            color_icons: true,
            unpinned: vec![],
            date_fmt: "auto".into(),
            date_custom: "dd/MM/yyyy HH:mm".into(),
            time_fmt: "auto".into(),
            show_seconds: false,
            auto_fit_cols: false,
            sidebar_w: 240.0,
            quick_order: vec![],
            ui_font: 14,
            list_font: 14,
            start_tab: "home".into(),
            start_path: String::new(),
            folder_sizes: true,
            menu: HashMap::new(),
            custom_menu: vec![],
            random_styles: vec![],
            density: "comfortable".into(),
            lang: lang.into(),
            view: "details".into(),
            sort_key: "name".into(),
            sort_asc: true,
            group_by: "none".into(),
            show_hidden: false,
            show_ext: true,
            show_checks: false,
            show_nav: true,
            show_details: false,
            auto_expand_tree: false,
            confirm_delete: true,
            thumbnails: true,
            remember_layouts: true,
            restore_tabs: false,
            tray: false,
            global_shortcut: false,
            dual_pane: false,
            window_mode: "remember".into(),
            win_w: 1120.0,
            win_h: 720.0,
            cols: vec!["modified".into(), "type".into(), "size".into()],
            col_w,
            pinned: vec![],
            recent: vec![],
            frequent: HashMap::new(),
            tags: HashMap::new(),
            tag_names: HashMap::new(),
            folder_styles: HashMap::new(),
            search_history: vec![],
            saved_searches: vec![],
            layouts: HashMap::new(),
            session: vec![],
            session_active: 0,
        }
    }
}

pub fn config_dir() -> PathBuf {
    let d = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("FluentFile");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Settings {
    pub fn load() -> Settings {
        let p = config_dir().join("settings.json");
        let mut s: Settings = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.ui_font = s.ui_font.clamp(11, 20);
        s.list_font = s.list_font.clamp(11, 22);
        s.sidebar_w = s.sidebar_w.clamp(180.0, 420.0);
        s
    }
    pub fn save(&self) {
        let p = config_dir().join("settings.json");
        if let Ok(t) = serde_json::to_string(self) {
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }
    pub fn col_on(&self, id: &str) -> bool {
        self.cols.iter().any(|c| c == id)
    }
    pub fn menu_on(&self, id: &str, def: bool) -> bool {
        self.menu.get(id).copied().unwrap_or(def)
    }
}

pub fn pk(p: &str) -> String {
    if cfg!(windows) { p.to_lowercase() } else { p.to_string() }
}
