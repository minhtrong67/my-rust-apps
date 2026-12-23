//! Right-hand panel: information or editing tools.
use super::icon_button;
use crate::{
    app::{Panel, RsPhotos},
    i18n::t,
    shortcuts::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Selectable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        scroll::ScrollableElement,
        slider::Slider,
        v_flex,
    },
    *,
};

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn card(cx: &App) -> Div {
    v_flex()
        .gap_2()
        .p_2()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
}

impl RsPhotos {
    fn info_panel(&self, cx: &mut Context<Self>) -> Div {
        let Some((path, data)) = &self.metadata else {
            return v_flex();
        };
        if Some(path) != self.current() {
            return v_flex();
        }
        v_flex().gap_3().children(data.sections.iter().map(|(title, rows)| {
            v_flex()
                .gap_1()
                .child(heading(title, cx))
                .child(card(cx).children(rows.iter().map(|(label, value)| {
                    v_flex()
                        .child(div().text_xs().text_color(cx.theme().muted_foreground).child(*label))
                        .child(div().text_sm().child(value.clone()))
                })))
        }))
    }

    fn crop_tools(&self, cx: &mut Context<Self>) -> Div {
        let Some(crop) = &self.crop else {
            return h_flex().child(
                Button::new("crop")
                    .small()
                    .outline()
                    .w_full()
                    .icon(IconName::Crop)
                    .label(t("Crop", "Cắt ảnh"))
                    .on_click(cx.listener(|this, _, _, cx| this.start_crop(cx))),
            );
        };
        let presets: [(&'static str, Option<f32>); 5] = [
            (t("Free", "Tự do"), None),
            ("1:1", Some(1.0)),
            ("4:3", Some(4.0 / 3.0)),
            ("3:2", Some(1.5)),
            ("16:9", Some(16.0 / 9.0)),
        ];
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(presets.into_iter().map(|(label, ratio)| {
                        let on = crop.ratio == ratio;
                        let button = Button::new(label).small().label(label).selected(on);
                        let button = if on { button.primary() } else { button.outline() };
                        button.on_click(cx.listener(move |this, _, _, cx| this.set_crop_ratio(ratio, cx)))
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("crop-ok")
                            .primary()
                            .flex_1()
                            .label(t("Apply", "Áp dụng"))
                            .on_click(cx.listener(|this, _, _, cx| this.apply_crop(cx))),
                    )
                    .child(
                        Button::new("crop-no")
                            .flex_1()
                            .label(t("Cancel", "Huỷ"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.crop = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn edit_panel(&self, cx: &mut Context<Self>) -> Div {
        let edit = self.current_edit();
        let act = |id: &'static str,
                   icon: IconName,
                   tip: &'static str,
                   change: fn(&mut crate::imaging::edit::Edit),
                   cx: &mut Context<Self>| {
            icon_button(id, icon, tip)
                .outline()
                .small()
                .flex_1()
                .disabled(self.crop.is_some())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_current(change);
                    this.zoom = None;
                    cx.notify();
                }))
        };
        let names = [
            (t("Brightness", "Độ sáng"), edit.brightness),
            (t("Contrast", "Tương phản"), edit.contrast),
            (t("Saturation", "Bão hoà"), edit.saturation),
            (t("Exposure", "Phơi sáng"), edit.exposure),
            (t("Temperature", "Nhiệt độ màu"), edit.temperature),
        ];
        v_flex()
            .gap_2()
            .child(heading(t("Transform", "Biến đổi"), cx))
            .child(
                card(cx)
                    .child(
                        h_flex()
                            .gap_1()
                            .child(act(
                                "e-rl",
                                IconName::RotateCcw,
                                t("Rotate left", "Xoay trái"),
                                |e| e.rotate_left(),
                                cx,
                            ))
                            .child(act(
                                "e-rr",
                                IconName::RotateCw,
                                t("Rotate right", "Xoay phải"),
                                |e| e.rotate_right(),
                                cx,
                            ))
                            .child(act(
                                "e-fh",
                                IconName::FlipHorizontal2,
                                t("Flip horizontal", "Lật ngang"),
                                |e| e.flip_horizontal(),
                                cx,
                            ))
                            .child(act(
                                "e-fv",
                                IconName::FlipVertical2,
                                t("Flip vertical", "Lật dọc"),
                                |e| e.flip_vertical(),
                                cx,
                            )),
                    )
                    .child(self.crop_tools(cx)),
            )
            .child(heading(t("Adjust", "Điều chỉnh"), cx))
            .child(
                card(cx)
                    .gap_1()
                    .children(names.into_iter().zip(&self.sliders).map(|((label, value), slider)| {
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .text_xs()
                                    .child(label)
                                    .child(format!("{value:+.0}")),
                            )
                            .child(Slider::new(slider))
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("reset")
                            .small()
                            .flex_1()
                            .label(t("Reset adjustments", "Đặt lại màu"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.edit_current(|e| e.reset_adjustments());
                                this.sync_sliders(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("reset-all")
                            .small()
                            .flex_1()
                            .label(t("Revert all", "Hoàn tác hết"))
                            .disabled(edit.is_identity())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.edit_current(|e| *e = Default::default());
                                this.crop = None;
                                this.sync_sliders(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                Button::new("save-as")
                    .small()
                    .primary()
                    .w_full()
                    .label(t("Save as…", "Lưu thành…"))
                    .disabled(self.crop.is_some())
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(SaveAs), cx)),
            )
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, body) = match self.panel {
            Panel::Edit => (t("Edit", "Chỉnh sửa"), self.edit_panel(cx)),
            _ => (t("Information", "Thông tin"), self.info_panel(cx)),
        };
        v_flex()
            .w(px(260.))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        icon_button("panel-close", IconName::Close, t("Close", "Đóng"))
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel = Panel::None;
                                this.crop = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().size_full().overflow_y_scrollbar().child(body.px_3().pb_4())),
            )
    }
}
