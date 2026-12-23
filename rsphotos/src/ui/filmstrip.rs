//! Horizontally virtualised thumbnails: only visible cells are built and decoded.
use crate::{app::RsPhotos, filesystem::explorer::file_name};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{ActiveTheme, Icon, tooltip::Tooltip},
    *,
};

const CELL: f32 = 76.0;
const THUMB: f32 = 68.0;

impl RsPhotos {
    pub(super) fn filmstrip(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.files.len() as f32 * CELL;
        let max = (total - self.strip_width).max(0.0);
        if self.strip_follow && self.strip_width > 0.0 {
            self.strip_target = (self.index as f32 + 0.5) * CELL - self.strip_width / 2.0;
            self.strip_follow = false;
        }
        self.strip_target = self.strip_target.clamp(0.0, max);
        let gap = self.strip_target - self.strip_offset;
        if gap.abs() > 0.5 {
            // Ease towards the target; jump most of the way over very long distances.
            self.strip_offset = if gap.abs() > 3000.0 {
                self.strip_target - gap.signum() * 600.0
            } else {
                self.strip_offset + gap * 0.28
            };
            window.request_animation_frame();
        } else {
            self.strip_offset = self.strip_target;
        }
        // Short lists sit in the middle.
        let shift = if total < self.strip_width {
            (self.strip_width - total) / 2.0
        } else {
            -self.strip_offset
        };
        let first = ((-shift / CELL).floor().max(0.0)) as usize;
        let last = (first + (self.strip_width / CELL) as usize + 2).min(self.files.len());

        let visible: Vec<_> = self.files[first.min(last)..last].to_vec();
        // Start with the selected picture's neighbourhood.
        let mut order: Vec<usize> = (0..visible.len()).collect();
        order.sort_by_key(|i| (first + i).abs_diff(self.index));
        for i in order {
            self.request_thumb(&visible[i], cx);
        }

        let theme = cx.theme();
        let (primary, muted, muted_fg, hover) = (theme.primary, theme.muted, theme.muted_foreground, theme.accent);
        let cells: Vec<_> = visible
            .into_iter()
            .enumerate()
            .map(|(n, path)| {
                let i = first + n;
                let selected = i == self.index;
                let name: SharedString = file_name(&path).into();
                let thumb = self.thumbs.get(&path).map(|t| t.0.clone());
                self.thumbs.touch(&path);
                div()
                    .id(("thumb", i))
                    .absolute()
                    .left(px(shift + i as f32 * CELL + (CELL - THUMB) / 2.0))
                    .top(px(4.))
                    .size(px(THUMB))
                    .p(px(2.))
                    .rounded(px(8.))
                    .border_2()
                    .border_color(if selected { primary } else { transparent_black() })
                    .cursor_pointer()
                    .hover(|s| s.bg(hover))
                    .child(match thumb {
                        Some(t) => img(ImageSource::Render(t))
                            .size_full()
                            .rounded(px(4.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        None => div()
                            .size_full()
                            .rounded(px(4.))
                            .bg(muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.thumb_failed.contains(&path), |el| {
                                el.child(Icon::new(IconName::ImageOff).text_color(muted_fg))
                            })
                            .into_any_element(),
                    })
                    .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(i, cx)))
            })
            .collect();

        let entity = cx.entity();
        div()
            .id("filmstrip")
            .relative()
            .w_full()
            .h(px(80.))
            .flex_none()
            .overflow_hidden()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let width = f32::from(bounds.size.width);
                        if (entity.read(cx).strip_width - width).abs() > 0.5 {
                            let entity = entity.clone();
                            cx.defer(move |cx| {
                                entity.update(cx, |this, cx| {
                                    this.strip_width = width;
                                    this.strip_follow = true;
                                    cx.notify();
                                })
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(cells)
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(40.));
                let amount = if d.x.abs() > d.y.abs() { d.x } else { d.y };
                this.strip_target -= f32::from(amount) * 1.5;
                cx.notify();
            }))
    }
}
