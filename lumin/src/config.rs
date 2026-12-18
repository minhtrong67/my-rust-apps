use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    pub hidden: bool,
    pub theme: String,
    pub bg: String,
    pub fg: String,
    pub width: u32,
    pub height: u32,
    pub anim: u32,
    pub sound: bool,
    pub clipboard: bool,
    pub shortcuts: String,
    pub font: String,
    pub font_size: u32,
    pub radius: u32,
    pub show_path: bool,
    pub hide_blur: bool,
    pub accent: String,
    pub max_results: usize,
}

impl Default for Config {
    fn default() -> Self {
        let mut roots: Vec<String> = ('C'..='Z').map(|d| format!("{d}:\\"))
            .filter(|d| PathBuf::from(d).exists()).collect();
        for var in ["APPDATA", "PROGRAMDATA"] {
            if let Ok(p) = env::var(var) { roots.push(format!("{p}\\Microsoft\\Windows\\Start Menu")); }
        }
        let excludes = ["Windows", "$Recycle.Bin", "System Volume Information", "AppData", "ProgramData", "node_modules", "target"]
            .map(String::from).to_vec();
        Self { roots, excludes, hidden: false, theme: "Tối".into(), bg: "#1f2228".into(), fg: "#f1f3f7".into(), width: 680, height: 460, anim: 120, sound: false, clipboard: true, shortcuts: "github=https://github.com".into(), font: "Segoe UI Variable Text".into(), font_size: 15, radius: 10, show_path: true, hide_blur: true, accent: "#4f8cff".into(), max_results: 30 }
    }
}

fn file() -> PathBuf { dirs::config_dir().unwrap_or_default().join("Lumin").join("config.json") }

impl Config {
    pub fn load() -> Self {
        fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let f = file();
        if let Some(d) = f.parent() { let _ = fs::create_dir_all(d); }
        if let Ok(b) = serde_json::to_vec_pretty(self) { let _ = fs::write(f, b); }
    }
}
