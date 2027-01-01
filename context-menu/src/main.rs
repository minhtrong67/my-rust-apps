#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod icons;
mod registry;
mod search;

use gpui::prelude::FluentBuilder;
use gpui::*;
use registry::{Item, Kind};
use search::TextInput;
use std::{sync::Arc, time::Duration};

// cfg: theme, (bỏ), lang (0 hệ thống, 1 Việt, 2 Anh), (bỏ), auto, compact
const KEYS: [&str; 6] = ["theme", "accent", "language", "system", "auto", "compact"];
const ACCENT: u32 = 0x0078d4;

/// Icon hệ thống: Segoe Fluent Icons (Win 11) hoặc MDL2 (Win 10).
pub fn glyph(code: &'static str) -> Div {
    static FONT: std::sync::LazyLock<&str> = std::sync::LazyLock::new(|| {
        if std::path::Path::new(r"C:\Windows\Fonts\SegoeIcons.ttf").exists() { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }
    });
    div().flex_shrink_0().font_family(*FONT).child(code)
}

struct View {
    items: Vec<Item>,
    page: usize,
    cfg: [u32; 6],
    search: Entity<TextInput>,
    generation: u64,
    status: String,
    busy: bool,
    open: Option<usize>,  // combobox đang mở
    anim: (String, usize), // công tắc vừa bấm
    vi: bool,
    focus: FocusHandle,
    logo: Arc<Image>,
}

fn ease(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(ms)).with_easing(ease_out_quint())
}

impl View {
    fn t(&self, vi: &'static str, en: &'static str) -> &'static str {
        let use_vi = match self.cfg[2] { 1 => true, 2 => false, _ => self.vi };
        if use_vi { vi } else { en }
    }
    fn set(&mut self, i: usize, v: u32) {
        self.cfg[i] = v;
        registry::save(KEYS[i], v);
    }
    /// Quét ở luồng nền để giao diện không bị đứng.
    fn scan(&mut self, done: Option<String>, cx: &mut Context<Self>) {
        self.busy = true;
        self.generation += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let items = cx.background_executor().spawn(async { registry::scan() }).await;
            this.update(cx, |this, cx| {
                this.status = done.unwrap_or_else(|| format!("{} {}", this.t("Đã quét xong. Số mục:", "Scan complete. Entries:"), items.len()));
                this.items = items;
                this.busy = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    /// Quét ngầm khi quay lại cửa sổ, để thấy phần mềm vừa cài.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy { return }
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let items = cx.background_executor().spawn(async { registry::scan() }).await;
            this.update(cx, |this, cx| {
                if this.generation == generation && !this.busy { this.items = items; cx.notify() }
            })
            .ok();
        })
        .detach();
    }
    fn apply(&mut self, list: Vec<(usize, bool)>, cx: &mut Context<Self>) {
        if self.busy || list.is_empty() { return }
        let mut error = None;
        for (n, on) in list {
            match registry::set_enabled(&self.items[n], on) {
                Ok(()) => self.items[n].enabled = on,
                Err(e) => error = Some(format!("{}: {e}", self.items[n].name)),
            }
        }
        let message = match error {
            Some(e) => format!("{} {e}", self.t("Lỗi (thử quyền Admin).", "Failed (try Admin).")),
            None => self.t("Đã áp dụng", "Applied").into(),
        };
        if self.cfg[4] == 1 { registry::restart_explorer() }
        self.scan(Some(message), cx);
    }
    fn button(&self, id: &'static str, code: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
        div().id(id).flex().items_center().gap_2().px_4().py_2().rounded_md().cursor_pointer().font_weight(FontWeight::SEMIBOLD)
            .border_1().border_color(rgb(ACCENT))
            .when(primary, |d| d.bg(rgb(ACCENT)).text_color(rgb(0xffffff)))
            .hover(|s| s.opacity(0.85))
            .active(|s| s.opacity(0.65))
            .child(glyph(code))
            .child(label)
    }
    fn switch(&self, key: String, on: bool) -> Stateful<Div> {
        let knob = div().mt(px(3.)).size(px(12.)).rounded_full().bg(if on { rgb(0xffffff) } else { rgb(0x8a8a8a) });
        let x = move |t: f32| px(if on { 3. + 20. * t } else { 23. - 20. * t });
        let knob = if self.anim.0 == key {
            knob.with_animation(ElementId::Name(format!("knob{}", self.anim.1).into()), ease(180), move |d, t| d.ml(x(t)))
                .into_any_element()
        } else {
            knob.ml(x(1.)).into_any_element()
        };
        div().id(ElementId::Name(key.into())).w(px(40.)).h(px(20.)).flex_shrink_0().rounded_full().cursor_pointer()
            .border_1().border_color(if on { rgb(ACCENT) } else { rgb(0x8a8a8a) })
            .when(on, |d| d.bg(rgb(ACCENT)))
            .child(knob)
    }
    fn combo(&self, i: usize, options: [&'static str; 3], card: Rgba, cx: &mut Context<Self>) -> Div {
        let current = options[self.cfg[i] as usize % 3];
        let trigger = div().id(("combo", i)).w(px(170.)).px_3().py_1().flex().justify_between().rounded_md()
            .cursor_pointer().border_1().border_color(rgba(0x80808060))
            .child(current).child("▾")
            .on_click(cx.listener(move |this, _, _, cx| { this.open = Some(i); cx.notify() }));
        div().relative().child(trigger).when(self.open == Some(i), |d| {
            let mut menu = div().absolute().top(px(34.)).right_0().w(px(170.)).p_1().rounded_lg().bg(card)
                .border_1().border_color(rgba(0x80808080)).shadow_lg().occlude();
            for (v, label) in options.into_iter().enumerate() {
                menu = menu.child(div().id(("option", v)).px_3().py_1().rounded_md().cursor_pointer()
                    .hover(|s| s.bg(rgba(0x80808040)))
                    .when(self.cfg[i] == v as u32, |d| d.text_color(rgb(ACCENT)).font_weight(FontWeight::BOLD))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| { this.set(i, v as u32); this.open = None; cx.notify() })));
            }
            d.child(deferred(menu.with_animation("menu", ease(140), |d, t| d.opacity(t))).with_priority(2))
        })
    }
}

fn setting(title: &'static str, control: impl IntoElement, card: Rgba) -> Div {
    div().flex().items_center().justify_between().gap_3().px_4().py_3().rounded_lg().bg(card)
        .child(title).child(control)
}
fn heading(text: &'static str) -> Div { div().pt_2().font_weight(FontWeight::SEMIBOLD).child(text) }

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let system_dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let dark = match self.cfg[0] { 1 => false, 2 => true, _ => system_dark };
        let (bg, card, fg, dim) = if dark {
            (rgb(0x202020), rgb(0x2d2d2d), rgb(0xffffff), rgb(0xababab))
        } else {
            (rgb(0xf3f3f3), rgb(0xffffff), rgb(0x1b1b1b), rgb(0x606060))
        };
        let pages = [("Tất cả", "All"), ("Lệnh", "Commands"), ("Tiện ích mở rộng", "Extensions"), ("Menu New", "New menu"), ("Cài đặt", "Settings")];
        let page = self.page;

        let mut nav = div().w(px(210.)).flex_shrink_0().flex().flex_col().gap_1().p_3()
            .child(div().flex().items_center().gap_2().pb_4()
                .child(img(self.logo.clone()).size(px(32.)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Context Menu")));
        let glyphs = ["\u{E71D}", "\u{E756}", "\u{EA86}", "\u{E8F4}", "\u{E713}"];
        for (i, (vi, en)) in pages.into_iter().enumerate() {
            let on = page == i;
            nav = nav.child(div().id(("nav", i)).flex().items_center().gap_2().px_2().py_2().rounded_md().cursor_pointer()
                .when(on, |d| d.bg(card))
                .hover(|s| s.bg(card))
                .child(div().w(px(3.)).h(px(16.)).rounded_full().when(on, |d| d.bg(rgb(ACCENT))))
                .child(glyph(glyphs[i]))
                .child(self.t(vi, en))
                .on_click(cx.listener(move |this, _, _, cx| { this.page = i; this.open = None; cx.notify() })));
        }

        // id theo trang: mỗi trang có vị trí cuộn riêng
        let mut body = div().id(("body", page)).size_full().overflow_y_scroll().flex().flex_col().gap_1();
        if page == 4 {
            let theme = self.combo(0, [self.t("Theo hệ thống", "System"), self.t("Sáng", "Light"), self.t("Tối", "Dark")], card, cx);
            let lang = self.combo(2, [self.t("Theo hệ thống", "System"), "Tiếng Việt", "English"], card, cx);
            let mut switches = Vec::new();
            for i in [5usize, 4] {
                let key = format!("cfg{i}");
                switches.push(self.switch(key.clone(), self.cfg[i] == 1).on_click(cx.listener(move |this, _, _, cx| {
                    this.set(i, 1 - this.cfg[i].min(1));
                    this.anim = (key.clone(), this.anim.1 + 1);
                    cx.notify()
                })));
            }
            let auto = switches.pop().unwrap();
            let compact = switches.pop().unwrap();
            let admin = self.button("admin", "\u{EA18}", self.t("Chạy với quyền Admin", "Run as Admin"), true)
                .on_click(cx.listener(|_, _, _, cx| if registry::run_as_admin() { cx.quit() }));
            let all_on = self.button("all", "\u{E73E}", self.t("Bật lại tất cả", "Re-enable all"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let list = (0..this.items.len()).filter(|&n| !this.items[n].enabled).map(|n| (n, true)).collect();
                    this.apply(list, cx)
                }));
            let reset = self.button("reset", "\u{E7A7}", self.t("Đặt lại cài đặt", "Reset settings"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    for i in 0..6 { this.set(i, 0) }
                    this.status = this.t("Đã đặt lại cài đặt", "Settings reset").into();
                    cx.notify()
                }));
            let about = div().flex().gap_4().p_4().rounded_lg().bg(card)
                .child(img(self.logo.clone()).size(px(64.)).flex_shrink_0())
                .child(div().flex_1().min_w_0().flex().flex_col().gap_1()
                    .child(div().font_weight(FontWeight::BOLD).child(concat!("Context Menu Manager ", env!("CARGO_PKG_VERSION"))))
                    .child(self.t("Ẩn/hiện mục menu chuột phải của phần mềm bên thứ ba. Mã nguồn mở (MIT).", "Show or hide third-party context menu entries. Open source (MIT)."))
                    .child(div().text_color(dim).child(self.t("Tác giả: minhtrong67", "Author: minhtrong67")))
                    .child(div().text_color(dim).child(self.t("AI hỗ trợ: Claude Sonnet 5.6", "AI support: Claude Sonnet 5.6"))));
            body = body.gap_2()
                .child(heading(self.t("Giao diện", "Appearance")))
                .child(setting(self.t("Chủ đề", "Theme"), theme, card))
                .child(setting(self.t("Ngôn ngữ", "Language"), lang, card))
                .child(setting(self.t("Danh sách gọn", "Compact list"), compact, card))
                .child(heading(self.t("Hành vi", "Behavior")))
                .child(setting(self.t("Tự khởi động lại Explorer sau khi thay đổi", "Restart Explorer after changes"), auto, card))
                .child(heading(self.t("Công cụ", "Tools")))
                .child(div().flex().flex_wrap().gap_2().child(admin).child(all_on).child(reset))
                .child(heading(self.t("Giới thiệu", "About")))
                .child(about);
        } else {
            let q = self.search.read(cx).content.to_lowercase();
            let kind = [None, Some(Kind::Verb), Some(Kind::Handler), Some(Kind::New)][page];
            let mut groups: Vec<Vec<usize>> = Vec::new();
            for (n, i) in self.items.iter().enumerate() {
                if kind.map_or(false, |k| i.kind != k) || !i.name.to_lowercase().contains(&q) { continue }
                match groups.iter_mut().find(|g| self.items[g[0]].kind == i.kind && self.items[g[0]].name == i.name) {
                    Some(g) => g.push(n),
                    None => groups.push(vec![n]),
                }
            }
            if groups.is_empty() {
                let text = if self.busy { self.t("Đang quét…", "Scanning…") } else { self.t("Không có mục nào", "Nothing here") };
                body = body.child(div().p_6().text_color(dim).child(text));
            }
            for ids in groups {
                let item = &self.items[ids[0]];
                let mut places: Vec<&str> = ids.iter().map(|&n| self.t(self.items[n].place.0, self.items[n].place.1)).collect();
                places.sort();
                places.dedup();
                let admin = ids.iter().any(|&n| self.items[n].admin);
                let sub = format!("{}{}", places.join(", "), if admin { " · Admin" } else { "" });
                let on = ids.iter().all(|&n| self.items[n].enabled);
                let icon = match &item.icon {
                    Some(i) => img(i.clone()).size(px(28.)).flex_shrink_0().into_any_element(),
                    None => glyph("\u{ECAA}").size(px(28.)).flex().items_center().justify_center().text_size(px(24.)).text_color(rgb(ACCENT)).into_any_element(),
                };
                let name = item.name.clone();
                let key = format!("{}{}", item.kind as u8, name);
                let toggle = self.switch(key.clone(), on).on_click(cx.listener(move |this, _, _, cx| {
                    if this.busy { return }
                    this.anim = (key.clone(), this.anim.1 + 1);
                    this.apply(ids.iter().map(|&n| (n, !on)).collect(), cx)
                }));
                body = body.child(div().flex_shrink_0().flex().items_center().gap_3().px_4().rounded_lg().bg(card)
                    .py(px(if self.cfg[5] == 1 { 5. } else { 11. }))
                    .child(icon)
                    .child(div().flex_1().min_w_0()
                        .child(div().truncate().child(name))
                        .child(div().text_xs().text_color(dim).truncate().child(sub)))
                    .child(toggle));
            }
        }

        let hint = self.t("Tìm kiếm (Ctrl+F)", "Search (Ctrl+F)");
        self.search.update(cx, |s, _| s.placeholder = hint.into());
        let label = if self.busy { self.t("Đang quét…", "Scanning…") } else { self.t("Quét lại", "Rescan") };
        let rescan = self.button("scan", "\u{E72C}", label, false)
            .on_click(cx.listener(|this, _, _, cx| if !this.busy { this.scan(None, cx) }));
        let restart = self.button("restart", "\u{E777}", self.t("Khởi động lại Explorer", "Restart Explorer"), true)
            .on_click(cx.listener(|this, _, _, cx| {
                registry::restart_explorer();
                this.status = this.t("Đang khởi động lại Explorer…", "Restarting Explorer…").into();
                cx.notify()
            }));

        div().size_full().relative().flex().bg(bg).text_color(fg).font_family("Segoe UI").text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let key = e.keystroke.key.as_str();
                if key == "escape" {
                    this.open = None;
                    this.search.update(cx, |s, cx| s.clear(cx));
                } else if key == "f" && e.keystroke.modifiers.control {
                    window.focus(&this.search.read(cx).focus_handle);
                }
                cx.notify()
            }))
            .child(nav)
            .child(div().flex_1().min_w_0().flex().flex_col().gap_3().p_4()
                .child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).child(self.t(pages[page].0, pages[page].1)))
                .when(page != 4, |d| d.child(div().flex().gap_2()
                    .child(div().flex_1().min_w_0().rounded_md().bg(card).child(self.search.clone()))
                    .child(rescan).child(restart)))
                .child(div().flex_1().min_h_0().child(body)
                    .with_animation(("page", page), ease(160), |d, t| d.opacity(0.3 + 0.7 * t)))
                .child(div().h(px(18.)).text_xs().text_color(dim).child(self.status.clone())))
            .when(self.open.is_some(), |d| d.child(deferred(div().absolute().top_0().left_0().size_full().occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.open = None; cx.notify() })))
                .with_priority(1)))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit() }).detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some("Context Menu Manager".into()), ..Default::default() }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(920.), px(660.)), cx))),
            window_min_size: Some(size(px(700.), px(460.))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                let mut view = View {
                    items: Vec::new(),
                    page: 0,
                    cfg: KEYS.map(registry::load),
                    search: {
                        let search = cx.new(TextInput::new);
                        cx.observe(&search, |_, _, cx| cx.notify()).detach();
                        search
                    },
                    generation: 0,
                    status: String::new(),
                    busy: false,
                    open: None,
                    anim: Default::default(),
                    vi: registry::system_is_vietnamese(),
                    focus: cx.focus_handle(),
                    logo: Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec())),
                };
                cx.observe_window_activation(window, |this: &mut View, window, cx| {
                    if window.is_window_active() { this.refresh(cx) }
                })
                .detach();
                view.scan(None, cx); // cửa sổ hiện ngay, dữ liệu nạp sau
                view
            });
            window.focus(&view.read(cx).focus);
            window.observe_window_appearance(|window, _| window.refresh()).detach();
            view
        })
        .expect("cannot open window");
    });
}
