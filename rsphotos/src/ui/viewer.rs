//! The picture: fit/zoom/pan, transparency checkerboard and the crop overlay.
use super::{context_menu::image_menu, icon_button};
use crate::{
    app::{CropHandle, RsPhotos},
    i18n::t,
    imaging::decoder::LoadError,
    shortcuts::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::ContextMenuExt,
        spinner::Spinner,
        v_flex,
    },
    *,
};
use std::time::Duration;

/// Record an element's bounds so event handlers can do geometry with them.
fn measure(entity: Entity<RsPhotos>) -> impl IntoElement {
    canvas(
        move |bounds, _, cx| {
            if entity.read(cx).viewport != bounds {
                let entity = entity.clone();
                cx.defer(move |cx| {
                    entity.update(cx, |this, cx| {
                        this.viewport = bounds;
                        cx.notify();
                    })
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Paint the checkerboard only where the picture is visible.
fn checkerboard(dark: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let visible = bounds.intersect(&window.content_mask().bounds);
            let (a, b) = if dark {
                (rgb(0x2a2a2a), rgb(0x333333))
            } else {
                (rgb(0xffffff), rgb(0xe4e4e4))
            };
            window.paint_quad(fill(visible, a));
            let cell = 10.0;
            let first = |v: Pixels, origin: Pixels| (f32::from(v - origin) / cell).floor().max(0.) as i32;
            let (x0, y0) = (first(visible.left(), bounds.left()), first(visible.top(), bounds.top()));
            let (x1, y1) = (
                first(visible.right(), bounds.left()),
                first(visible.bottom(), bounds.top()),
            );
            for row in y0..=y1 {
                for col in (x0..=x1).filter(|c| (c + row) % 2 == 0) {
                    let origin = point(
                        bounds.left() + px(col as f32 * cell),
                        bounds.top() + px(row as f32 * cell),
                    );
                    let square = Bounds::new(origin, size(px(cell), px(cell))).intersect(&visible);
                    window.paint_quad(fill(square, b));
                }
            }
        },
    )
    .absolute()
    .size_full()
}

impl RsPhotos {
    /// Rectangle of the picture in window coordinates.
    fn picture_bounds(&self) -> Option<Bounds<Pixels>> {
        let extent = self.shown_extent()?;
        let center = self.viewport.center() + self.pan;
        Some(Bounds::new(
            point(center.x - extent.width / 2., center.y - extent.height / 2.),
            extent,
        ))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if self.crop.is_some() {
            let Some(img) = self.picture_bounds() else { return };
            let Some(crop) = &mut self.crop else { return };
            let [x, y, w, h] = crop.rect;
            let at = |fx: f32, fy: f32| point(img.left() + img.size.width * fx, img.top() + img.size.height * fy);
            let p = event.position;
            let corner = [at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)]
                .iter()
                .position(|c| (p.x - c.x).abs() < px(16.) && (p.y - c.y).abs() < px(16.));
            let handle = corner.map(CropHandle::Corner).or_else(|| {
                Bounds::from_corners(at(x, y), at(x + w, y + h))
                    .contains(&p)
                    .then_some(CropHandle::Move)
            });
            crop.drag = handle.map(|h| (h, p, crop.rect));
        } else if event.click_count == 2 {
            self.toggle_actual(Some(event.position), cx);
        } else {
            self.drag_from = Some(event.position);
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag_from = None;
            if let Some(c) = &mut self.crop {
                c.drag = None;
            }
            return;
        }
        if let Some(from) = self.drag_from {
            self.pan += event.position - from;
            self.drag_from = Some(event.position);
            self.clamp_pan();
            cx.notify();
            return;
        }
        let (Some(img), Some((iw, ih))) = (self.picture_bounds(), self.shown_size()) else {
            return;
        };
        let Some(crop) = &mut self.crop else { return };
        let Some((handle, start, r)) = crop.drag else { return };
        const MIN: f32 = 0.03;
        match handle {
            CropHandle::Move => {
                let dx = f32::from(event.position.x - start.x) / f32::from(img.size.width);
                let dy = f32::from(event.position.y - start.y) / f32::from(img.size.height);
                crop.rect = [
                    (r[0] + dx).clamp(0., 1. - r[2]),
                    (r[1] + dy).clamp(0., 1. - r[3]),
                    r[2],
                    r[3],
                ];
            }
            CropHandle::Corner(i) => {
                // The opposite corner stays put.
                let (left, top) = (i == 0 || i == 3, i < 2);
                let ax = if left { r[0] + r[2] } else { r[0] };
                let ay = if top { r[1] + r[3] } else { r[1] };
                let mx = (f32::from(event.position.x - img.left()) / f32::from(img.size.width)).clamp(0., 1.);
                let my = (f32::from(event.position.y - img.top()) / f32::from(img.size.height)).clamp(0., 1.);
                let room_w = if left { ax } else { 1. - ax };
                let room_h = if top { ay } else { 1. - ay };
                let mut w = (if left { ax - mx } else { mx - ax }).max(MIN).min(room_w);
                let mut h = (if top { ay - my } else { my - ay }).max(MIN).min(room_h);
                if let Some(ratio) = crop.ratio {
                    let k = ratio * ih as f32 / iw as f32;
                    h = w / k;
                    if h > room_h {
                        (w, h) = (room_h * k, room_h);
                    }
                }
                crop.rect = [if left { ax - w } else { ax }, if top { ay - h } else { ay }, w, h];
            }
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = f32::from(event.delta.pixel_delta(px(40.)).y);
        if delta == 0.0 {
            return;
        }
        let navigate = (self.config.wheel == crate::settings::WheelMode::Navigate) != event.modifiers.control;
        if navigate {
            self.step(if delta > 0.0 { -1 } else { 1 }, cx);
        } else {
            let factor = 1.2f32.powf((delta / 120.0).clamp(-1.5, 1.5));
            self.zoom_to(self.effective_zoom() * factor, Some(event.position), cx);
        }
    }

    fn placeholder(&self, icon: IconName, title: SharedString, detail: SharedString, cx: &App) -> Div {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .px_8()
            .child(Icon::new(icon).size_12().text_color(cx.theme().muted_foreground))
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .text_sm()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            )
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> Div {
        let (title, detail) = if self.scanning {
            (t("Reading folder…", "Đang đọc thư mục…"), "")
        } else {
            (
                "rsphotos",
                t(
                    "Drop a photo or folder here, or open one to start.",
                    "Kéo ảnh hoặc thư mục vào đây, hoặc mở để bắt đầu.",
                ),
            )
        };
        self.placeholder(IconName::Images, title.into(), detail.into(), cx)
            .child(
                h_flex()
                    .mt_3()
                    .gap_2()
                    .child(
                        Button::new("e-open")
                            .primary()
                            .label(t("Open image", "Mở ảnh"))
                            .on_click(cx.listener(|this, _, w, cx| this.pick(false, w, cx))),
                    )
                    .child(
                        Button::new("e-folder")
                            .label(t("Open folder", "Mở thư mục"))
                            .on_click(cx.listener(|this, _, w, cx| this.pick(true, w, cx))),
                    )
                    .child(
                        Button::new("e-fav")
                            .ghost()
                            .label(t("Favorites", "Yêu thích"))
                            .on_click(cx.listener(|this, _, _, cx| this.show_favorites(cx))),
                    ),
            )
    }

    fn picture(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(path) = self.current().cloned() else {
            return self.empty_state(cx).into_any_element();
        };
        if let Some(error) = self.errors.get(&path) {
            let (title, detail) = match error {
                LoadError::Missing => (t("File not found", "Không tìm thấy tệp"), path.display().to_string()),
                LoadError::Unsupported(d) => (t("Unsupported format", "Định dạng không được hỗ trợ"), d.clone()),
                LoadError::Corrupted(d) => (t("This image can't be opened", "Không mở được ảnh này"), d.clone()),
            };
            return self
                .placeholder(IconName::ImageOff, title.into(), detail.into(), cx)
                .into_any_element();
        }
        let (Some(decoded), Some(bounds)) = (self.decoded(), self.picture_bounds()) else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(Spinner::new().large())
                .into_any_element();
        };
        let preview = self.preview.as_ref().filter(|p| p.path == path);
        let image = match (preview, &decoded.screen) {
            (Some(p), _) => p.image.clone(),
            // The pre-filtered copy looks smoother while it still has enough pixels.
            (None, Some(screen))
                if f32::from(bounds.size.width) * self.scale_factor <= u32::from(screen.size(0).width) as f32 =>
            {
                screen.clone()
            }
            _ => decoded.full.clone(),
        };
        let local = bounds.origin - self.viewport.origin;
        let frame = div()
            .absolute()
            .left(local.x)
            .top(local.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .when(decoded.has_alpha, |el| el.child(checkerboard(cx.theme().is_dark())))
            .child(img(ImageSource::Render(image)).absolute().size_full())
            .with_animation(
                SharedString::from(format!("fade-{}", path.display())),
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                |el, progress| el.opacity(0.25 + 0.75 * progress),
            );
        div()
            .size_full()
            .child(frame)
            .when(self.crop.is_some(), |el| {
                el.child(self.crop_overlay(local, bounds.size, cx))
            })
            .into_any_element()
    }

    fn crop_overlay(&self, origin: Point<Pixels>, size: Size<Pixels>, cx: &App) -> impl IntoElement {
        let [x, y, w, h] = self.crop.as_ref().map_or([0., 0., 1., 1.], |c| c.rect);
        let shade = black().opacity(0.55);
        let (left, top) = (size.width * x, size.height * y);
        let (cw, ch) = (size.width * w, size.height * h);
        let part = |l: Pixels, t: Pixels, w: Pixels, h: Pixels| div().absolute().left(l).top(t).w(w).h(h);
        let handle = |hx: Pixels, hy: Pixels| {
            part(hx - px(7.), hy - px(7.), px(14.), px(14.))
                .rounded(px(3.))
                .bg(white())
                .border_2()
                .border_color(cx.theme().primary)
        };
        part(origin.x, origin.y, size.width, size.height)
            .child(part(px(0.), px(0.), size.width, top).bg(shade))
            .child(part(px(0.), top + ch, size.width, size.height - top - ch).bg(shade))
            .child(part(px(0.), top, left, ch).bg(shade))
            .child(part(left + cw, top, size.width - left - cw, ch).bg(shade))
            .child(part(left, top, cw, ch).border_1().border_color(white()))
            // Rule-of-thirds guides.
            .children((1..3).map(|i| part(left + cw * (i as f32 / 3.), top, px(1.), ch).bg(white().opacity(0.4))))
            .children((1..3).map(|i| part(left, top + ch * (i as f32 / 3.), cw, px(1.)).bg(white().opacity(0.4))))
            .child(handle(left, top))
            .child(handle(left + cw, top))
            .child(handle(left + cw, top + ch))
            .child(handle(left, top + ch))
    }

    pub(super) fn viewer(&self, fullscreen: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        let has_picture = self.decoded().is_some();
        let arrows = self.config.show_nav_arrows && self.files.len() > 1 && !fullscreen && self.crop.is_none();
        let arrow = |id: &'static str, icon: IconName, tip: &'static str, delta: isize, cx: &mut Context<Self>| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(56.))
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .hover(|s| s.opacity(1.0))
                .child(
                    div()
                        .rounded_full()
                        .bg(cx.theme().popover.opacity(0.9))
                        .shadow_md()
                        .child(
                            icon_button(id, icon, tip)
                                .large()
                                .on_click(cx.listener(move |this, _, _, cx| this.step(delta, cx))),
                        ),
                )
        };

        let surface = div()
            .id("viewer")
            .relative()
            .size_full()
            .overflow_hidden()
            .when(fullscreen, |el| el.bg(black()))
            .when(self.drag_from.is_some(), |el| el.cursor(CursorStyle::ClosedHand))
            .child(measure(cx.entity()))
            .child(self.picture(cx))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.scroll(e, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.mouse_down(e, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.mouse_move(e, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag_from = None;
                    if let Some(c) = &mut this.crop {
                        c.drag = None;
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), |_, w, cx| {
                w.dispatch_action(Box::new(Prev), cx)
            })
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), |_, w, cx| {
                w.dispatch_action(Box::new(Next), cx)
            });

        // The menu only makes sense over a decoded picture.
        let surface = if has_picture {
            surface
                .context_menu(move |menu, _, _| image_menu(menu, focus.clone()))
                .into_any_element()
        } else {
            surface.into_any_element()
        };

        div().relative().size_full().child(surface).when(arrows, |el| {
            el.child(arrow("nav-prev", IconName::ChevronLeft, t("Previous", "Trước"), -1, cx).left_0())
                .child(arrow("nav-next", IconName::ChevronRight, t("Next", "Sau"), 1, cx).right_0())
        })
    }
}
