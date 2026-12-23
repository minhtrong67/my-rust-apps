use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Backdrop {
    Solid,
    Mica,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ZoomDefault {
    Fit,
    Fill,
    Actual,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum WheelMode {
    Zoom,
    Navigate,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum OpenMode {
    Windowed,
    Maximized,
    Fullscreen,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Language {
    System,
    English,
    Vietnamese,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeChoice,
    pub accent: u32,
    pub backdrop: Backdrop,
    pub language: Language,
    pub zoom_default: ZoomDefault,
    pub wheel: WheelMode,
    pub show_filmstrip: bool,
    pub show_nav_arrows: bool,
    pub exif_rotate: bool,
    pub wrap_around: bool,
    pub thumb_cache_items: usize,
    pub image_cache_mb: usize,
    pub preload: bool,
    pub remember_folder: bool,
    pub confirm_delete: bool,
    pub open_mode: OpenMode,
    pub last_folder: Option<PathBuf>,
    /// x, y, width, height in logical pixels
    pub window: Option<[f32; 4]>,
    pub maximized: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            accent: 0x0F6CBD,
            backdrop: Backdrop::Solid,
            language: Language::System,
            zoom_default: ZoomDefault::Fit,
            wheel: WheelMode::Zoom,
            show_filmstrip: true,
            show_nav_arrows: true,
            exif_rotate: true,
            wrap_around: true,
            thumb_cache_items: 600,
            image_cache_mb: 512,
            preload: true,
            remember_folder: true,
            confirm_delete: true,
            open_mode: OpenMode::Windowed,
            last_folder: None,
            window: None,
            maximized: false,
        }
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("rsphotos")
}

/// Write through a temporary file so a crash never leaves a half-written JSON file.
fn write_json(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

impl Config {
    pub fn load() -> Self {
        fs::read(data_dir().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Err(e) = write_json(&data_dir().join("config.json"), self) {
            log::warn!("could not save config: {e}");
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Favorites {
    paths: BTreeSet<PathBuf>,
}

impl Favorites {
    pub fn load() -> Self {
        fs::read(data_dir().join("favorites.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Err(e) = write_json(&data_dir().join("favorites.json"), self) {
            log::warn!("could not save favorites: {e}");
        }
    }
    pub fn contains(&self, p: &Path) -> bool {
        self.paths.contains(p)
    }
    pub fn toggle(&mut self, p: &Path) -> bool {
        let added = !self.paths.remove(p);
        if added {
            self.paths.insert(p.to_path_buf());
        }
        self.save();
        added
    }
    /// Keep a favorite attached to a file that was renamed or moved by the app.
    pub fn relocate(&mut self, from: &Path, to: &Path) {
        if self.paths.remove(from) {
            self.paths.insert(to.to_path_buf());
            self.save();
        }
    }
    pub fn remove(&mut self, p: &Path) {
        if self.paths.remove(p) {
            self.save();
        }
    }
    /// Favorites that still exist on disk. Missing ones are kept: a drive may be unplugged.
    pub fn existing(&self) -> (Vec<PathBuf>, usize) {
        let found: Vec<_> = self.paths.iter().filter(|p| p.is_file()).cloned().collect();
        let missing = self.paths.len() - found.len();
        (found, missing)
    }
}
