//! User commands: opening, file operations, export and Windows integration.
use super::{CropState, Modal, Panel, RsPhotos};
use crate::{
    filesystem::explorer::{self, file_name},
    i18n::t,
    imaging::{decoder, edit},
    platform,
    settings::data_dir,
};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use image::RgbaImage;
use std::path::PathBuf;

impl RsPhotos {
    /// Ask for a file or folder with the native dialog.
    pub fn pick(&mut self, folders: bool, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: false,
            prompt: Some(t("Open", "Mở").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.open_path(path, cx)).ok();
            }
        })
        .detach();
    }

    /// Run slow work off the UI thread, showing a progress chip and then the outcome.
    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label.into());
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(value) => done(this, value, cx),
                    Err(e) => this.toast(format!("{e}"), true, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The current picture at full resolution with its edits applied.
    fn rendered_job(&self) -> Option<impl FnOnce() -> anyhow::Result<RgbaImage> + Send + 'static + use<>> {
        let path = self.current()?.clone();
        let edit = self.current_edit();
        let rotate = self.config.exif_rotate;
        Some(move || {
            let img = decoder::decode_full(&path, rotate).map_err(|e| anyhow::anyhow!("{e:?}"))?;
            Ok(edit.apply(img.into_rgba8(), true))
        })
    }

    pub fn copy_image(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.rendered_job() else { return };
        self.run(
            t("Copying…", "Đang chép…"),
            move || platform::copy_image(&job()?),
            |this, _, cx| this.toast(t("Image copied", "Đã chép ảnh"), false, cx),
            cx,
        );
    }

    pub fn copy_path(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.current() else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
        self.toast(t("Path copied", "Đã chép đường dẫn"), false, cx);
    }

    pub fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current().cloned() else { return };
        let Some(job) = self.rendered_job() else { return };
        let ext = match explorer::extension(&path).as_str() {
            e @ ("jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff") => e.to_string(),
            _ => "png".to_string(),
        };
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = path.parent().map(PathBuf::from).unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&dir, Some(&format!("{stem}-edited.{ext}")));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(target))) = chosen.await else { return };
            this.update(cx, |this, cx| {
                let saved = target.clone();
                this.run(
                    t("Saving…", "Đang lưu…"),
                    move || edit::export(job()?, &target),
                    move |this, _, cx| {
                        if saved == path {
                            // The edits are now part of the file.
                            this.edits.remove(&path);
                        }
                        this.forget(&saved);
                        this.toast(format!("{} {}", t("Saved", "Đã lưu"), file_name(&saved)), false, cx);
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    pub fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current().cloned() else { return };
        let answer = self.config.confirm_delete.then(|| {
            window.prompt(
                PromptLevel::Warning,
                t("Move to the Recycle Bin?", "Chuyển vào Thùng rác?"),
                Some(&file_name(&path)),
                &[t("Delete", "Xoá"), t("Cancel", "Huỷ")],
                cx,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Some(answer) = answer
                && answer.await != Ok(0)
            {
                return;
            }
            this.update(cx, |this, cx| {
                let target = path.clone();
                this.run(
                    t("Deleting…", "Đang xoá…"),
                    move || platform::recycle(&target),
                    move |this, _, cx| {
                        this.favorites.remove(&path);
                        this.remove_from_list(&path);
                        this.toast(t("Moved to the Recycle Bin", "Đã chuyển vào Thùng rác"), false, cx);
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    fn remove_from_list(&mut self, path: &PathBuf) {
        let Some(i) = self.files.iter().position(|f| f == path) else {
            return;
        };
        self.files.remove(i);
        if i < self.index {
            self.index -= 1;
        }
        self.index = self.index.min(self.files.len().saturating_sub(1));
        self.edits.remove(path);
        self.forget(path);
        self.reset_view();
    }

    pub fn move_to_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current().cloned() else { return };
        let dirs = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Move here", "Chuyển vào đây").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(dirs))) = dirs.await else { return };
            let Some(dir) = dirs.into_iter().next() else { return };
            this.update(cx, |this, cx| {
                let source = path.clone();
                this.run(
                    t("Moving…", "Đang chuyển…"),
                    move || explorer::move_to(&source, &dir),
                    move |this, target, cx| {
                        this.favorites.relocate(&path, &target);
                        this.remove_from_list(&path);
                        this.toast(t("File moved", "Đã chuyển tệp"), false, cx);
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    pub fn begin_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.current().map(|p| file_name(p)) else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |i, cx| i.focus(window, cx));
        cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.finish_rename(window, cx);
            }
        })
        .detach();
        self.modal = Some(Modal::Rename(input));
        cx.notify();
    }

    pub fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::Rename(input)) = &self.modal else {
            return;
        };
        let name = input.read(cx).value().to_string();
        let Some(path) = self.current().cloned() else { return };
        match explorer::rename(&path, &name) {
            Ok(target) => {
                self.forget(&path);
                self.favorites.relocate(&path, &target);
                if let Some(e) = self.edits.remove(&path) {
                    self.edits.insert(target.clone(), e);
                }
                self.files[self.index] = target;
                self.close_modal(window, cx);
            }
            Err(e) => self.toast(e.to_string(), true, cx),
        }
    }

    pub fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn set_wallpaper(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.rendered_job() else { return };
        self.run(
            t("Setting wallpaper…", "Đang đặt hình nền…"),
            move || {
                // A private BMP copy works for every source format and survives moves.
                let dir = data_dir();
                std::fs::create_dir_all(&dir)?;
                let file = dir.join("wallpaper.bmp");
                edit::export(job()?, &file)?;
                platform::set_wallpaper(&file)
            },
            |this, _, cx| this.toast(t("Wallpaper set", "Đã đặt hình nền"), false, cx),
            cx,
        );
    }

    /// Report the outcome of a quick shell call.
    pub fn shell(&mut self, result: anyhow::Result<()>, cx: &mut Context<Self>) {
        if let Err(e) = result {
            self.toast(e.to_string(), true, cx);
        }
    }

    pub fn toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.current().cloned() else { return };
        let added = self.favorites.toggle(&path);
        if !added && self.favorites_only {
            self.remove_from_list(&path);
        }
        cx.notify();
    }

    pub fn show_favorites(&mut self, cx: &mut Context<Self>) {
        if self.favorites_only {
            self.favorites_only = false;
            self.rescan(cx);
            return;
        }
        let (found, missing) = self.favorites.existing();
        if found.is_empty() {
            self.toast(
                t("No favorites yet (press F)", "Chưa có ảnh yêu thích (nhấn F)"),
                false,
                cx,
            );
            return;
        }
        self.favorites_only = true;
        self.scanning = false;
        self.files = found;
        self.index = 0;
        self.reset_view();
        if missing > 0 {
            self.toast(
                format!(
                    "{missing} {}",
                    t("favorites are missing", "ảnh yêu thích không còn ở chỗ cũ")
                ),
                true,
                cx,
            );
        }
        cx.notify();
    }

    pub fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = if self.panel == panel { Panel::None } else { panel };
        self.crop = None;
        cx.notify();
    }

    pub fn start_crop(&mut self, cx: &mut Context<Self>) {
        if self.decoded().is_none() {
            return;
        }
        let rect = self.current_edit().crop.unwrap_or([0.05, 0.05, 0.9, 0.9]);
        self.panel = Panel::Edit;
        self.crop = Some(CropState {
            rect,
            ratio: None,
            drag: None,
        });
        self.zoom = None;
        self.pan = Point::default();
        cx.notify();
    }

    pub fn set_crop_ratio(&mut self, ratio: Option<f32>, cx: &mut Context<Self>) {
        let Some((w, h)) = self.shown_size() else { return };
        let Some(crop) = &mut self.crop else { return };
        crop.ratio = ratio;
        if let Some(r) = ratio {
            // Largest centred rectangle of that shape, at 90%.
            let k = r * h as f32 / w as f32; // width / height in fraction space
            let (mut cw, mut ch) = (0.9, 0.9 / k);
            if ch > 0.9 {
                (cw, ch) = (0.9 * k, 0.9);
            }
            crop.rect = [(1.0 - cw) / 2.0, (1.0 - ch) / 2.0, cw, ch];
        }
        cx.notify();
    }

    pub fn apply_crop(&mut self, cx: &mut Context<Self>) {
        if let Some(crop) = self.crop.take() {
            let r = crop.rect;
            let full = r[2] > 0.999 && r[3] > 0.999;
            self.edit_current(|e| e.crop = (!full).then_some(r));
            self.reset_view();
            cx.notify();
        }
    }

    /// Escape: close the top-most thing first.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal.is_some() {
            self.close_modal(window, cx);
        } else if self.crop.take().is_some() {
            cx.notify();
        } else if window.is_fullscreen() {
            window.toggle_fullscreen();
        } else if self.panel != Panel::None {
            self.panel = Panel::None;
            cx.notify();
        }
    }
}
