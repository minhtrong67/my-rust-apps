#![windows_subsystem = "windows"]
mod calc;
mod index;
mod settings;
mod win;

use std::{collections::HashMap, fs, sync::mpsc::{Receiver, Sender}};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Modifiers, Rect};
use settings::*;

const HEAD: f32 = 62.0;

enum Action { Open(String), Run(String, String), Copy(String), Settings, Reindex, Exit }
struct Item { title: String, sub: String, glyph: &'static str, path: Option<String>, confirm: bool, action: Action }

fn item(title: impl Into<String>, sub: impl Into<String>, glyph: &'static str, action: Action) -> Item {
    Item { title: title.into(), sub: sub.into(), glyph, path: None, confirm: false, action }
}

struct App {
    cfg: Config, index: index::Index, query: String, items: Vec<Item>, history: Vec<(String, String)>,
    icons: HashMap<String, Option<egui::TextureHandle>>, procs: Option<String>,
    selected: usize, armed: bool, focused: bool, settings: Option<usize>, frame: u8, size: egui::Vec2, menu: bool, glass: u32,
    ask: Sender<(u64, index::Query)>, answers: Receiver<(u64, Vec<index::Hit>)>,
    want: index::Query, id: u64, found: (u64, Vec<index::Hit>), pending: Option<(bool, bool)>,
    icon_ask: Sender<String>, icon_answers: Receiver<(String, Option<egui::ColorImage>)>, in_settings: bool,
}

impl App {
    fn refresh(&mut self) {
        (self.selected, self.armed) = (0, false);
        self.items.clear();
        let q = self.query.trim().to_string();
        let on = self.cfg.on;
        let max = self.cfg.max as usize;
        if !q.starts_with("kill ") { self.procs = None; }
        if q.is_empty() {
            self.found.1.clear();
            self.want = Default::default();
            let alive = |p: &str| p.starts_with("http") || p.starts_with("shell:") || std::path::Path::new(p).exists();
            for (title, path) in self.history.iter().filter(|h| alive(&h.1)).take(if on[RECENT] { 4 } else { 0 }) {
                let mut it = item(title, path, "R", Action::Open(path.clone()));
                it.path = Some(path.clone());
                self.items.push(it);
            }
        } else if let Some(name) = q.strip_prefix("kill ").filter(|_| on[KILL]) {
            let list = self.procs.get_or_insert_with(|| win::quiet("tasklist", &["/fo", "csv", "/nh"]));
            for line in list.lines() {
                let f: Vec<&str> = line.trim_matches('"').split("\",\"").collect();
                if f.len() > 1 && f[0].to_lowercase().contains(&name.to_lowercase()) && self.items.len() < max {
                    let mut it = item(f[0], format!("{} PID {}", tr("Kết thúc", "End"), f[1]), "X", Action::Run("taskkill".into(), format!("/f /pid {}", f[1])));
                    it.confirm = true;
                    self.items.push(it);
                }
            }
        } else if let Some(cmd) = q.strip_prefix('>').filter(|_| on[SHELL]) {
            self.items.push(item(cmd.trim(), tr("Chạy trong CMD", "Run in CMD"), ">", Action::Run("cmd".into(), format!("/k {}", cmd.trim()))));
        } else {
            if let Some(v) = calc::eval(&q).filter(|_| on[CALC]) {
                self.items.push(item(format!("= {v}"), tr("Enter để sao chép", "Press Enter to copy"), "=", Action::Copy(v.to_string())));
            }
            let lower = q.to_lowercase();
            if on[SYSTEM] {
                for (name, sub, file, args) in [("shutdown", tr("Tắt máy", "Shut down"), "shutdown", "/s /t 0"), ("restart", tr("Khởi động lại", "Restart"), "shutdown", "/r /t 0"),
                    ("lock", tr("Khoá máy", "Lock"), "rundll32", "user32.dll,LockWorkStation"), ("sleep", tr("Ngủ", "Sleep"), "rundll32", "powrprof.dll,SetSuspendState 0,1,0")] {
                    if lower.len() > 1 && name.starts_with(&lower) {
                        let mut it = item(name, sub, "!", Action::Run(file.into(), args.into()));
                        it.confirm = true;
                        self.items.push(it);
                    }
                }
            }
            for (name, sub, action) in [("settings", tr("Cài đặt Spark", "Spark settings"), Action::Settings), ("reindex", tr("Quét lại dữ liệu", "Rescan files"), Action::Reindex), ("exit", tr("Thoát Spark", "Quit Spark"), Action::Exit)] {
                if lower.len() > 2 && name.starts_with(&lower) { self.items.push(item(name, sub, "S", action)); }
            }
            let dirs = lower.strip_prefix("folder:");
            let web = [("g ", "Google", "https://www.google.com/search?q="), ("yt ", "YouTube", "https://www.youtube.com/results?search_query="), ("gh ", "GitHub", "https://github.com/search?q=")]
                .into_iter().find(|w| on[WEB] && q.starts_with(w.0));
            if web.is_none() {
                let want = (dirs.unwrap_or(&lower).trim().to_string(), on[PROGRAM], on[EXPLORER], dirs.is_some(), max);
                if self.want != want {
                    self.want = want.clone();
                    self.id += 1;
                    let _ = self.ask.send((self.id, want));
                }
                // Giữ kết quả cũ cho tới khi có kết quả mới để danh sách không nhấp nháy
                for e in &self.found.1 {
                    let mut it = item(e.name.as_str(), &e.path, "F", Action::Open(e.path.clone()));
                    it.path = Some(e.path.clone());
                    self.items.push(it);
                }
            }
            if on[WEB] && dirs.is_none() {
                let (term, engine, url) = web.map_or((q.as_str(), "Google", "https://www.google.com/search?q="), |w| (&q[w.0.len()..], w.1, w.2));
                let enc: String = term.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                self.items.truncate(max - 1);
                self.items.push(item(format!("{} {engine}: {term}", tr("Tìm", "Search")), tr("Mở trong trình duyệt", "Open in browser"), "W", Action::Open(format!("{url}{enc}"))));
            }
        }
        self.items.truncate(max);
    }

    fn hide(&mut self) {
        self.query.clear();
        self.settings = None;
        (self.menu, self.size) = (false, egui::Vec2::ZERO);
        if self.icons.len() > 200 { self.icons.clear(); }
        self.refresh();
        win::set_visible(false);
    }

    fn remember(&mut self, title: String, path: String) {
        self.history.retain(|h| h.1 != path);
        self.history.insert(0, (title, path));
        self.history.truncate(4);
        let text: String = self.history.iter().map(|h| format!("{}\t{}\n", h.0, h.1)).collect();
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(dir().join("history.txt"), text);
    }

    fn activate(&mut self, ctx: &egui::Context, admin: bool, folder: bool) {
        let Some(it) = self.items.get(self.selected) else { return };
        if it.confirm && !self.armed { self.armed = true; return; }
        let recent = match &it.action { Action::Open(p) => Some((it.title.clone(), p.clone())), _ => None };
        match &it.action {
            Action::Settings => { self.settings = Some(0); return; }
            Action::Open(p) if folder && it.path.is_some() && !p.starts_with("shell:") => win::run("explorer", &format!("/select,\"{p}\""), false),
            Action::Open(p) => win::run(p, "", admin),
            Action::Run(f, a) => win::run(f, a, admin),
            Action::Copy(s) => ctx.output_mut(|o| o.copied_text = s.clone()),
            Action::Reindex => index::rebuild(self.index.clone()),
            Action::Exit => return ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
        if let Some((title, path)) = recent { self.remember(title, path); }
        self.hide();
    }

    fn search_ui(&mut self, ctx: &egui::Context) {
        let t = self.cfg.theme();
        let (mut admin, mut folder, mut enter, mut moved) = (false, false, false, false);
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) { self.selected = self.selected.checked_sub(1).unwrap_or(self.items.len().saturating_sub(1)); (moved, self.armed) = (true, false); }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) { self.selected = (self.selected + 1) % self.items.len().max(1); (moved, self.armed) = (true, false); }
            admin = i.consume_key(Modifiers::COMMAND, Key::Enter);
            folder = i.consume_key(Modifiers::SHIFT, Key::Enter);
            enter = i.consume_key(Modifiers::NONE, Key::Enter);
            let nums = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            for (n, k) in nums.into_iter().enumerate() {
                if i.consume_key(Modifiers::ALT, k) && n < self.items.len() { (self.selected, enter) = (n, true); }
            }
        });
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Tab)) {
            if let Some(it) = self.items.get(self.selected) { self.query = it.title.clone(); self.refresh(); }
        }
        let row = self.cfg.row as f32;
        let frame = egui::Frame::none().fill(t.bg);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, HEAD), egui::Sense::hover());
            if ui.interact(head, ui.id().with("drag"), egui::Sense::click_and_drag()).drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.painter().text(head.left_center() + vec2(30.0, 0.0), Align2::CENTER_CENTER, "\u{E721}", icons(20.0), t.accent);
            let gear = Rect::from_center_size(head.right_center() - vec2(30.0, 0.0), vec2(34.0, 34.0));
            let g = ui.interact(gear, ui.id().with("gear"), egui::Sense::click()).on_hover_text(tr("Cài đặt (Ctrl+,)", "Settings (Ctrl+,)"));
            if g.hovered() { ui.painter().rect_filled(gear, 8.0, t.sel); }
            let color = if g.hovered() { t.accent } else { t.dim };
            ui.painter().text(gear.center(), Align2::CENTER_CENTER, "\u{E713}", icons(19.0), color);
            if g.clicked() { self.settings = Some(0); }
            let clock = if self.cfg.on[CLOCK] { 130.0 } else { 56.0 };
            let edit = Rect::from_min_max(head.min + vec2(54.0, 15.0), head.max - vec2(clock, 11.0));
            let input = ui.put(edit, egui::TextEdit::singleline(&mut self.query).frame(false).lock_focus(true)
                .hint_text(tr("Nhập để tìm kiếm", "Type to search")).font(FontId::proportional(24.0)).text_color(t.text).desired_width(f32::INFINITY));
            input.request_focus();
            ui.advance_cursor_after_rect(head);
            if input.changed() { self.pending = None; self.refresh(); }
            if self.cfg.on[CLOCK] {
                let now = win::now();
                ui.painter().text(head.right_center() - vec2(58.0, 0.0), Align2::RIGHT_CENTER, format!("{:02}:{:02}", now.wHour, now.wMinute), FontId::proportional(22.0), t.dim);
            }
            let mut clicked = false;
            if self.query.is_empty() && !self.items.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(width, 26.0), egui::Sense::hover());
                ui.painter().text(r.left_center() + vec2(22.0, 2.0), Align2::LEFT_CENTER, tr("GẦN ĐÂY", "RECENT"), FontId::proportional(11.0), t.dim);
            }
            for (n, it) in self.items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(width, row), egui::Sense::click());
                if resp.hovered() && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) && !moved && self.selected != n { (self.selected, self.armed) = (n, false); }
                let sel = n == self.selected;
                let p = ui.painter();
                if sel {
                    let fill = if self.cfg.on[TINT] { t.accent.gamma_multiply(0.22) } else { t.sel };
                    p.rect_filled(r.shrink2(vec2(8.0, 2.0)), self.cfg.radius as f32, fill);
                    p.rect_filled(Rect::from_min_size(r.min + vec2(8.0, 14.0), vec2(3.0, row - 28.0)), 2.0, t.accent);
                }
                let slot = Rect::from_center_size(pos2(r.left() + 38.0, r.center().y), vec2(32.0, 32.0));
                let tex = it.path.as_ref().and_then(|path| {
                    if !self.icons.contains_key(path) {
                        self.icons.insert(path.clone(), None);
                        let _ = self.icon_ask.send(path.clone());
                    }
                    self.icons.get(path).and_then(Option::as_ref)
                });
                if let Some(tex) = tex {
                    p.image(tex.id(), slot, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                } else {
                    p.rect_filled(slot, 8.0, t.accent.gamma_multiply(0.25));
                    p.text(slot.center(), Align2::CENTER_CENTER, it.glyph, FontId::proportional(17.0), t.accent);
                }
                let clip = p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(70.0, 0.0)));
                let sub = if sel && self.armed { tr("Nhấn Enter lần nữa để xác nhận", "Press Enter again to confirm") } else { it.sub.as_str() };
                clip.text(pos2(r.left() + 72.0, r.center().y - 20.0), Align2::LEFT_TOP, &it.title, FontId::proportional(17.0), if sel { t.accent } else { t.text });
                clip.text(pos2(r.left() + 72.0, r.center().y + 4.0), Align2::LEFT_TOP, sub, FontId::proportional(12.5), t.dim);
                if self.cfg.on[BADGES] {
                    p.text(r.right_center() - vec2(22.0, 0.0), Align2::RIGHT_CENTER, format!("Alt+{}", n + 1), FontId::proportional(12.0), t.dim);
                }
                if resp.clicked() { (self.selected, clicked) = (n, true); }
            }
            if clicked { self.activate(ctx, admin, folder); }
            else if enter || admin || folder {
                // Enter trước khi có kết quả: đợi rồi mới mở, tránh mở nhầm kết quả cũ
                if self.found.0 == self.id { self.activate(ctx, admin, folder); } else { self.pending = Some((admin, folder)); }
            }
        });
    }

    fn menu_ui(&mut self, ctx: &egui::Context) {
        let t = self.cfg.theme();
        let frame = egui::Frame::none().fill(t.bg).inner_margin(8.0);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let entries = [("\u{E721}", tr("Mở tìm kiếm", "Open search")), ("\u{E713}", tr("Cài đặt", "Settings")), ("\u{E72C}", tr("Quét lại file", "Rescan files")), ("\u{E7E8}", tr("Thoát", "Quit"))];
            for (n, (icon, label)) in entries.iter().enumerate() {
                if !item_button(ui, &t, icon, label, false, 204.0) { continue; }
                (self.menu, self.size) = (false, egui::Vec2::ZERO);
                match n {
                    0 => win::set_visible(true),
                    1 => { (self.settings, self.in_settings) = (Some(0), false); win::set_visible(true); }
                    2 => { index::rebuild(self.index.clone()); self.hide(); }
                    // Ẩn rồi thoát ngay, để ô tìm kiếm không kịp vẽ tại chỗ menu khay
                    _ => {
                        win::set_visible(false);
                        win::shutdown();
                        std::process::exit(0);
                    }
                }
            }
        });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.0; 4] }

    fn update(&mut self, ctx: &egui::Context, window: &mut eframe::Frame) {
        if self.glass != self.cfg.backdrop && self.frame >= 2 {
            let _ = window_vibrancy::clear_acrylic(&*window);
            let _ = window_vibrancy::clear_mica(&*window);
            self.glass = self.cfg.backdrop;
            let dark = !self.cfg.theme().light;
            let _ = match self.glass {
                1 => window_vibrancy::apply_acrylic(&*window, Some((24, 28, 32, 90))),
                2 => window_vibrancy::apply_mica(&*window, Some(dark)),
                _ => Ok(()),
            };
        }
        if self.frame < 3 {
            self.frame += 1;
            if self.frame == 3 { win::load_position(); win::set_visible(!self.cfg.on[HIDE_START]); win::cloak(false); }
            ctx.request_repaint();
        }
        while let Ok((path, image)) = self.icon_answers.try_recv() {
            let texture = image.map(|img| ctx.load_texture(path.as_str(), img, Default::default()));
            self.icons.insert(path, texture);
        }
        while let Ok(answer) = self.answers.try_recv() {
            if answer.0 != self.id { continue; }
            self.found = answer;
            self.refresh();
            if let Some((admin, folder)) = self.pending.take() { self.activate(ctx, admin, folder); }
        }
        match win::REQUEST.swap(0, std::sync::atomic::Ordering::SeqCst) {
            1 => (self.settings, self.menu, self.size) = (None, false, egui::Vec2::ZERO),
            3 => (self.settings, self.menu, self.size) = (None, true, egui::Vec2::ZERO),
            _ => {}
        }
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
        if self.focused && !focused && (self.cfg.on[HIDE_BLUR] || self.menu) && self.settings.is_none() { self.hide(); }
        self.focused = focused;
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) { self.settings = Some(0); }
        // Esc đóng danh sách thả xuống trước, rồi mới tới cửa sổ
        if !ctx.memory(|m| m.any_popup_open()) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.settings.take().is_none() { self.hide(); }
        }
        let t = self.cfg.theme();
        let mut v = if t.light { egui::Visuals::light() } else { egui::Visuals::dark() };
        (v.panel_fill, v.window_fill, v.selection.bg_fill) = (t.bg, t.bg, t.accent.gamma_multiply(0.35));
        ctx.set_visuals(v);
        if let Some(mut page) = self.settings {
            let back = settings::show(ctx, &mut self.cfg, &mut page, &mut self.history);
            self.settings = (!back).then_some(page);
            if back { self.refresh(); }
        } else if self.menu {
            self.menu_ui(ctx);
        } else {
            self.search_ui(ctx);
        }
        let size = match self.settings {
            Some(_) => vec2(860.0, 600.0),
            None if self.menu => vec2(220.0, 174.0),
            None => vec2(self.cfg.width as f32, HEAD + self.cfg.row as f32 * self.items.len() as f32 + if self.query.is_empty() && !self.items.is_empty() { 34.0 } else { 0.0 }),
        };
        if self.settings.is_some() {
            if !self.in_settings { win::save_position(); win::center(860, 600); }
            self.in_settings = true;
        } else {
            if self.in_settings && !self.menu { win::restore(); }
            self.in_settings = false;
        }
        if size != self.size {
            self.size = size; ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size)); }
        // Chỉ vẽ lại theo đồng hồ khi đang mở, chạy ngầm thì ngủ hẳn
        if focused { ctx.request_repaint_after(std::time::Duration::from_secs(60 - win::now().wSecond.min(59) as u64)); }
    }
}

fn main() -> eframe::Result {
    if !win::single_instance() { return Ok(()); }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(win::TITLE)
            .with_inner_size([680.0, 420.0]).with_decorations(false)
            .with_always_on_top().with_transparent(true).with_taskbar(false)
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/logo32.rgba").to_vec(), width: 32, height: 32 }),
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(win::TITLE, options, Box::new(|cc| {
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
            fonts.font_data.insert("segoe".into(), egui::FontData::from_owned(bytes));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
        }
        let mut list = fonts.families[&egui::FontFamily::Proportional].clone();
        if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\SegoeIcons.ttf").or_else(|_| fs::read(r"C:\Windows\Fonts\segmdl2.ttf")) {
            fonts.font_data.insert("icons".into(), egui::FontData::from_owned(bytes));
            list.insert(0, "icons".into());
        }
        fonts.families.insert(egui::FontFamily::Name("icons".into()), list);
        cc.egui_ctx.set_fonts(fonts);
        let history = fs::read_to_string(dir().join("history.txt")).unwrap_or_default().lines()
            .filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let index = index::Index::default();
        let (ask, answers) = index::worker(index.clone(), cc.egui_ctx.clone());
        let (icon_ask, icon_answers) = win::icon_worker(cc.egui_ctx.clone());
        let mut app = App {
            ask, answers, icon_ask, icon_answers, want: Default::default(), id: 0, found: (0, Vec::new()), pending: None,
            cfg: Config::load(), index, query: String::new(), items: Vec::new(), history,
            icons: HashMap::new(), procs: None, selected: 0, armed: false, focused: false, settings: None, frame: 0, size: egui::Vec2::ZERO, menu: false, glass: 0, in_settings: false,
        };
        app.cfg.apply();
        // Che trước khi eframe kịp hiện cửa sổ, để khởi động ngầm không chớp
        if app.cfg.on[HIDE_START] { win::cloak(true); }
        app.refresh();
        index::rebuild(app.index.clone());
        index::watch(app.index.clone());
        win::hotkey(cc.egui_ctx.clone(), app.cfg.hotkey);
        Ok(Box::new(app))
    }));
    win::shutdown();
    result
}
