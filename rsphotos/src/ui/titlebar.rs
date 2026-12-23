use super::icon_button;
use crate::{app::RsPhotos, filesystem::explorer::file_name, i18n::t, shortcuts::*};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{ActiveTheme, TitleBar, h_flex},
    *,
};

/// The rsphotos mark: two overlapping prints with a sun.
fn mark(accent: Hsla) -> impl IntoElement {
    div()
        .relative()
        .size_5()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(14.))
                .h(px(14.))
                .rounded(px(4.))
                .bg(accent.opacity(0.45)),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .right_0()
                .w(px(15.))
                .h(px(15.))
                .rounded(px(4.))
                .bg(accent),
        )
        .child(
            div()
                .absolute()
                .bottom(px(8.))
                .right(px(3.))
                .size(px(4.))
                .rounded_full()
                .bg(white()),
        )
}

impl RsPhotos {
    pub(super) fn titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = self.current().map_or_else(|| "rsphotos".to_string(), |p| file_name(p));
        let count = (!self.files.is_empty()).then(|| {
            let prefix = if self.favorites_only { "★ " } else { "" };
            format!(
                "{prefix}{} / {}{}",
                self.index + 1,
                self.files.len(),
                if self.scanning { "…" } else { "" }
            )
        });
        let edited = !self.current_edit().is_identity();
        TitleBar::new().child(
            h_flex()
                .w_full()
                .justify_between()
                .child(
                    h_flex()
                        .gap_2()
                        .min_w_0()
                        .child(mark(theme.primary))
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(title))
                        .children(count.map(|c| div().text_xs().text_color(theme.muted_foreground).child(c)))
                        .when(edited, |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .px_1p5()
                                    .rounded_md()
                                    .bg(theme.primary.opacity(0.18))
                                    .text_color(theme.primary)
                                    .child(t("Edited", "Đã sửa")),
                            )
                        }),
                )
                .child(
                    h_flex()
                        // The title bar is a window-drag area. Without this, Windows treats
                        // a press on these buttons as a press on the caption.
                        .occlude()
                        .pr_1()
                        .gap_0p5()
                        .child(
                            icon_button("tb-open", IconName::Image, t("Open image (Ctrl+O)", "Mở ảnh (Ctrl+O)"))
                                .on_click(cx.listener(|this, _, w, cx| this.pick(false, w, cx))),
                        )
                        .child(
                            icon_button(
                                "tb-folder",
                                IconName::FolderOpen,
                                t("Open folder (Ctrl+Shift+O)", "Mở thư mục (Ctrl+Shift+O)"),
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.pick(true, w, cx))),
                        )
                        .child(
                            icon_button("tb-settings", IconName::Settings, t("Settings", "Cài đặt"))
                                .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenSettings), cx)),
                        ),
                ),
        )
    }
}
