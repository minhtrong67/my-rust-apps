use super::*;
use std::sync::Arc;
use gpui_component::switch::Switch;
use gpui_component::input::{Escape, MoveDown, MoveToStart, MoveUp, Search};
use gpui_component::input::{Copy, Cut, Paste, Position, Redo, SelectAll, Undo};

const ICONS: &str = "Segoe Fluent Icons";
const W: f32 = 232.;

fn session() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("notepad-gpui-session.txt")
}

fn glyph(g: &'static str) -> Div { div().font_family(ICONS).text_size(px(13.)).child(g) }

fn item(id: &'static str, label: &'static str, key: &'static str, hover: Hsla, a: impl Action) -> Stateful<Div> {
    h_flex().id(id).h(px(32.)).px_3().gap_6().justify_between().rounded(px(4.)).hover(move |s| s.bg(hover))
        .child(label).child(div().text_xs().opacity(0.6).child(key))
        .on_click(move |_, w, cx| w.dispatch_action(a.boxed_clone(), cx))
}

fn fade<E: IntoElement + Styled + 'static>(id: impl Into<ElementId>, e: E) -> impl IntoElement {
    e.with_animation(id, Animation::new(std::time::Duration::from_millis(180)).with_easing(ease_out_quint()),
        |e, t| e.opacity(t).mt(px(8. * (1. - t))))
}

impl Notepad {
    pub(super) fn create(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Tìm")));
        let repl = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Thay bằng / số dòng")));
        let saved = std::fs::read_to_string(session()).unwrap_or_default();
        let mut l = saved.lines();
        let head: Vec<&str> = l.next().unwrap_or("").split(',').collect();
        let flag = |i: usize, d: bool| head.get(i).map_or(d, |v| *v == "1");
        Theme::change(if flag(0, true) { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        plain_text(cx);
        let theme = head.first().and_then(|v| v.parse().ok()).unwrap_or(2);
        let lang = std::fs::read_to_string(lang_path()).ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        set_lang(lang);
        ACCENT.store(std::fs::read_to_string(accent_path()).ok().and_then(|v| v.parse().ok()).unwrap_or(0), Relaxed);
        let mut n = Notepad { tabs: vec![], active: 0, next_id: 0, wrap: flag(1, true),
            status: flag(2, true), sidebar: flag(3, true),
            font: head.get(4).and_then(|v| v.parse().ok()).unwrap_or(14.),
            family: "Consolas".into(), menu: None, panel: 0, find, repl, lines: flag(5, false), horizontal: flag(6, false),
            mica: flag(7, true), remember: flag(8, true), maximized: flag(9, false), drop: 0, theme, lang, palette: false, pick: 0,
            pal: cx.new(|cx| InputState::new(window, cx).placeholder(tr("Nhập lệnh…"))), in_settings: false,
            fonts: vec![], case: false, hit: false, replace_open: false, scroll: ScrollHandle::new(),
            fbox: cx.new(|cx| InputState::new(window, cx).placeholder(tr("Tìm phông chữ"))), focus: cx.focus_handle() };
        if let Some(f) = l.next().filter(|f| !f.is_empty()) { n.family = f.to_string().into(); }
        let mut paths: Vec<PathBuf> = l.map(PathBuf::from).filter(|p| p.is_file()).collect();
        paths.extend(std::env::args_os().skip(1).map(PathBuf::from));
        n.apply(window, cx);
        cx.observe_window_appearance(window, |t, w, cx| if t.theme == 2 { t.apply(w, cx) }).detach();
        cx.subscribe_in(&n.find, window, |t, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { .. } => t.find_next(false, w, cx),
            InputEvent::Change => { t.hit = false; cx.notify() }
            _ => {}
        }).detach();
        cx.subscribe_in(&n.fbox, window, |t, _, e: &InputEvent, _, cx| {
            let _ = (t, e);
            cx.notify();
        }).detach();
        cx.subscribe_in(&n.pal, window, |t, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { .. } => t.run(t.pick, w, cx),
            InputEvent::Change => { t.pick = 0; cx.notify() }
            _ => {}
        }).detach();
        n.open_paths(&paths, window, cx);
        if n.tabs.is_empty() { n.new_tab(window, cx); }
        n
    }

    pub(super) fn save_session(&self, window: &Window, cx: &App) {
        let wb = window.window_bounds();
        let b = wb.get_bounds();
        let mut s = [self.theme, self.wrap as u8, self.status as u8, self.sidebar as u8].map(|v| v.to_string()).join(",");
        s += &format!(",{}", self.font);
        for v in [self.lines, self.horizontal, self.mica, self.remember, self.maximized] { s += &format!(",{}", v as u8); }
        for v in [b.origin.x, b.origin.y, b.size.width, b.size.height] { s += &format!(",{}", f32::from(v)); }
        s += &format!(",{}\n{}\n", matches!(wb, WindowBounds::Maximized(_)) as u8, self.family);
        for p in self.tabs.iter().filter_map(|t| t.path.as_ref()) { s += &format!("{}\n", p.display()); }
        let _ = std::fs::write(session(), s);
        let _ = std::fs::write(lang_path(), self.lang.to_string());
    }

    fn settings_page(&self, hover: Hsla, card: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let head = |t: &'static str| div().pt_3().font_weight(FontWeight::SEMIBOLD).child(t);
        let card_row = |label: &'static str| h_flex().p_3().gap_3().justify_between().bg(card).rounded(px(8.)).child(label);
        let toggle = |label: &'static str, on: bool, f: fn(&mut Notepad, &mut Window, &mut Context<Notepad>)| {
            let me = cx.entity();
            card_row(label).child(Switch::new(label).checked(on).on_click(move |_, w, cx| me.update(cx, |t, cx| {
                f(t, w, cx); t.save_session(w, cx); cx.notify(); })))
        };
        let q = self.fbox.read(cx).value().to_lowercase();
        let option = |id: usize, label: SharedString, on: bool| h_flex().id(("opt", id)).h(px(34.)).px_2().gap_2().flex_shrink_0()
            .rounded(px(4.)).when(on, |d| d.bg(hover)).hover(move |s| s.bg(hover))
            .child(div().w(px(3.)).h(px(16.)).rounded_full().when(on, |d| d.bg(cx.theme().primary))).child(label);
        let fonts: Vec<_> = self.fonts.iter().filter(|f| self.drop == 1 && !f.starts_with('.') && f.to_lowercase().contains(&q)).enumerate()
            .map(|(i, f)| { let name = f.clone(); option(i, f.clone(), *f == self.family)
                .on_click(cx.listener(move |t, _, w, cx| { t.family = name.clone(); t.drop = 0; t.save_session(w, cx); cx.notify(); })) })
            .collect();
        let sizes: Vec<_> = [8u8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48].into_iter()
            .map(|n| option(n as usize, n.to_string().into(), self.font == n as f32)
                .on_click(cx.listener(move |t, _, w, cx| { t.font = n as f32; t.drop = 0; t.save_session(w, cx); cx.notify(); })))
            .collect();
        let combo = |kind: u8, value: SharedString| h_flex().id(("combo", kind as usize)).w(px(240.)).h(px(32.)).px_3()
            .justify_between().rounded(px(4.)).border_1().border_color(cx.theme().border).hover(move |s| s.bg(hover))
            .child(value).child(glyph("\u{E70D}"))
            .on_click(cx.listener(move |t, _, w, cx| {
                t.drop = if t.drop == kind { 0 } else { kind };
                if t.drop == 1 { t.fbox.update(cx, |s, cx| s.focus(w, cx)); }
                cx.notify();
            }));
        let list = |items: Vec<Stateful<Div>>, search: bool| deferred(fade("drop", v_flex().absolute().top(px(48.)).right_3()
            .w(px(240.)).p_1().bg(card).border_1().border_color(cx.theme().border).rounded(px(8.)).shadow_lg().occlude()
            .when(search, |d| d.child(Input::new(&self.fbox)))
            .child(v_flex().id("opts").max_h(px(260.)).overflow_y_scroll().children(items))
            .on_mouse_down_out(cx.listener(|t, _, _, cx| { t.drop = 0; cx.notify(); })))).with_priority(1);
        let font_box = card_row(tr("Phông chữ")).relative().child(combo(1, self.family.clone()))
            .when(self.drop == 1, |d| d.child(list(fonts, true)));
        let size_box = card_row(tr("Cỡ chữ")).relative().child(combo(2, format!("{}", self.font).into()))
            .when(self.drop == 2, |d| d.child(list(sizes, false)));
        let seg = |key: &'static str, label: &'static str, names: [&'static str; 3], cur: u8,
            f: fn(&mut Notepad, u8, &mut Window, &mut Context<Notepad>)| card_row(label).child(h_flex().gap_1()
            .children(names.into_iter().zip(0u8..).map(|(n, v)| div().id((key, v as usize)).px_3().py_1().rounded(px(4.))
                .when(v != cur, |d| d.hover(move |s| s.bg(hover))).when(v == cur, |d| d.bg(cx.theme().primary).text_color(rgb(0xffffff))).child(n)
                .on_click(cx.listener(move |t, _, w, cx| { f(t, v, w, cx); t.save_session(w, cx); cx.notify(); })))));
        let logo = LOGO.clone();
        let inner = v_flex().w_full().max_w(px(720.)).mx_auto().gap_1()
            .child(h_flex().gap_3().child(glyph("\u{E72B}").id("back").p_2().rounded(px(4.)).hover(move |s| s.bg(hover))
                .on_click(cx.listener(|t, _, w, cx| t.select(t.active, w, cx)))).child(div().text_2xl().child(tr("Cài đặt"))))
            .child(head(tr("Giao diện")))
            .child(seg("theme", tr("Chủ đề"), [tr("Sáng"), tr("Tối"), tr("Hệ thống")], self.theme, |t, v, w, cx| { t.theme = v; t.apply(w, cx); }))
            .child(seg("lang", tr("Ngôn ngữ"), ["Tiếng Việt", "English", tr("Hệ thống")], self.lang, |t, v, _, _| { t.lang = v; set_lang(v); }))
            .child({
                let cur = ACCENT.load(Relaxed);
                let set = |v: u32| cx.listener(move |t: &mut Notepad, _: &ClickEvent, w: &mut Window, cx| {
                    ACCENT.store(v, Relaxed); let _ = std::fs::write(accent_path(), v.to_string()); t.apply(w, cx); cx.notify(); });
                v_flex().p_3().gap_2().bg(card).rounded(px(8.)).child(tr("Màu nhấn"))
                    .child(h_flex().id("auto").p_2().gap_3().rounded(px(6.)).border_1().border_color(cx.theme().border)
                        .child(div().size(px(20.)).rounded_full().bg(rgb(system_accent()))).child(tr("Tự động (theo hệ thống)"))
                        .child(div().flex_1()).when(cur == 0, |d| d.child(glyph("\u{E73E}"))).on_click(set(0)))
                    .child(h_flex().flex_wrap().gap_2().children(SWATCHES.into_iter().map(|v| div().id(("sw", v as usize))
                        .w(px(64.)).h(px(32.)).rounded(px(4.)).bg(rgb(v)).border_2()
                        .border_color(if v == cur { cx.theme().foreground } else { rgb(v).into() })
                        .flex().items_center().justify_center().when(v == cur, |d| d.text_color(rgb(0xffffff)).child(glyph("\u{E73E}")))
                        .on_click(set(v)))))
            })
            .child(toggle(tr("Tab ngang"), self.horizontal, |t, _, _| t.horizontal = !t.horizontal))
            .child(toggle(tr("Thanh trạng thái"), self.status, |t, _, _| t.status = !t.status))
            .child(toggle(tr("Hiệu ứng Mica"), self.mica, |t, w, cx| { t.mica = !t.mica; apply_mica(w, cx, t.mica); }))
            .child(head(tr("Soạn thảo")))
            .child(toggle(tr("Số dòng"), self.lines, |t, w, cx| {
                t.lines = !t.lines;
                for tab in &t.tabs { tab.input.update(cx, |s, cx| s.set_line_number(t.lines, w, cx)); }
            }))
            .child(toggle(tr("Ngắt dòng"), self.wrap, |t, w, cx| t.toggle_wrap(w, cx)))
            .child(size_box)
            .child(font_box)
            .child(div().p_4().flex().justify_center().bg(card).rounded(px(8.)).font_family(self.family.clone())
                .text_size(px(self.font)).child(format!("{}: Tiếng Việt có dấu 0123", self.family)))
            .child(head(tr("Cửa sổ")))
            .child(toggle(tr("Nhớ kích thước và vị trí"), self.remember, |t, _, _| t.remember = !t.remember))
            .child(toggle(tr("Luôn mở phóng to"), self.maximized, |t, _, _| t.maximized = !t.maximized))
            .child(head(tr("Phím tắt")))
            .children([(tr("Mới / Mở / Lưu"), "Ctrl+N / O / S"), (tr("Lưu thành"), "Ctrl+Shift+S"), (tr("Đóng tab"), "Ctrl+W"),
                (tr("Chuyển tab"), "Ctrl+Tab"), (tr("Tìm / Thay / Đến dòng"), "Ctrl+F / H / G"), (tr("Thu phóng"), "Ctrl + = - 0"),
                (tr("Ngắt dòng"), "Alt+Z"), (tr("Ẩn tab dọc"), "Ctrl+B"), (tr("Sáng / tối"), "Ctrl+Shift+L"), (tr("Cài đặt"), "Ctrl+,")]
                .map(|(a, k)| card_row(a).child(div().opacity(0.6).child(k))))
            .child(head(tr("Giới thiệu")))
            .child(h_flex().gap_3().child(img(logo).size(px(48.))).child(v_flex()
                .child("Rust Note 1.0.0").child(tr("Trình soạn văn bản nhẹ, mã nguồn mở."))
                .child(format!("{}: minhtrong67", tr("Tác giả"))).child(format!("{}: Claude Sonnet 5.6", tr("AI hỗ trợ")))));
        fade("page", div().id("settings").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.scroll)
            .track_focus(&self.focus).px_8().py_4().child(inner))
    }

    fn edit(&mut self, a: impl Action, window: &mut Window, cx: &mut Context<Self>) {
        self.select(self.active, window, cx);
        window.dispatch_action(a.boxed_clone(), cx);
    }

    pub(super) fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = match self.theme { 0 => false, 1 => true,
            _ => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark) };
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        apply_mica(window, cx, self.mica);
    }

    fn commands(&self, cx: &App) -> Vec<(&'static str, &'static str, &'static str, &'static str, Box<dyn Action>)> {
        let q = self.pal.read(cx).value().to_lowercase();
        let (f, e, v) = (tr("Tệp"), tr("Sửa"), tr("Xem"));
        let mut all: Vec<(_, _, _, _, Box<dyn Action>)> = vec![
            (f, "\u{E710}", tr("Tab mới"), "Ctrl+N", Box::new(NewTab)), (f, "\u{E8E5}", tr("Mở…"), "Ctrl+O", Box::new(Open)),
            (f, "\u{E74E}", tr("Lưu"), "Ctrl+S", Box::new(Save)), (f, "\u{E792}", tr("Lưu thành…"), "Ctrl+Shift+S", Box::new(SaveAs)),
            (f, "\u{E711}", tr("Đóng tab"), "Ctrl+W", Box::new(CloseTab)), (e, "\u{E8AB}", tr("Thay thế…"), "Ctrl+H", Box::new(Replace)),
            (e, "\u{E74B}", tr("Đi tới dòng…"), "Ctrl+G", Box::new(GoTo)), (v, "\u{E8A3}", tr("Phóng to"), "Ctrl+=", Box::new(ZoomIn)),
            (v, "\u{E71F}", tr("Thu nhỏ"), "Ctrl+-", Box::new(ZoomOut)), (v, "\u{E751}", tr("Ngắt dòng"), "Alt+Z", Box::new(ToggleWrap)),
            (v, "\u{E793}", tr("Sáng / tối"), "Ctrl+Shift+L", Box::new(ToggleTheme)), (v, "\u{E713}", tr("Cài đặt"), "Ctrl+,", Box::new(OpenSettings))];
        all.retain(|c| c.2.to_lowercase().contains(&q));
        all
    }

    fn run(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.commands(cx).into_iter().nth(ix);
        self.palette = false;
        self.select(self.active, window, cx);
        if let Some(c) = cmd { window.dispatch_action(c.4, cx); }
    }

    fn palette_view(&self, card: Hsla, hover: Hsla, line: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let mut group = "";
        let mut rows: Vec<AnyElement> = vec![];
        for (i, (g, icon, label, key, _)) in self.commands(cx).into_iter().enumerate() {
            if g != group { group = g; rows.push(div().px_3().pt_2().text_xs().font_weight(FontWeight::SEMIBOLD).child(g).into_any_element()); }
            rows.push(h_flex().id(("cmd", i)).h(px(36.)).px_3().gap_3().flex_shrink_0().rounded(px(4.))
                .when(i == self.pick, |d| d.bg(hover)).hover(move |s| s.bg(hover))
                .child(div().w(px(3.)).h(px(16.)).rounded_full().when(i == self.pick, |d| d.bg(cx.theme().primary)))
                .child(glyph(icon)).child(div().flex_1().child(label)).child(div().text_xs().opacity(0.6).child(key))
                .on_click(cx.listener(move |t, _, w, cx| t.run(i, w, cx))).into_any_element());
        }
        let step = |t: &mut Notepad, d: usize, cx: &mut Context<Notepad>| {
            let n = t.commands(cx).len().max(1); t.pick = (t.pick + d.min(n) ) % n; cx.notify(); };
        let panel = v_flex().w(px(560.)).p_2().gap_1().bg(card).border_1().border_color(line).rounded(px(8.)).shadow_lg().occlude()
            .capture_action(cx.listener(move |t, _: &MoveDown, _, cx| { cx.stop_propagation(); step(t, 1, cx) }))
            .capture_action(cx.listener(move |t, _: &MoveUp, _, cx| { cx.stop_propagation(); let n = t.commands(cx).len().max(1); step(t, n - 1, cx) }))
            .capture_action(cx.listener(|t, _: &Escape, w, cx| { cx.stop_propagation(); t.palette = false; t.select(t.active, w, cx); }))
            .on_mouse_down_out(cx.listener(|t, _, w, cx| { t.palette = false; t.select(t.active, w, cx); }))
            .child(Input::new(&self.pal))
            .child(v_flex().id("cmds").max_h(px(380.)).overflow_y_scroll().children(rows));
        let backdrop = div().absolute().top(px(40.)).left_0().right_0().bottom_0().occlude().bg(hsla(0., 0., 0., 0.55))
            .flex().justify_center().items_start().pt_2().child(fade("palette", panel))
            .with_animation("backdrop", Animation::new(std::time::Duration::from_millis(150)), |d, t| d.opacity(t));
        deferred(backdrop).with_priority(2)
    }

    fn scroll_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (from, line) = (self.scroll.offset(), self.tabs[self.active].input.read(cx).cursor_position().line);
        let input = self.tabs[self.active].input.clone();
        let settings = self.in_settings;
        cx.spawn_in(window, async move |this, cx| {
            for i in 1..=18 {
                cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
                let left = (1. - i as f32 / 18.).powi(3);
                this.update_in(cx, |t, w, cx| {
                    if settings { t.scroll.set_offset(point(from.x, from.y * left)); }
                    else { input.update(cx, |s, cx| s.set_cursor_position(Position::new((line as f32 * left) as u32, 0), w, cx)); }
                    if !settings && i == 18 { t.edit(MoveToStart, w, cx); }
                    cx.notify();
                }).ok();
            }
        }).detach();
    }

    fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.panel, self.replace_open, self.in_settings) = (1, replace, false);
        self.find.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// Vị trí (tính theo ký tự) của mọi kết quả.
    fn matches(&self, cx: &App) -> (Vec<char>, Vec<usize>, usize) {
        let case = self.case;
        let norm = move |c: char| if case { c } else { c.to_lowercase().next().unwrap_or(c) };
        let text: Vec<char> = self.tabs[self.active].input.read(cx).value().chars().collect();
        let q: Vec<char> = self.find.read(cx).value().chars().map(norm).collect();
        let at = if q.is_empty() { vec![] } else {
            text.windows(q.len()).enumerate().filter(|(_, w)| w.iter().map(|c| norm(*c)).eq(q.iter().copied()))
                .map(|(i, _)| i).collect()
        };
        (text, at, q.len())
    }

    fn cursor_index(&self, text: &[char], cx: &App) -> usize {
        let p = self.tabs[self.active].input.read(cx).cursor_position();
        let start = if p.line == 0 { 0 } else {
            text.iter().enumerate().filter(|(_, c)| **c == '\n').nth(p.line as usize - 1).map_or(0, |(i, _)| i + 1)
        };
        start + p.character as usize
    }

    fn find_next(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (text, at, len) = self.matches(cx);
        let cur = self.cursor_index(&text, cx);
        let found = if back { at.iter().rev().find(|&&i| i + len < cur).or(at.last()) }
            else { at.iter().find(|&&i| i >= cur).or(at.first()) };
        let Some(&i) = found else { return };
        let line = text[..i].iter().filter(|c| **c == '\n').count();
        let col = text[..i].iter().rev().take_while(|c| **c != '\n').count();
        let input = self.tabs[self.active].input.clone();
        input.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(line as u32, col as u32), window, cx);
            s.focus(window, cx);
        });
        for _ in 0..len {
            if let Ok(a) = cx.build_action("ui::SelectRight", None) { window.dispatch_action(a, cx); }
        }
        self.hit = true;
        cx.defer_in(window, |t, w, cx| t.find.update(cx, |s, cx| s.focus(w, cx)));
    }

    fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hit {
            let new = self.repl.read(cx).value();
            self.tabs[self.active].input.update(cx, |s, cx| s.replace(new, window, cx));
            self.hit = false;
        }
        self.find_next(false, window, cx);
    }

    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, at, len) = self.matches(cx);
        if at.is_empty() { return; }
        let repl = self.repl.read(cx).value();
        let (mut new, mut last) = (String::new(), 0);
        for i in at {
            if i < last { continue; }
            new.extend(&text[last..i]);
            new.push_str(&repl);
            last = i + len;
        }
        new.extend(&text[last..]);
        let input = self.tabs[self.active].input.clone();
        self.edit(SelectAll, window, cx);
        cx.defer_in(window, move |_, w, cx| input.update(cx, |s, cx| s.replace(new, w, cx)));
    }

    fn go_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(line) = self.repl.read(cx).value().trim().parse::<u32>() else { return };
        self.panel = 0;
        self.select(self.active, window, cx);
        self.tabs[self.active].input.update(cx, |s, cx|
            s.set_cursor_position(Position::new(line.saturating_sub(1), 0), window, cx));
    }
}

impl Render for Notepad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().mode.is_dark();
        let c = |d: u32, l: u32| -> Hsla { rgb(if dark { d } else { l }).into() };
        let (base, layer, card, line) = (c(0x202020, 0xf3f3f3), c(0x272727, 0xffffff), c(0x2c2c2c, 0xf9f9f9), c(0x383838, 0xe5e5e5));
        let (hover, fg, accent) = (c(0x333333, 0xeaeaea), c(0xffffff, 0x1b1b1b), c(0x60cdff, 0x005fb8));
        let accent = cx.theme().primary;
        let tab = &self.tabs[self.active];
        let pos = tab.input.read(cx).cursor_position();
        let chars = tab.chars;
        window.set_window_title(&format!("{} - Rust Note", tab.title()));

        let control = |g: &'static str, area: WindowControlArea, h: Hsla| glyph(g).id(g).occlude()
            .w(px(46.)).h_full().flex().items_center().justify_center()
            .hover(move |s| s.bg(h)).window_control_area(area);
        let title = h_flex().h(px(40.)).pl_3().gap_3().child(img(LOGO.clone()).size(px(18.)))
            .child(div().flex_1().h_full().flex().items_center().text_xs()
                .window_control_area(WindowControlArea::Drag)
                .child(format!("{}{} - Rust Note", if tab.dirty { "● " } else { "" }, tab.title())))
            .child(h_flex().h_full()
                .child(control("\u{E921}", WindowControlArea::Min, hover))
                .child(control("\u{E922}", WindowControlArea::Max, hover))
                .child(control("\u{E8BB}", WindowControlArea::Close, rgb(0xc42b1c).into())));

        let top = |id: usize, label: &'static str| div().id(label).px_3().py_1().rounded(px(4.))
            .hover(move |s| s.bg(hover)).when(self.menu == Some(id), |d| d.bg(hover)).child(label)
            .on_click(cx.listener(move |t, _, _, cx| { t.menu = Some(id); cx.notify(); }));
        let bar = h_flex().h(px(40.)).px_2().gap_1()
            .child(glyph("\u{E700}").id("nav").p_2().rounded(px(4.)).hover(move |s| s.bg(hover))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleSidebar), cx)))
            .child(top(0, tr("Tệp"))).child(top(1, tr("Sửa"))).child(top(2, tr("Xem"))).child(div().flex_1())
            .child(glyph("\u{E721}").id("cmd").p_2().rounded(px(4.)).hover(move |s| s.bg(hover))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(Palette), cx)))
            .child(glyph("\u{E713}").id("cog").p_2().rounded(px(4.)).hover(move |s| s.bg(hover))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenSettings), cx)));

        let flat = self.horizontal;
        let row = |id: usize, label: String, on: bool, dirty: bool| h_flex().id(("tab", id)).h(px(34.)).px_2().gap_2()
            .rounded(px(4.)).flex_shrink_0().when(flat, |d| d.w(px(200.))).when(on, |d| d.bg(card)).hover(move |s| s.bg(hover))
            .child(div().w(px(3.)).h(px(16.)).rounded_full().when(on, |d| d.bg(accent)))
            .child(glyph("\u{E8A5}")).child(div().flex_1().min_w_0().truncate().child(label))
            .when(dirty, |d| d.child(div().text_color(accent).child("●")));
        let x = |id: usize| glyph("\u{E711}").id(("x", id)).p_1().rounded(px(4.)).hover(move |s| s.bg(line));
        let mut rows: Vec<AnyElement> = self.tabs.iter().enumerate().map(|(ix, t)| {
            let id = t.id;
            row(id as usize, t.title(), ix == self.active && !self.in_settings, t.dirty)
                .child(x(id as usize).on_click(cx.listener(move |t, _, w, cx| { cx.stop_propagation(); t.close(id, w, cx); })))
                .on_click(cx.listener(move |t, _, w, cx| t.select(ix, w, cx))).into_any_element()
        }).collect();
        let add = item("add", tr("+  Tab mới"), "", hover, NewTab).justify_center().bg(card).flex_shrink_0().into_any_element();
        rows.insert(if flat { rows.len() } else { 0 }, add);
        let (top_tabs, side_tabs) = if flat { (rows, vec![]) } else { (vec![], rows) };
        let open = self.sidebar && !flat;
        let side = div().h_full().overflow_hidden()
            .child(v_flex().id("tabs").w(px(W)).h_full().px_2().gap_1().overflow_y_scroll().children(side_tabs))
            .with_animation(("side", open as usize), Animation::new(std::time::Duration::from_millis(220))
                .with_easing(ease_out_quint()), move |d, t| d.w(px(W * if open { t } else { 1. - t })));

        let flyout = self.menu.filter(|m| *m < 3).map(|m| {
            let items = match m {
                0 => vec![item("n", tr("Tab mới"), "Ctrl+N", hover, NewTab), item("o", tr("Mở…"), "Ctrl+O", hover, Open),
                    item("s", tr("Lưu"), "Ctrl+S", hover, Save), item("sa", tr("Lưu thành…"), "Ctrl+Shift+S", hover, SaveAs),
                    item("cl", tr("Đóng tab"), "Ctrl+W", hover, CloseTab)],
                1 => vec![item("u", tr("Hoàn tác"), "Ctrl+Z", hover, Undo), item("r", tr("Làm lại"), "Ctrl+Y", hover, Redo),
                    item("x", tr("Cắt"), "Ctrl+X", hover, Cut), item("c", tr("Sao chép"), "Ctrl+C", hover, Copy),
                    item("v", tr("Dán"), "Ctrl+V", hover, Paste), item("a", tr("Chọn tất cả"), "Ctrl+A", hover, SelectAll),
                    item("f", tr("Thay thế…"), "Ctrl+H", hover, Replace), item("g", tr("Đi tới dòng…"), "Ctrl+G", hover, GoTo)],
                _ => vec![item("zi", tr("Phóng to"), "Ctrl+=", hover, ZoomIn), item("zo", tr("Thu nhỏ"), "Ctrl+-", hover, ZoomOut),
                    item("w", tr("Ngắt dòng"), "Alt+Z", hover, ToggleWrap), item("st", tr("Thanh trạng thái"), "", hover, ToggleStatus)],
            };
            let menu = v_flex().absolute().top(px(76.)).left(px(40. + 52. * m as f32)).w(px(260.)).p_1()
                .bg(card).border_1().border_color(line).rounded(px(8.)).shadow_lg().occlude().children(items)
                .when(m == 0, |d| d.child(div().px_3().pt_2().text_xs().opacity(0.6).child(tr("Gần đây")))
                    .children(recent().into_iter().enumerate().map(|(i, p)| div().id(("recent", i)).px_3().py_1().rounded(px(4.))
                        .hover(move |s| s.bg(hover)).truncate()
                        .child(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
                        .on_click(cx.listener(move |t, _, w, cx| t.open_paths(std::slice::from_ref(&p), w, cx))))))
                .on_mouse_up(MouseButton::Left, cx.listener(|t, _, _, cx| { t.menu = None; cx.notify(); }))
                .on_mouse_down_out(cx.listener(|t, _, _, cx| { t.menu = None; cx.notify(); }));
            fade(("menu", m), menu)
        });

        let btn = |id: &'static str, label: &'static str| Button::new(id).label(label).small();
        let ib = |id: &'static str, g: &'static str| glyph(g).id(id).p_2().rounded(px(4.)).hover(move |s| s.bg(hover));
        let total = if self.panel == 1 { self.matches(cx).1.len() } else { 0 };
        let panel = (self.panel > 0).then(|| {
            let field = |i: &Entity<InputState>| div().w(px(280.)).rounded(px(4.)).bg(layer).border_b_2().border_color(accent).child(Input::new(i).appearance(false));
            let first = h_flex().gap_1().map(|d| if self.panel == 1 {
                d.child(ib("exp", if self.replace_open { "\u{E70E}" } else { "\u{E70D}" })
                        .on_click(cx.listener(|t, _, _, cx| { t.replace_open = !t.replace_open; cx.notify(); })))
                    .child(field(&self.find))
                    .child(ib("up", "\u{E74A}").on_click(cx.listener(|t, _, w, cx| t.find_next(true, w, cx))))
                    .child(ib("down", "\u{E74B}").on_click(cx.listener(|t, _, w, cx| t.find_next(false, w, cx))))
                    .child(div().id("case").px_2().py_1().rounded(px(4.)).when(self.case, |d| d.bg(hover)).child("Aa")
                        .on_click(cx.listener(|t, _, _, cx| { t.case = !t.case; cx.notify(); })))
                    .child(div().w(px(70.)).text_xs().child(format!("{total} {}", tr("kết quả"))))
            } else {
                d.child(field(&self.repl)).child(btn("go", tr("Đi tới")).on_click(cx.listener(|t, _, w, cx| t.go_to(w, cx))))
            }).child(ib("shut", "\u{E711}").on_click(cx.listener(|t, _, w, cx| { t.panel = 0; t.select(t.active, w, cx); })));
            let second = (self.panel == 1 && self.replace_open).then(|| h_flex().gap_2().pl(px(36.)).child(field(&self.repl))
                .child(btn("one", tr("Thay")).on_click(cx.listener(|t, _, w, cx| t.replace_one(w, cx))))
                .child(btn("all", tr("Thay tất cả")).on_click(cx.listener(|t, _, w, cx| t.replace_all(w, cx)))));
            fade(("panel", self.panel as usize), v_flex().absolute().top_2().right_4().p_2().gap_2().occlude()
                .bg(card).border_1().border_color(line).rounded(px(8.)).shadow_lg().child(first).children(second))
        });
        let long = self.in_settings || tab.chars > 600;
        let to_top = long.then(|| ib("top", "\u{E74A}").absolute().bottom_4().right_5().bg(card).border_1().border_color(line)
            .shadow_md().occlude().on_click(cx.listener(|t, _, w, cx| t.scroll_top(w, cx))));

        let page = self.in_settings.then(|| self.settings_page(hover, card, cx));
        let editor = (!self.in_settings).then(|| div().flex_1().min_h_0().p_2().font_family(self.family.clone())
            .child(Input::new(&tab.input).h_full().appearance(false).text_color(fg).text_size(px(self.font))));

        v_flex().size_full().relative().when(!self.mica, |d| d.bg(base)).text_color(fg).text_sm().font_family("Segoe UI").key_context("Notepad").capture_action(cx.listener(|t, _: &Search, w, cx| { cx.stop_propagation(); t.open_find(false, w, cx); }))
            .on_action(cx.listener(|t, _: &NewTab, w, cx| t.new_tab(w, cx)))
            .on_action(cx.listener(|t, _: &Open, w, cx| t.open(w, cx)))
            .on_action(cx.listener(|t, _: &Save, w, cx| t.save(t.tabs[t.active].id, false, false, w, cx)))
            .on_action(cx.listener(|t, _: &SaveAs, w, cx| t.save(t.tabs[t.active].id, true, false, w, cx)))
            .on_action(cx.listener(|t, _: &CloseTab, w, cx| t.close(t.tabs[t.active].id, w, cx)))
            .on_action(cx.listener(|t, _: &NextTab, w, cx| t.step(1, w, cx)))
            .on_action(cx.listener(|t, _: &PrevTab, w, cx| t.step(t.tabs.len() - 1, w, cx)))
            .on_action(cx.listener(|t, _: &ZoomIn, _, cx| t.zoom(t.font + 2., cx)))
            .on_action(cx.listener(|t, _: &ZoomOut, _, cx| t.zoom(t.font - 2., cx)))
            .on_action(cx.listener(|t, _: &ZoomReset, _, cx| t.zoom(14., cx)))
            .on_action(cx.listener(|t, _: &ToggleWrap, w, cx| t.toggle_wrap(w, cx)))
            .on_action(cx.listener(|t, _: &ToggleSidebar, _, cx| { t.sidebar = !t.sidebar; cx.notify(); }))
            .on_action(cx.listener(|t, _: &ToggleStatus, _, cx| { t.status = !t.status; cx.notify(); }))
            .on_action(cx.listener(|t, _: &ToggleTheme, w, cx| t.toggle_theme(w, cx)))
            .on_action(cx.listener(|t, _: &InsertTime, w, cx| t.insert_time(w, cx)))
            .on_action(cx.listener(|t, _: &Replace, w, cx| { t.open_find(true, w, cx) }))
            .on_action(cx.listener(|t, _: &GoTo, _, cx| { t.panel = 2; cx.notify(); }))
            .on_action(cx.listener(|t, _: &OpenSettings, w, cx| { t.panel = 0; t.menu = None; t.in_settings = true;
                if t.fonts.is_empty() { t.fonts = cx.text_system().all_font_names().into_iter().map(Into::into).collect(); }
                w.focus(&t.focus); cx.notify(); }))
            .on_action(cx.listener(|t, _: &Dismiss, w, cx| { t.panel = 0; t.menu = None; if !t.in_settings { t.select(t.active, w, cx); } cx.notify(); }))
            .on_action(cx.listener(|t, _: &Palette, w, cx| {
                t.palette = true; t.pick = 0; t.menu = None;
                t.pal.update(cx, |s, cx| { s.set_value("", w, cx); s.focus(w, cx); }); cx.notify(); }))
            .on_drop(cx.listener(|t, p: &ExternalPaths, w, cx| t.open_paths(p.paths(), w, cx)))
            .child(title).child(bar)
            .when(flat, |d| d.child(h_flex().id("top").px_2().gap_1().overflow_x_scroll().children(top_tabs)))
            .child(div().flex().flex_1().min_h_0().child(side)
                .child(v_flex().flex_1().min_w_0().h_full().relative().bg(if self.mica { layer.opacity(0.6) } else { layer }).rounded_tl(px(8.)).gap_1()
                    .children(editor).children(page).children(panel).children(to_top)))
            .when(self.status, |d| d.child(h_flex().h(px(28.)).px_4().gap_6().text_xs()
                .child(format!("Ln {}, Col {}", pos.line + 1, pos.character + 1))
                .child(format!("{chars} {}", tr("ký tự"))).child(div().flex_1())
                .child(format!("{}%", (self.font / 14. * 100.).round()))
                .child(if tab.crlf { "Windows (CRLF)" } else { "Unix (LF)" })
                .child(tab.encoding.name())))
            .children(flyout).children(self.palette.then(|| self.palette_view(card, hover, line, cx)))
    }
}

/// Một màu chữ, bảng màu khớp với app.
pub(super) fn plain_text(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    let dark = theme.mode.is_dark();
    let c = |d: u32, l: u32| -> Hsla { rgb(if dark { d } else { l }).into() };
    let (bg, card, line, dim) = (c(0x272727, 0xffffff), c(0x2c2c2c, 0xf9f9f9), c(0x383838, 0xe5e5e5), c(0x777777, 0x999999));
    theme.background = bg;
    theme.popover = card;
    theme.secondary = card;
    theme.border = line;
    theme.input = line;
    let pick = ACCENT.load(Relaxed);
    theme.primary = rgb(if pick == 0 { system_accent() } else { pick }).into();
    theme.primary_hover = theme.primary.opacity(0.9);
    theme.primary_active = theme.primary.opacity(0.8);
    theme.primary_foreground = rgb(0xffffff).into();
    theme.selection = theme.primary.opacity(0.35);
    theme.caret = c(0xffffff, 0x1b1b1b);
    theme.ring = theme.primary;
    let mut h = (*theme.highlight_theme).clone();
    h.style.syntax = Default::default();
    h.style.editor_background = Some(bg.opacity(0.));
    h.style.editor_active_line = Some(line.opacity(0.));
    h.style.editor_line_number = Some(dim);
    h.style.editor_active_line_number = Some(theme.primary);
    theme.highlight_theme = Arc::new(h);
}

fn apply_mica(window: &mut Window, cx: &mut App, on: bool) {
    plain_text(cx);
    if on { Theme::global_mut(cx).background.a = 0.; }
    #[cfg(windows)]
    if let Ok(h) = raw_window_handle::HasWindowHandle::window_handle(window) {
        if let raw_window_handle::RawWindowHandle::Win32(h) = h.as_raw() {
            use windows_sys::Win32::{Graphics::Dwm::*, UI::Controls::MARGINS};
            let (hwnd, kind) = (h.hwnd.get() as _, if on { 2i32 } else { 1 });
            let m = if on { -1 } else { 0 };
            unsafe {
                DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m });
                DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE as _, &kind as *const i32 as _, 4);
            }
        }
    }
    window.refresh();
}

pub(super) fn window_bounds(cx: &App) -> Option<WindowBounds> {
    let s = std::fs::read_to_string(session()).ok()?;
    let v: Vec<f32> = s.lines().next()?.split(',').filter_map(|v| v.parse().ok()).collect();
    let &[.., remember, always, x, y, w, h, was] = v.as_slice() else { return None };
    let b = if remember == 1. && was == 0. { Bounds::new(point(px(x), px(y)), size(px(w.max(480.)), px(h.max(320.)))) }
        else { Bounds::centered(None, size(px(1000.), px(700.)), cx) };
    Some(if always == 1. { WindowBounds::Maximized(b) } else { WindowBounds::Windowed(b) })
}

fn recent_path() -> PathBuf { session().with_file_name("rust-note-recent.txt") }

fn recent() -> Vec<PathBuf> {
    std::fs::read_to_string(recent_path()).unwrap_or_default().lines().map(PathBuf::from).collect()
}

pub(super) fn add_recent(p: &std::path::Path) {
    let mut list = recent();
    list.retain(|x| x != p);
    list.insert(0, p.into());
    list.truncate(5);
    let _ = std::fs::write(recent_path(), list.iter().map(|p| format!("{}\n", p.display())).collect::<String>());
}

static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn lang_path() -> PathBuf { session().with_file_name("rust-note-lang.txt") }

fn set_lang(lang: u8) {
    #[cfg(windows)]
    let system_vi = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 0x2a;
    #[cfg(not(windows))]
    let system_vi = false;
    ENGLISH.store(lang == 1 || (lang == 2 && !system_vi), std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn tr(vi: &'static str) -> &'static str {
    if !ENGLISH.load(std::sync::atomic::Ordering::Relaxed) { return vi; }
    match vi {
        "Tệp" => "File",
        "Sửa" => "Edit",
        "Xem" => "View",
        "Tab mới" => "New tab",
        "+  Tab mới" => "+  New tab",
        "Mở…" => "Open…",
        "Lưu" => "Save",
        "Lưu thành…" => "Save as…",
        "Đóng tab" => "Close tab",
        "Hoàn tác" => "Undo",
        "Làm lại" => "Redo",
        "Cắt" => "Cut",
        "Sao chép" => "Copy",
        "Dán" => "Paste",
        "Chọn tất cả" => "Select all",
        "Thay thế…" => "Replace…",
        "Đi tới dòng…" => "Go to line…",
        "Phóng to" => "Zoom in",
        "Thu nhỏ" => "Zoom out",
        "Ngắt dòng" => "Word wrap",
        "Thanh trạng thái" => "Status bar",
        "Gần đây" => "Recent",
        "Đi tới" => "Go",
        "Thay" => "Replace",
        "Thay tất cả" => "Replace all",
        "Cài đặt" => "Settings",
        "Giao diện" => "Appearance",
        "Chủ đề" => "Theme",
        "Sáng" => "Light",
        "Tối" => "Dark",
        "Hệ thống" => "System",
        "Ngôn ngữ" => "Language",
        "Tab ngang" => "Horizontal tabs",
        "Hiệu ứng Mica" => "Mica effect",
        "Soạn thảo" => "Editor",
        "Số dòng" => "Line numbers",
        "Cỡ chữ" => "Font size",
        "Phông chữ" => "Font",
        "Tìm phông chữ" => "Search fonts",
        "Cửa sổ" => "Window",
        "Nhớ kích thước và vị trí" => "Remember size and position",
        "Luôn mở phóng to" => "Always open maximized",
        "Phím tắt" => "Shortcuts",
        "Giới thiệu" => "About",
        "Mới / Mở / Lưu" => "New / Open / Save",
        "Lưu thành" => "Save as",
        "Chuyển tab" => "Switch tabs",
        "Tìm / Thay / Đến dòng" => "Find / Replace / Go to",
        "Thu phóng" => "Zoom",
        "Ẩn tab dọc" => "Toggle sidebar",
        "Sáng / tối" => "Light / dark",
        "Trình soạn văn bản nhẹ, mã nguồn mở." => "A light, open-source text editor.",
        "Tìm" => "Find",
        "Thay bằng / số dòng" => "Replace with / line number",
        "Không có tiêu đề" => "Untitled",
        "Không mở được file" => "Cannot open file",
        "Không lưu được" => "Cannot save",
        "Không lưu" => "Don't save",
        "Hủy" => "Cancel",
        "Thoát" => "Quit",
        "Còn thay đổi chưa lưu" => "Unsaved changes",
        "Thoát và bỏ các thay đổi?" => "Quit and discard changes?",
        "kết quả" => "results",
        "ký tự" => "characters",
        "Tác giả" => "Author",
        "AI hỗ trợ" => "AI support",
        "Lưu thay đổi cho" => "Save changes to",
        "Màu nhấn" => "Accent color",
        "Tự động (theo hệ thống)" => "Automatic (system)",
        "Nhập lệnh…" => "Type a command…",
        _ => vi,
    }
}

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
static ACCENT: AtomicU32 = AtomicU32::new(0);
const SWATCHES: [u32; 17] = [0xf7803c, 0xc2540f, 0x8a3a1c, 0xc42b1c, 0x8c1f2a, 0x9b1b64, 0x7a3b7a, 0x5f2a6b, 0x5b4b7a,
    0x4a4a82, 0x1f5a8a, 0x1b6b7a, 0x1b7a66, 0x256b2a, 0x7a6a1b, 0x4f5a4f, 0x50585c];

fn accent_path() -> PathBuf { session().with_file_name("rust-note-accent.txt") }

static LOGO: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(||
    Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec())));

fn system_accent() -> u32 {
    #[cfg(windows)]
    {
        let (mut color, mut opaque) = (0u32, 0);
        if unsafe { windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut color, &mut opaque) } == 0 {
            return color & 0xffffff;
        }
    }
    0xf7803c
}
