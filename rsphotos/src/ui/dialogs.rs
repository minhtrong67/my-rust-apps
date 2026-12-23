//! Modal cards: settings, shortcut help and rename.
use super::icon_button;
use crate::{
    app::{Modal, RsPhotos},
    i18n::{self, t},
    platform,
    settings::*,
    shortcuts, theme,
};
use gpui_kit::assets::IconName;
use gpui_kit::{
    component::{
        ActiveTheme, Selectable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        switch::Switch,
        v_flex,
    },
    *,
};

type Set = fn(&mut Config);

impl RsPhotos {
    fn change(&mut self, apply: impl FnOnce(&mut Config), window: &mut Window, cx: &mut Context<Self>) {
        let before = (self.config.exif_rotate, self.config.zoom_default);
        apply(&mut self.config);
        i18n::set_language(self.config.language);
        theme::apply(&self.config, window, cx);
        if before.0 != self.config.exif_rotate {
            for d in self.cache.drain() {
                self.release(&d.0);
            }
            self.clear_thumbs();
        }
        if before.1 != self.config.zoom_default {
            self.zoom = None;
        }
        self.metadata = None;
        self.config.save();
        cx.notify();
    }

    fn row(&self, label: &'static str, control: impl IntoElement) -> Div {
        h_flex()
            .justify_between()
            .gap_3()
            .py_1()
            .child(div().text_sm().child(label))
            .child(control)
    }

    /// Segmented choice.
    fn choice(&self, id: &'static str, options: Vec<(&'static str, bool, Set)>, cx: &mut Context<Self>) -> Div {
        h_flex()
            .gap_1()
            .flex_wrap()
            .justify_end()
            .children(options.into_iter().enumerate().map(|(i, (label, on, set))| {
                let button = Button::new((id, i)).small().label(label).selected(on);
                let button = if on { button.primary() } else { button.outline() };
                button.on_click(cx.listener(move |this, _, w, cx| this.change(set, w, cx)))
            }))
    }

    fn toggle(&self, id: &'static str, on: bool, set: fn(&mut Config, bool), cx: &mut Context<Self>) -> Switch {
        Switch::new(id)
            .checked(on)
            .on_click(cx.listener(move |this, value: &bool, w, cx| {
                let value = *value;
                this.change(move |c| set(c, value), w, cx)
            }))
    }

    fn settings_body(&self, cx: &mut Context<Self>) -> Div {
        let c = self.config.clone();
        let section = |title: &'static str, cx: &App| {
            div()
                .mt_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().primary)
                .child(title)
        };

        let accents = h_flex().gap_1p5().children(theme::ACCENTS.iter().map(|&color| {
            div()
                .id(("accent", color as usize))
                .size_6()
                .rounded_full()
                .bg(rgb(color))
                .cursor_pointer()
                .border_2()
                .border_color(if c.accent == color {
                    cx.theme().foreground
                } else {
                    transparent_black()
                })
                .on_click(cx.listener(move |this, _, w, cx| this.change(move |c| c.accent = color, w, cx)))
        }));

        v_flex()
            .child(section(t("Appearance", "Giao diện"), cx))
            .child(self.row(
                t("Theme", "Chủ đề"),
                self.choice(
                    "theme",
                    vec![
                        (t("System", "Hệ thống"), c.theme == ThemeChoice::System, |c| {
                            c.theme = ThemeChoice::System
                        }),
                        (t("Light", "Sáng"), c.theme == ThemeChoice::Light, |c| {
                            c.theme = ThemeChoice::Light
                        }),
                        (t("Dark", "Tối"), c.theme == ThemeChoice::Dark, |c| {
                            c.theme = ThemeChoice::Dark
                        }),
                    ],
                    cx,
                ),
            ))
            .child(self.row(t("Accent color", "Màu nhấn"), accents))
            .child(self.row(
                t("Window background", "Nền cửa sổ"),
                self.choice(
                    "backdrop",
                    vec![
                        (t("Solid", "Đặc"), c.backdrop == Backdrop::Solid, |c| {
                            c.backdrop = Backdrop::Solid
                        }),
                        ("Mica", c.backdrop == Backdrop::Mica, |c| c.backdrop = Backdrop::Mica),
                    ],
                    cx,
                ),
            ))
            .child(self.row(
                t("Language", "Ngôn ngữ"),
                self.choice(
                    "lang",
                    vec![
                        (t("System", "Hệ thống"), c.language == Language::System, |c| {
                            c.language = Language::System
                        }),
                        ("English", c.language == Language::English, |c| {
                            c.language = Language::English
                        }),
                        ("Tiếng Việt", c.language == Language::Vietnamese, |c| {
                            c.language = Language::Vietnamese
                        }),
                    ],
                    cx,
                ),
            ))
            .child(section(t("Viewer", "Trình xem"), cx))
            .child(self.row(
                t("Default zoom", "Mức zoom mặc định"),
                self.choice(
                    "zoom-d",
                    vec![
                        (t("Fit", "Vừa khung"), c.zoom_default == ZoomDefault::Fit, |c| {
                            c.zoom_default = ZoomDefault::Fit
                        }),
                        (t("Fill up", "Lấp đầy"), c.zoom_default == ZoomDefault::Fill, |c| {
                            c.zoom_default = ZoomDefault::Fill
                        }),
                        ("100%", c.zoom_default == ZoomDefault::Actual, |c| {
                            c.zoom_default = ZoomDefault::Actual
                        }),
                    ],
                    cx,
                ),
            ))
            .child(self.row(
                t("Mouse wheel (Ctrl swaps)", "Con lăn (Ctrl đảo)"),
                self.choice(
                    "wheel",
                    vec![
                        (t("Zoom", "Phóng to"), c.wheel == WheelMode::Zoom, |c| {
                            c.wheel = WheelMode::Zoom
                        }),
                        (
                            t("Next / previous", "Chuyển ảnh"),
                            c.wheel == WheelMode::Navigate,
                            |c| c.wheel = WheelMode::Navigate,
                        ),
                    ],
                    cx,
                ),
            ))
            .child(self.row(
                t("Filmstrip", "Dải ảnh"),
                self.toggle("s-film", c.show_filmstrip, |c, v| c.show_filmstrip = v, cx),
            ))
            .child(self.row(
                t("Side arrows", "Nút mũi tên hai bên"),
                self.toggle("s-arrows", c.show_nav_arrows, |c, v| c.show_nav_arrows = v, cx),
            ))
            .child(self.row(
                t("Rotate using EXIF", "Tự xoay theo EXIF"),
                self.toggle("s-exif", c.exif_rotate, |c, v| c.exif_rotate = v, cx),
            ))
            .child(self.row(
                t("Wrap around at the ends", "Quay vòng ở hai đầu"),
                self.toggle("s-wrap", c.wrap_around, |c, v| c.wrap_around = v, cx),
            ))
            .child(section(t("Performance", "Hiệu năng"), cx))
            .child(self.row(
                t("Image cache", "Bộ nhớ đệm ảnh"),
                self.choice(
                    "img-cache",
                    vec![
                        ("256 MB", c.image_cache_mb == 256, |c| c.image_cache_mb = 256),
                        ("512 MB", c.image_cache_mb == 512, |c| c.image_cache_mb = 512),
                        ("1 GB", c.image_cache_mb == 1024, |c| c.image_cache_mb = 1024),
                    ],
                    cx,
                ),
            ))
            .child(self.row(
                t("Thumbnail cache", "Đệm ảnh thu nhỏ"),
                self.choice(
                    "th-cache",
                    vec![
                        ("300", c.thumb_cache_items == 300, |c| c.thumb_cache_items = 300),
                        ("600", c.thumb_cache_items == 600, |c| c.thumb_cache_items = 600),
                        ("1500", c.thumb_cache_items == 1500, |c| c.thumb_cache_items = 1500),
                    ],
                    cx,
                ),
            ))
            .child(self.row(
                t("Preload neighbours", "Tải trước ảnh kế bên"),
                self.toggle("s-preload", c.preload, |c, v| c.preload = v, cx),
            ))
            .child(section(t("General", "Chung"), cx))
            .child(self.row(
                t("Reopen last folder", "Mở lại thư mục gần nhất"),
                self.toggle("s-last", c.remember_folder, |c, v| c.remember_folder = v, cx),
            ))
            .child(self.row(
                t("Confirm before deleting", "Hỏi trước khi xoá"),
                self.toggle("s-confirm", c.confirm_delete, |c, v| c.confirm_delete = v, cx),
            ))
            .child(self.row(
                t("Window on start", "Cửa sổ khi mở"),
                self.choice(
                    "open-mode",
                    vec![
                        (
                            t("Last size", "Như lần trước"),
                            c.open_mode == OpenMode::Windowed,
                            |c| c.open_mode = OpenMode::Windowed,
                        ),
                        (t("Maximized", "Phóng to"), c.open_mode == OpenMode::Maximized, |c| {
                            c.open_mode = OpenMode::Maximized
                        }),
                        (
                            t("Fullscreen", "Toàn màn hình"),
                            c.open_mode == OpenMode::Fullscreen,
                            |c| c.open_mode = OpenMode::Fullscreen,
                        ),
                    ],
                    cx,
                ),
            ))
            .child(
                self.row(
                    t("File associations", "Liên kết tệp"),
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new("assoc")
                                .small()
                                .primary()
                                .label(t("Register…", "Đăng ký…"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.shell(platform::register_file_types(), cx)),
                                ),
                        )
                        .child(
                            Button::new("unassoc")
                                .small()
                                .outline()
                                .label(t("Remove", "Gỡ"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.shell(platform::unregister_file_types(), cx)),
                                ),
                        ),
                ),
            )
    }

    pub(super) fn dialog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, width, body) = match &self.modal {
            Some(Modal::Settings) => (t("Settings", "Cài đặt"), 540., self.settings_body(cx)),
            Some(Modal::Help) => (
                t("Keyboard shortcuts", "Phím tắt"),
                440.,
                v_flex().children(shortcuts::HELP.iter().map(|(keys, en, vi)| {
                    self.row(
                        t(en, vi),
                        div().text_sm().px_2().rounded_md().bg(cx.theme().muted).child(*keys),
                    )
                })),
            ),
            Some(Modal::Rename(input)) => (
                t("Rename", "Đổi tên"),
                420.,
                v_flex().gap_3().child(Input::new(input)).child(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("r-cancel")
                                .label(t("Cancel", "Huỷ"))
                                .on_click(cx.listener(|this, _, w, cx| this.close_modal(w, cx))),
                        )
                        .child(
                            Button::new("r-ok")
                                .primary()
                                .label(t("Rename", "Đổi tên"))
                                .on_click(cx.listener(|this, _, w, cx| this.finish_rename(w, cx))),
                        ),
                ),
            ),
            None => ("", 0., v_flex()),
        };
        v_flex()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.4))
            .child(
                v_flex()
                    .w(px(width))
                    .max_w(relative(0.94))
                    .max_h(relative(0.88))
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .shadow_xl()
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .justify_between()
                            .px_5()
                            .pt_4()
                            .pb_2()
                            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(
                                icon_button("dlg-close", IconName::Close, t("Close", "Đóng"))
                                    .small()
                                    .on_click(cx.listener(|this, _, w, cx| this.close_modal(w, cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("dlg-body")
                            .min_h_0()
                            .overflow_y_scroll()
                            .px_5()
                            .pb_5()
                            .child(body),
                    ),
            )
    }
}
