//! Window layout and action wiring.
mod context_menu;
mod dialogs;
mod filmstrip;
mod sidebar;
mod titlebar;
mod toolbar;
mod viewer;

use crate::{
    app::{MAX_ZOOM, MIN_ZOOM, Modal, Panel, RsPhotos},
    i18n::t,
    platform,
    settings::ZoomDefault,
    shortcuts::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        spinner::Spinner,
        v_flex,
    },
    *,
};

/// Ghost icon button with a tooltip, used across the chrome.
pub(crate) fn icon_button(id: &'static str, icon: IconName, tip: &'static str) -> Button {
    Button::new(id).ghost().icon(icon).tooltip(tip).accessibility_label(tip)
}

macro_rules! on {
    ($el:expr, $cx:expr, $action:ty, |$this:ident, $window:ident, $c:ident| $body:expr) => {
        $el.on_action($cx.listener(|$this, _: &$action, $window, $c| {
            let _ = &$window;
            $body
        }))
    };
}

impl RsPhotos {
    fn bind_actions(&self, el: Div, cx: &mut Context<Self>) -> Div {
        let el = on!(el, cx, Prev, |this, w, cx| this.step(-1, cx));
        let el = on!(el, cx, Next, |this, w, cx| this.step(1, cx));
        let el = on!(el, cx, ZoomIn, |this, w, cx| this.zoom_to(
            (this.effective_zoom() * 1.25).min(MAX_ZOOM),
            None,
            cx
        ));
        let el = on!(el, cx, ZoomOut, |this, w, cx| this.zoom_to(
            (this.effective_zoom() / 1.25).max(MIN_ZOOM),
            None,
            cx
        ));
        let el = on!(el, cx, Fit, |this, w, cx| {
            if let Some((iw, ih)) = this.shown_size() {
                let fit = this.fit_scale(iw, ih);
                // Follow window resizes when the default zoom already means "fit".
                this.zoom = (this.config.zoom_default != ZoomDefault::Fit).then_some(fit);
                this.pan = Point::default();
                cx.notify();
            }
        });
        let el = on!(el, cx, ActualSize, |this, w, cx| this.zoom_to(1.0, None, cx));
        let el = on!(el, cx, ToggleFullscreen, |this, w, cx| {
            w.toggle_fullscreen();
            this.poke_controls(cx);
        });
        let el = on!(el, cx, Cancel, |this, w, cx| this.cancel(w, cx));
        let el = on!(el, cx, Confirm, |this, w, cx| match this.modal {
            Some(Modal::Rename(_)) => this.finish_rename(w, cx),
            Some(_) => this.close_modal(w, cx),
            None => this.apply_crop(cx),
        });
        let el = on!(el, cx, OpenFile, |this, w, cx| this.pick(false, w, cx));
        let el = on!(el, cx, OpenFolder, |this, w, cx| this.pick(true, w, cx));
        let el = on!(el, cx, CopyImage, |this, w, cx| this.copy_image(cx));
        let el = on!(el, cx, CopyPath, |this, w, cx| this.copy_path(cx));
        let el = on!(el, cx, ToggleInfo, |this, w, cx| this.toggle_panel(Panel::Info, cx));
        let el = on!(el, cx, ToggleEdit, |this, w, cx| this.toggle_panel(Panel::Edit, cx));
        let el = on!(el, cx, Delete, |this, w, cx| this.delete(w, cx));
        let el = on!(el, cx, RotateRight, |this, w, cx| {
            this.edit_current(|e| e.rotate_right());
            this.zoom = None;
            cx.notify();
        });
        let el = on!(el, cx, RotateLeft, |this, w, cx| {
            this.edit_current(|e| e.rotate_left());
            this.zoom = None;
            cx.notify();
        });
        let el = on!(el, cx, ToggleFilmstrip, |this, w, cx| {
            this.config.show_filmstrip = !this.config.show_filmstrip;
            this.config.save();
            this.strip_follow = true;
            cx.notify();
        });
        let el = on!(el, cx, ToggleFavorite, |this, w, cx| this.toggle_favorite(cx));
        let el = on!(el, cx, ShowFavorites, |this, w, cx| this.show_favorites(cx));
        let el = on!(el, cx, Rename, |this, w, cx| this.begin_rename(w, cx));
        let el = on!(el, cx, MoveTo, |this, w, cx| this.move_to_folder(w, cx));
        let el = on!(el, cx, SaveAs, |this, w, cx| this.save_as(w, cx));
        let el = on!(el, cx, Reveal, |this, w, cx| if let Some(p) = this.current() {
            cx.reveal_path(p);
        });
        let el = on!(
            el,
            cx,
            OpenWith,
            |this, w, cx| if let Some(p) = this.current().cloned() {
                this.shell(platform::open_with(&p), cx);
            }
        );
        let el = on!(
            el,
            cx,
            Properties,
            |this, w, cx| if let Some(p) = this.current().cloned() {
                this.shell(platform::show_properties(&p), cx);
            }
        );
        let el = on!(el, cx, SetWallpaper, |this, w, cx| this.set_wallpaper(cx));
        let el = on!(el, cx, OpenSettings, |this, w, cx| {
            this.modal = Some(Modal::Settings);
            cx.notify();
        });
        on!(el, cx, ShowHelp, |this, w, cx| {
            this.modal = Some(Modal::Help);
            cx.notify();
        })
    }

    fn status_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let chip = || {
            h_flex()
                .gap_2()
                .px_3()
                .py_1p5()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_sm()
        };
        v_flex()
            .absolute()
            .top_3()
            .left_0()
            .right_0()
            .items_center()
            .gap_2()
            .when_some(self.busy.clone(), |el, label| {
                el.child(chip().child(Spinner::new().small()).child(label))
            })
            .when_some(self.toast.as_ref(), |el, toast| {
                let (icon, color) = if toast.error {
                    (IconName::CircleAlert, theme.danger)
                } else {
                    (IconName::CircleCheck, theme.primary)
                };
                el.child(
                    chip()
                        .child(Icon::new(icon).text_color(color))
                        .child(toast.text.clone()),
                )
            })
    }

    fn fullscreen_overlay(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let position = format!("{} / {}", self.index + 1, self.files.len().max(1));
        v_flex().absolute().bottom_5().left_0().right_0().items_center().child(
            h_flex()
                .occlude()
                .gap_1()
                .p_1()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover.opacity(0.92))
                .shadow_lg()
                .child(
                    icon_button("fs-prev", IconName::ChevronLeft, t("Previous", "Trước"))
                        .disabled(self.files.len() < 2)
                        .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                )
                .child(div().px_2().text_sm().child(position))
                .child(
                    icon_button("fs-next", IconName::ChevronRight, t("Next", "Sau"))
                        .disabled(self.files.len() < 2)
                        .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                )
                .child(
                    icon_button(
                        "fs-exit",
                        IconName::Minimize,
                        t("Exit fullscreen (Esc)", "Thoát toàn màn hình (Esc)"),
                    )
                    .on_click(|_, window, _| window.toggle_fullscreen()),
                ),
        )
    }
}

impl Render for RsPhotos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        let fullscreen = window.is_fullscreen();
        let has_files = !self.files.is_empty();

        let stage = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.viewer(fullscreen, cx))
                    .child(self.status_chips(cx))
                    .when(fullscreen && self.controls_visible && has_files, |el| {
                        el.child(self.fullscreen_overlay(cx))
                    }),
            )
            .when(!fullscreen && has_files, |el| el.child(self.toolbar(cx)))
            .when(
                !fullscreen && self.config.show_filmstrip && self.files.len() > 1,
                |el| el.child(self.filmstrip(window, cx)),
            );

        let root = div()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .key_context(if self.modal.is_some() { DIALOG } else { VIEWER })
            .on_mouse_move(cx.listener(|this, _, window, cx| {
                if window.is_fullscreen() {
                    this.poke_controls(cx);
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(p) = paths.paths().first() {
                    this.open_path(p.clone(), cx);
                    window.activate_window();
                }
            }));

        self.bind_actions(root, cx)
            .child(
                v_flex()
                    .size_full()
                    .when(!fullscreen, |el| el.child(self.titlebar(cx)))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .items_stretch()
                            .child(stage)
                            .when(!fullscreen && has_files && self.panel != Panel::None, |el| {
                                el.child(self.sidebar(cx))
                            }),
                    ),
            )
            .when(self.modal.is_some(), |el| el.child(self.dialog(cx)))
    }
}
