//! Application state: the current folder, loading, caches and the view transform.
mod commands;

use crate::{
    filesystem::{explorer, watcher::FolderWatcher},
    i18n::t,
    imaging::{
        cache::Lru,
        decoder::{self, Decoded, LoadError},
        edit::Edit,
        metadata::{self, Metadata},
    },
    settings::{Config, Favorites, ZoomDefault},
    theme,
};
use gpui_kit::{
    component::{
        input::InputState,
        slider::{SliderEvent, SliderState},
    },
    *,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

pub const MIN_ZOOM: f32 = 0.02;
pub const MAX_ZOOM: f32 = 32.0;
const THUMB_WORKERS: usize = 3;
pub const THUMB_EDGE: u32 = 160;

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    None,
    Info,
    Edit,
}

pub enum Modal {
    Settings,
    Help,
    Rename(Entity<InputState>),
}

#[derive(Clone, Copy)]
pub enum CropHandle {
    Move,
    Corner(usize),
}

pub struct CropState {
    pub rect: [f32; 4],
    /// Width / height in pixels, `None` for free form.
    pub ratio: Option<f32>,
    /// Handle being dragged, pointer position and rectangle at drag start.
    pub drag: Option<(CropHandle, Point<Pixels>, [f32; 4])>,
}

pub struct Toast {
    pub text: SharedString,
    pub error: bool,
    id: u64,
}

pub struct Preview {
    pub path: PathBuf,
    pub edit: Edit,
    pub image: Arc<RenderImage>,
}

type Stamp = Option<SystemTime>;

fn stamp(p: &Path) -> Stamp {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub struct RsPhotos {
    pub config: Config,
    pub favorites: Favorites,
    pub focus: FocusHandle,
    pub files: Vec<PathBuf>,
    pub index: usize,
    pub folder: Option<PathBuf>,
    pub favorites_only: bool,
    pub scanning: bool,
    watcher: Option<FolderWatcher>,

    pub cache: Lru<PathBuf, (Arc<Decoded>, Stamp)>,
    pub errors: HashMap<PathBuf, LoadError>,
    loading: HashSet<PathBuf>,
    pub thumbs: Lru<PathBuf, (Arc<RenderImage>, Stamp)>,
    pub thumb_failed: HashSet<PathBuf>,
    thumb_loading: HashSet<PathBuf>,
    /// Textures to release from the GPU atlas at the start of the next frame.
    graveyard: Vec<Arc<RenderImage>>,

    /// `None` follows the default zoom setting; otherwise 1.0 is one image pixel per screen pixel.
    pub zoom: Option<f32>,
    pub pan: Point<Pixels>,
    pub drag_from: Option<Point<Pixels>>,
    pub viewport: Bounds<Pixels>,
    pub scale_factor: f32,

    pub strip_width: f32,
    pub strip_offset: f32,
    pub strip_target: f32,
    pub strip_follow: bool,

    pub panel: Panel,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
    pub busy: Option<SharedString>,
    pub metadata: Option<(PathBuf, Metadata)>,
    metadata_loading: Option<PathBuf>,

    pub edits: HashMap<PathBuf, Edit>,
    pub preview: Option<Preview>,
    preview_busy: bool,
    pub crop: Option<CropState>,
    pub sliders: [Entity<SliderState>; 5],
    slider_path: Option<PathBuf>,
    /// Neighbours are requested once per picture, so large ones cannot evict each other forever.
    preloaded_for: Option<PathBuf>,
    title: String,

    pub controls_visible: bool,
    controls_ticket: u64,
    allow_close: bool,
    _subscriptions: Vec<Subscription>,
}

impl RsPhotos {
    pub fn new(config: Config, startup: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::apply(&config, window, cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let sliders: [Entity<SliderState>; 5] =
            std::array::from_fn(|_| cx.new(|_| SliderState::new().min(-100.).max(100.).step(1.).default_value(0.)));
        let mut subscriptions = Vec::new();
        for (i, slider) in sliders.iter().enumerate() {
            subscriptions.push(cx.subscribe(slider, move |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event else { return };
                let value = value.end();
                this.edit_current(|e| match i {
                    0 => e.brightness = value,
                    1 => e.contrast = value,
                    2 => e.saturation = value,
                    3 => e.exposure = value,
                    _ => e.temperature = value,
                });
                cx.notify();
            }));
        }
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            theme::apply(&this.config, window, cx);
        }));
        subscriptions.push(cx.observe_window_bounds(window, |this, window, _| {
            if window.is_fullscreen() {
                return;
            }
            this.config.maximized = window.is_maximized();
            if !this.config.maximized {
                let b = window.bounds();
                this.config.window = Some([
                    b.origin.x.into(),
                    b.origin.y.into(),
                    b.size.width.into(),
                    b.size.height.into(),
                ]);
            }
        }));
        subscriptions.push(cx.on_app_quit(|this, _| {
            this.config.save();
            async {}
        }));

        // Closing with unsaved edits asks first.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.should_close(window, cx))
                .unwrap_or(true)
        });

        // Poll the folder watcher.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(600)).await;
                let alive = this.update(cx, |this, cx| {
                    if this.watcher.as_ref().is_some_and(FolderWatcher::changed) && !this.favorites_only {
                        this.rescan(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let last = config.remember_folder.then(|| config.last_folder.clone()).flatten();
        let mut this = Self {
            config,
            favorites: Favorites::load(),
            focus,
            files: Vec::new(),
            index: 0,
            folder: None,
            favorites_only: false,
            scanning: false,
            watcher: None,
            cache: Lru::new(),
            errors: HashMap::new(),
            loading: HashSet::new(),
            thumbs: Lru::new(),
            thumb_failed: HashSet::new(),
            thumb_loading: HashSet::new(),
            graveyard: Vec::new(),
            zoom: None,
            pan: Point::default(),
            drag_from: None,
            viewport: Bounds::default(),
            scale_factor: 1.0,
            strip_width: 0.0,
            strip_offset: 0.0,
            strip_target: 0.0,
            strip_follow: true,
            panel: Panel::None,
            modal: None,
            toast: None,
            busy: None,
            metadata: None,
            metadata_loading: None,
            edits: HashMap::new(),
            preview: None,
            preview_busy: false,
            crop: None,
            sliders,
            slider_path: None,
            preloaded_for: None,
            title: String::new(),
            controls_visible: true,
            controls_ticket: 0,
            allow_close: false,
            _subscriptions: subscriptions,
        };
        if let Some(path) = startup.or(last.filter(|p| p.is_dir())) {
            this.open_path(path, cx);
        }
        this
    }

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.config.save();
        if self.allow_close || self.edits.values().all(Edit::is_identity) {
            return true;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            t("Discard unsaved edits?", "Bỏ các chỉnh sửa chưa lưu?"),
            Some(t("Use Save As to keep them.", "Dùng “Lưu thành” để giữ lại.")),
            &[t("Discard", "Bỏ"), t("Cancel", "Huỷ")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update_in(cx, |this, window, _| {
                    this.allow_close = true;
                    window.remove_window();
                })
                .ok();
            }
        })
        .detach();
        false
    }

    pub fn current(&self) -> Option<&PathBuf> {
        self.files.get(self.index)
    }

    pub fn decoded(&self) -> Option<Arc<Decoded>> {
        Some(self.cache.get(self.current()?)?.0.clone())
    }

    pub fn current_edit(&self) -> Edit {
        self.current()
            .and_then(|p| self.edits.get(p))
            .copied()
            .unwrap_or_default()
    }

    pub fn edit_current(&mut self, change: impl FnOnce(&mut Edit)) {
        let Some(path) = self.current().cloned() else { return };
        let edit = self.edits.entry(path.clone()).or_default();
        change(edit);
        if edit.is_identity() {
            self.edits.remove(&path);
        }
    }

    /// Open a file (browsing its folder) or a folder.
    pub fn open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let (folder, selected) = if path.is_dir() {
            (path, None)
        } else {
            let Some(parent) = path.parent() else { return };
            (parent.to_path_buf(), Some(path))
        };
        self.favorites_only = false;
        // Show the requested file at once; the rest of the folder follows.
        self.files = selected.iter().cloned().collect();
        self.index = 0;
        self.folder = Some(folder.clone());
        self.watcher = FolderWatcher::new(&folder);
        self.config.last_folder = Some(folder);
        self.config.save();
        self.clear_thumbs();
        self.reset_view();
        self.rescan(cx);
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else { return };
        self.scanning = true;
        cx.spawn(async move |this, cx| {
            let dir = folder.clone();
            let files = cx
                .background_executor()
                .spawn(async move { explorer::scan_folder(&dir) })
                .await;
            this.update(cx, |this, cx| {
                if this.folder.as_ref() == Some(&folder) && !this.favorites_only {
                    this.replace_files(files);
                    this.scanning = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn replace_files(&mut self, mut files: Vec<PathBuf>) {
        let current = self.current().cloned();
        if let Some(c) = &current {
            // A file opened explicitly stays listed even with an unusual extension.
            if c.is_file() && c.parent() == self.folder.as_deref() && !files.contains(c) {
                files.push(c.clone());
            }
            // Drop stale pixels if the file was rewritten by another program.
            if self.cache.get(c).is_some_and(|e| e.1 != stamp(c)) {
                self.forget(&c.clone());
            }
        }
        let stale: Vec<PathBuf> = files
            .iter()
            .filter(|f| self.thumbs.get(f).is_some_and(|e| e.1 != stamp(f)))
            .cloned()
            .collect();
        for f in stale {
            self.graveyard.extend(self.thumbs.remove(&f).map(|t| t.0));
        }
        self.errors.clear();
        self.thumb_failed.clear();
        let position = current.as_ref().and_then(|c| files.iter().position(|f| f == c));
        self.files = files;
        self.index = position.unwrap_or(self.index).min(self.files.len().saturating_sub(1));
        if position.is_none() {
            self.reset_view();
        }
        self.metadata = None;
        self.strip_follow = true;
    }

    /// Discard everything cached about one file.
    pub fn forget(&mut self, path: &PathBuf) {
        if let Some((d, _)) = self.cache.remove(path) {
            self.release(&d);
        }
        self.graveyard.extend(self.thumbs.remove(path).map(|t| t.0));
        self.errors.remove(path);
        if self.preview.as_ref().is_some_and(|p| &p.path == path) {
            self.graveyard.extend(self.preview.take().map(|p| p.image));
        }
        self.metadata = None;
    }

    pub fn clear_thumbs(&mut self) {
        self.graveyard.extend(self.thumbs.drain().into_iter().map(|t| t.0));
        self.thumb_failed.clear();
        self.errors.clear();
    }

    pub fn release(&mut self, d: &Decoded) {
        self.graveyard.push(d.full.clone());
        self.graveyard.extend(d.screen.clone());
    }

    pub fn reset_view(&mut self) {
        self.zoom = None;
        self.pan = Point::default();
        self.drag_from = None;
        self.crop = None;
        self.strip_follow = true;
    }

    pub fn go_to(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.files.len() && index != self.index {
            self.index = index;
            self.reset_view();
            cx.notify();
        }
    }

    pub fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.files.len() as isize;
        if len == 0 {
            return;
        }
        let next = self.index as isize + delta;
        let next = if self.config.wrap_around {
            next.rem_euclid(len)
        } else {
            next.clamp(0, len - 1)
        };
        self.go_to(next as usize, cx);
    }

    /// Size in image pixels of what the viewer is showing.
    pub fn shown_size(&self) -> Option<(u32, u32)> {
        let d = self.decoded()?;
        match &self.preview {
            Some(p) if Some(&p.path) == self.current() => {
                let mut e = p.edit;
                if self.crop.is_some() {
                    e.crop = None;
                }
                Some(e.output_size(d.width, d.height))
            }
            _ => Some((d.width, d.height)),
        }
    }

    pub fn fit_scale(&self, w: u32, h: u32) -> f32 {
        let margin = if self.crop.is_some() { 48. } else { 0. };
        let vw = (f32::from(self.viewport.size.width) - margin).max(1.) * self.scale_factor;
        let vh = (f32::from(self.viewport.size.height) - margin).max(1.) * self.scale_factor;
        (vw / w as f32).min(vh / h as f32)
    }

    pub fn effective_zoom(&self) -> f32 {
        let Some((w, h)) = self.shown_size() else { return 1.0 };
        let fit = self.fit_scale(w, h);
        if self.crop.is_some() {
            return fit.min(1.0);
        }
        self.zoom.unwrap_or(match self.config.zoom_default {
            ZoomDefault::Fit => fit.min(1.0),
            ZoomDefault::Fill => fit,
            ZoomDefault::Actual => 1.0,
        })
    }

    /// On-screen size of the picture.
    pub fn shown_extent(&self) -> Option<Size<Pixels>> {
        let (w, h) = self.shown_size()?;
        let s = self.effective_zoom() / self.scale_factor;
        Some(size(px(w as f32 * s), px(h as f32 * s)))
    }

    /// Keep the picture reachable: it may never be dragged away from the viewport.
    pub fn clamp_pan(&mut self) {
        let Some(extent) = self.shown_extent() else { return };
        let limit = |img: Pixels, view: Pixels| ((img - view) / 2.).max(px(0.));
        let x = limit(extent.width, self.viewport.size.width);
        let y = limit(extent.height, self.viewport.size.height);
        self.pan.x = self.pan.x.max(-x).min(x);
        self.pan.y = self.pan.y.max(-y).min(y);
    }

    /// Zoom keeping the image point under `anchor` (window coordinates) still.
    pub fn zoom_to(&mut self, zoom: f32, anchor: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.decoded().is_none() || self.crop.is_some() {
            return;
        }
        let old = self.effective_zoom();
        let new = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let from_center = anchor.map_or(Point::default(), |a| a - self.viewport.center());
        let k = new / old;
        self.pan = point(
            from_center.x - (from_center.x - self.pan.x) * k,
            from_center.y - (from_center.y - self.pan.y) * k,
        );
        self.zoom = Some(new);
        self.clamp_pan();
        cx.notify();
    }

    pub fn toggle_actual(&mut self, anchor: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.zoom.is_none() {
            self.zoom_to(1.0, anchor, cx);
        } else {
            self.zoom = None;
            self.pan = Point::default();
            cx.notify();
        }
    }

    pub fn toast(&mut self, text: impl Into<SharedString>, error: bool, cx: &mut Context<Self>) {
        let id = self.toast.as_ref().map_or(0, |t| t.id) + 1;
        self.toast = Some(Toast {
            text: text.into(),
            error,
            id,
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(if error { 6 } else { 3 }))
                .await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.id == id) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Show fullscreen controls, then hide them after a short idle time.
    pub fn poke_controls(&mut self, cx: &mut Context<Self>) {
        self.controls_ticket += 1;
        let ticket = self.controls_ticket;
        if !self.controls_visible {
            self.controls_visible = true;
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(2500)).await;
            this.update(cx, |this, cx| {
                if this.controls_ticket == ticket {
                    this.controls_visible = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---- background work ----------------------------------------------------

    fn request(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.cache.contains(&path) || self.errors.contains_key(&path) || !self.loading.insert(path.clone()) {
            return;
        }
        let rotate = self.config.exif_rotate;
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let (result, modified) = cx
                .background_executor()
                .spawn(async move { (decoder::load(&p, rotate), stamp(&p)) })
                .await;
            this.update(cx, |this, cx| {
                this.loading.remove(&path);
                match result {
                    Ok(decoded) => {
                        let cost = decoded.bytes();
                        let keep: Vec<PathBuf> = this.current().cloned().into_iter().collect();
                        let budget = this.config.image_cache_mb * 1024 * 1024;
                        for (old, _) in this
                            .cache
                            .insert(path, (Arc::new(decoded), modified), cost, budget, &keep)
                        {
                            this.release(&old);
                        }
                    }
                    Err(e) => {
                        log::warn!("{}: {e:?}", path.display());
                        this.errors.insert(path, e);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn request_thumb(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        if self.thumb_loading.len() >= THUMB_WORKERS
            || self.thumbs.contains(path)
            || self.thumb_failed.contains(path)
            || !self.thumb_loading.insert(path.clone())
        {
            return;
        }
        let (path, rotate) = (path.clone(), self.config.exif_rotate);
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let (result, modified) = cx
                .background_executor()
                .spawn(async move { (decoder::thumbnail(&p, rotate, THUMB_EDGE), stamp(&p)) })
                .await;
            this.update(cx, |this, cx| {
                this.thumb_loading.remove(&path);
                match result {
                    Ok(image) => {
                        let budget = this.config.thumb_cache_items.max(100);
                        let old = this.thumbs.insert(path, (image, modified), 1, budget, &[]);
                        this.graveyard.extend(old.into_iter().map(|t| t.0));
                    }
                    Err(_) => {
                        this.thumb_failed.insert(path);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Bring loads, previews and panels in line with the current selection.
    pub fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for image in self.graveyard.drain(..) {
            window.drop_image(image).ok();
        }
        self.scale_factor = window.scale_factor();
        let Some(path) = self.current().cloned() else {
            self.set_title("rsphotos".into(), window);
            return;
        };
        self.set_title(format!("{} - rsphotos", explorer::file_name(&path)), window);
        self.cache.touch(&path);
        self.request(path.clone(), cx);

        if self.cache.contains(&path) {
            // Preload neighbours only after the current picture is on screen.
            if self.config.preload && self.files.len() > 1 && self.preloaded_for.as_ref() != Some(&path) {
                self.preloaded_for = Some(path.clone());
                let n = self.files.len();
                for i in [(self.index + 1) % n, (self.index + n - 1) % n] {
                    let p = self.files[i].clone();
                    self.request(p, cx);
                }
            }
            self.sync_preview(&path, cx);
        }
        if self.panel == Panel::Info {
            self.sync_metadata(&path, cx);
        }
        if self.slider_path.as_ref() != Some(&path) {
            self.slider_path = Some(path);
            self.sync_sliders(window, cx);
        }
        self.clamp_pan();
    }

    fn set_title(&mut self, title: String, window: &mut Window) {
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    pub fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let e = self.current_edit();
        let values = [e.brightness, e.contrast, e.saturation, e.exposure, e.temperature];
        for (slider, value) in self.sliders.iter().zip(values) {
            slider.update(cx, |s, cx| s.set_value(value, window, cx));
        }
    }

    fn sync_preview(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        let mut edit = self.current_edit();
        if self.crop.is_some() {
            edit.crop = None;
        }
        if edit.is_identity() {
            self.graveyard.extend(self.preview.take().map(|p| p.image));
            return;
        }
        let up_to_date = self.preview.as_ref().is_some_and(|p| &p.path == path && p.edit == edit);
        if up_to_date || self.preview_busy {
            return;
        }
        let Some(decoded) = self.decoded() else { return };
        self.preview_busy = true;
        let path = path.clone();
        cx.spawn(async move |this, cx| {
            let image = cx
                .background_executor()
                .spawn(async move {
                    let mut pixels = decoded.rgba()?;
                    let mut plain = edit;
                    plain.reset_adjustments();
                    // Colour work runs on a smaller copy so sliders stay responsive.
                    if plain != edit && pixels.width().max(pixels.height()) > 2048 {
                        let k = 2048.0 / pixels.width().max(pixels.height()) as f32;
                        pixels = image::imageops::thumbnail(
                            &pixels,
                            ((pixels.width() as f32 * k) as u32).max(1),
                            ((pixels.height() as f32 * k) as u32).max(1),
                        );
                    }
                    Some(decoder::to_render(edit.apply(pixels, true)))
                })
                .await;
            this.update(cx, |this, cx| {
                this.preview_busy = false;
                if let Some(image) = image {
                    let old = this.preview.replace(Preview { path, edit, image });
                    this.graveyard.extend(old.map(|p| p.image));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sync_metadata(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        let (w, h) = self.decoded().map_or((0, 0), |d| (d.width, d.height));
        let fresh = self
            .metadata
            .as_ref()
            .is_some_and(|(p, m)| p == path && (w == 0 || m.sections.iter().any(|s| s.0 == t("Image", "Hình ảnh"))));
        if fresh || self.metadata_loading.is_some() {
            return;
        }
        self.metadata_loading = Some(path.clone());
        let path = path.clone();
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let data = cx
                .background_executor()
                .spawn(async move { metadata::read(&p, w, h) })
                .await;
            this.update(cx, |this, cx| {
                this.metadata_loading = None;
                this.metadata = Some((path, data));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
