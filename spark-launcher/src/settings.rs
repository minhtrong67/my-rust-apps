use std::{fs, path::PathBuf, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Rect, RichText, Sense};
use crate::win;

pub const STARTUP: usize = 0;
pub const HIDE_START: usize = 1;
pub const HIDE_BLUR: usize = 2;
pub const CLOCK: usize = 3;
pub const PROGRAM: usize = 4;
pub const EXPLORER: usize = 5;
pub const CALC: usize = 6;
pub const WEB: usize = 7;
pub const SHELL: usize = 8;
pub const SYSTEM: usize = 9;
pub const KILL: usize = 10;
pub const TINT: usize = 11;
pub const BADGES: usize = 12;
pub const RECENT: usize = 13;
pub const CENTER: usize = 14;

static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn tr<'a>(vi: &'a str, en: &'a str) -> &'a str { if ENGLISH.load(Relaxed) { en } else { vi } }
pub fn icons(size: f32) -> FontId { FontId::new(size, FontFamily::Name("icons".into())) }

#[derive(Clone, Copy)]
pub struct Theme { pub light: bool, pub bg: Color32, pub card: Color32, pub sel: Color32, pub text: Color32, pub dim: Color32, pub accent: Color32 }
const fn c(v: u32) -> Color32 { Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }
// bg, thẻ, dòng chọn, chữ, chữ phụ
const DARK: [u32; 5] = [0x1b1f23, 0x23282d, 0x2f363d, 0xeceef0, 0x9aa3ab];
const LIGHT: [u32; 5] = [0xf3f4f6, 0xffffff, 0xe4e8ec, 0x1b1d21, 0x5b626a];
const MIDNIGHT: [u32; 5] = [0x0e1014, 0x161a20, 0x232a36, 0xe6edf3, 0x8b949e];
const NORD: [u32; 5] = [0x2e3440, 0x3b4252, 0x475063, 0xeceff4, 0xa7b1c2];
const ACCENTS: [u32; 9] = [0x2596be, 0x1e88e5, 0x7579e0, 0xa463d9, 0xe0418f, 0xe5484d, 0xc77d0e, 0x3a9442, 0xf9923a];

pub struct Config { pub on: [bool; 15], pub theme: u32, pub accent: u32, pub hotkey: u32, pub max: u32, pub width: u32, pub row: u32, pub opacity: u32, pub backdrop: u32, pub radius: u32, pub lang: u32 }

pub fn dir() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Spark") }

impl Default for Config {
    fn default() -> Self {
        let mut on = [true; 15];
        (on[STARTUP], on[HIDE_START]) = (false, false);
        Config { on, theme: 0, accent: 0, hotkey: 0, max: 6, width: 620, row: 58, opacity: 85, backdrop: 0, radius: 10, lang: 0 }
    }
}

impl Config {
    pub fn theme(&self) -> Theme {
        let p = match self.theme { 1 => DARK, 2 => LIGHT, 3 => MIDNIGHT, 4 => NORD, _ => if win::system_light() { LIGHT } else { DARK } };
        let alpha = if self.backdrop > 0 { (self.opacity * 255 / 100) as u8 } else { 255 };
        let glass = |v| { let b = c(v); Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), alpha) };
        let accent = if self.accent == 0 { win::system_accent() } else { ACCENTS[(self.accent as usize - 1) % 9] };
        Theme { light: p == LIGHT, bg: glass(p[0]), card: glass(p[1]), sel: c(p[2]), text: c(p[3]), dim: c(p[4]), accent: c(accent) }
    }
    /// Áp dụng ngôn ngữ và vị trí cửa sổ
    pub fn apply(&self) {
        ENGLISH.store(self.lang == 2 || (self.lang == 0 && !win::system_vietnamese()), Relaxed);
        win::CENTERED.store(self.on[CENTER], Relaxed);
        win::WIDTH.store(self.width, Relaxed);
    }
    fn numbers(&self) -> Vec<u32> {
        let mut n: Vec<u32> = self.on.iter().map(|&b| b as u32).collect();
        n.extend([self.theme, self.accent, self.hotkey, self.max, self.width, self.row, self.opacity, self.backdrop, self.radius, self.lang]);
        n
    }
    pub fn load() -> Self {
        let mut s = Self::default();
        let n: Vec<u32> = fs::read_to_string(dir().join("prefs.txt")).unwrap_or_default().split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if n.len() == 25 {
            for i in 0..15 { s.on[i] = n[i] == 1; }
            (s.theme, s.accent, s.hotkey, s.backdrop, s.lang) = (n[15], n[16], n[17], n[22], n[24]);
            (s.max, s.width, s.row, s.opacity, s.radius) = (n[18].clamp(4, 9), n[19].clamp(480, 800), n[20].clamp(48, 68), n[21].clamp(30, 100), n[23].clamp(0, 18));
        }
        s.on[STARTUP] = win::startup_enabled();
        s
    }
    pub fn save(&self) {
        let text: Vec<String> = self.numbers().iter().map(u32::to_string).collect();
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(dir().join("prefs.txt"), text.join(" "));
    }
}

/// Nút có icon, căn trái
pub fn item_button(ui: &mut egui::Ui, t: &Theme, icon: &str, text: &str, active: bool, width: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    let p = ui.painter();
    if active || resp.hovered() { p.rect_filled(r, 8.0, t.sel); }
    if active { p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 10.0), vec2(3.0, 18.0)), 2.0, t.accent); }
    p.text(pos2(r.left() + 22.0, r.center().y), Align2::CENTER_CENTER, icon, icons(16.0), t.text);
    p.text(pos2(r.left() + 44.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(14.5), t.text);
    resp.clicked()
}

fn card(ui: &mut egui::Ui, t: &Theme, icon: &str, title: &str, sub: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none().fill(t.card).rounding(10.0).stroke((1.0, t.sel)).inner_margin(egui::Margin::symmetric(14.0, 10.0)).show(ui, |ui| {
        // Hàng cao cố định: vẽ icon và chữ, điều khiển canh phải ở giữa
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let p = ui.painter();
        let slot = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(34.0, 34.0));
        p.rect_filled(slot, 8.0, t.sel);
        p.text(slot.center(), Align2::CENTER_CENTER, icon, icons(17.0), t.text);
        let y = if sub.is_empty() { r.center().y } else { r.center().y - 8.0 };
        p.text(pos2(r.left() + 48.0, y), Align2::LEFT_CENTER, title, FontId::proportional(14.5), t.text);
        p.text(pos2(r.left() + 48.0, r.center().y + 10.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), t.dim);
        add(&mut ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center))));
    });
}

fn button(ui: &mut egui::Ui, t: &Theme, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(96.0, 32.0), Sense::click());
    let stroke = if resp.hovered() { t.accent } else { t.dim.gamma_multiply(0.35) };
    ui.painter().rect(r, 8.0, t.sel, (1.0_f32, stroke));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.5), t.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn section(ui: &mut egui::Ui, t: &Theme, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(13.0).strong().color(t.dim));
}

// Danh sách thả xuống; `id` phải khác nhau giữa các thẻ
fn choice(ui: &mut egui::Ui, t: &Theme, id: &str, value: &mut u32, names: &[&str]) {
    let style = ui.style_mut();
    style.spacing.button_padding = vec2(12.0, 7.0);
    let w = &mut style.visuals.widgets;
    for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        (v.weak_bg_fill, v.rounding, v.fg_stroke.color) = (t.sel, 8.0.into(), t.text);
    }
    w.hovered.bg_stroke = egui::Stroke::new(1.0_f32, t.accent);
    egui::ComboBox::from_id_salt(id).width(180.0)
        .selected_text(names.get(*value as usize).copied().unwrap_or(names[0]))
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() { ui.selectable_value(value, i as u32, *name); }
        });
}

fn switch(ui: &mut egui::Ui, t: &Theme, on: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    if resp.clicked() { *on = !*on; }
    let x = ui.ctx().animate_bool(resp.id, *on);
    ui.painter().rect_filled(r, 11.0, if *on { t.accent } else { t.dim.gamma_multiply(0.5) });
    ui.painter().circle_filled(pos2(r.left() + 11.0 + 20.0 * x, r.center().y), 7.5, Color32::WHITE);
}

fn slider(ui: &mut egui::Ui, t: &Theme, v: &mut u32, min: u32, max: u32) {
    ui.add_sized([34.0, 20.0], egui::Label::new(RichText::new(v.to_string()).color(t.dim)));
    let (r, resp) = ui.allocate_exact_size(vec2(170.0, 22.0), Sense::click_and_drag());
    if let Some(p) = resp.interact_pointer_pos() {
        *v = min + (((p.x - r.left()) / r.width()).clamp(0.0, 1.0) * (max - min) as f32).round() as u32;
    }
    let knob = pos2(r.left() + r.width() * (*v - min) as f32 / (max - min) as f32, r.center().y);
    ui.painter().line_segment([r.left_center(), r.right_center()], (4.0, t.sel));
    ui.painter().line_segment([r.left_center(), knob], (4.0, t.accent));
    ui.painter().circle_filled(knob, 8.0, t.accent);
}

/// Trả về true khi người dùng bấm đóng
pub fn show(ctx: &egui::Context, cfg: &mut Config, page: &mut usize, history: &mut Vec<(String, String)>) -> bool {
    let t = cfg.theme();
    let before = cfg.numbers();
    let mut back = false;
    egui::CentralPanel::default().frame(egui::Frame::none().fill(t.bg)).show(ctx, |ui| {
        let all = ui.max_rect();
        // Kéo ở bất kỳ vùng trống nào để di chuyển cửa sổ
        if ui.interact(all, ui.id().with("move"), Sense::click_and_drag()).drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let side = Rect::from_min_size(all.min, vec2(210.0, all.height()));
        ui.painter().rect_filled(side, 0.0, t.card);
        let pages = [("\u{E713}", tr("Chung", "General")), ("\u{EA86}", "Plugins"), ("\u{E765}", tr("Phím tắt", "Hotkeys")), ("\u{E790}", tr("Giao diện", "Appearance")), ("\u{E946}", tr("Giới thiệu", "About"))];
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(side.shrink(12.0)), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                ui.painter().rect_filled(r, 9.0, t.accent);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "\u{E945}", icons(18.0), Color32::WHITE);
                ui.label(RichText::new("Spark").size(20.0).strong().color(t.text));
            });
            ui.add_space(14.0);
            for (i, (icon, name)) in pages.iter().enumerate() {
                if item_button(ui, &t, icon, name, *page == i, 186.0) { *page = i; }
            }
        });
        let body = Rect::from_min_max(pos2(side.right() + 24.0, all.top() + 14.0), all.max - vec2(14.0, 14.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(pages[*page].1).size(24.0).strong().color(t.text)).selectable(false));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    back = ui.add(egui::Button::new(RichText::new("\u{E8BB}").font(icons(13.0)).color(t.text)).frame(false).min_size(vec2(32.0, 32.0))).on_hover_text("Esc").clicked();
                });
            });
            egui::ScrollArea::vertical().auto_shrink([false; 2]).drag_to_scroll(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.set_width(ui.available_width() - 10.0);
                match *page {
                    0 => {
                        section(ui, &t, tr("Khởi động", "Startup"));
                        card(ui, &t, "\u{E7E8}", tr("Khởi động cùng Windows", "Start with Windows"), tr("Tự chạy khi đăng nhập", "Run when you sign in"), |ui| switch(ui, &t, &mut cfg.on[STARTUP]));
                        card(ui, &t, "\u{ED1A}", tr("Ẩn khi khởi động", "Start hidden"), tr("Chỉ nằm ở khay hệ thống", "Stay in the system tray"), |ui| switch(ui, &t, &mut cfg.on[HIDE_START]));
                        section(ui, &t, tr("Cửa sổ", "Window"));
                        card(ui, &t, "\u{E9A6}", tr("Luôn mở giữa màn hình", "Always open centered"), tr("Trên màn hình đang có con trỏ", "On the screen with the pointer"), |ui| switch(ui, &t, &mut cfg.on[CENTER]));
                        card(ui, &t, "\u{E890}", tr("Ẩn khi mất focus", "Hide on focus loss"), tr("Bấm ra ngoài để đóng", "Click outside to close"), |ui| switch(ui, &t, &mut cfg.on[HIDE_BLUR]));
                        card(ui, &t, "\u{E81C}", tr("Mục gần đây", "Recent items"), tr("Tối đa 4 mục", "Up to 4 items"), |ui| switch(ui, &t, &mut cfg.on[RECENT]));
                        section(ui, &t, tr("Ngôn ngữ và dữ liệu", "Language and data"));
                        card(ui, &t, "\u{E774}", tr("Ngôn ngữ", "Language"), "", |ui| choice(ui, &t, "lang", &mut cfg.lang, &[tr("Hệ thống", "System"), "Tiếng Việt", "English"]));
                        card(ui, &t, "\u{E74D}", tr("Lịch sử", "History"), tr("Xoá các mục gần đây", "Remove recent items"), |ui| {
                            if button(ui, &t, tr("Xoá", "Clear")) { history.clear(); let _ = fs::remove_file(dir().join("history.txt")); }
                        });
                        card(ui, &t, "\u{E72C}", tr("Đặt lại cài đặt", "Reset settings"), tr("Về mặc định", "Restore defaults"), |ui| {
                            if button(ui, &t, tr("Đặt lại", "Reset")) { *cfg = Config::default(); }
                        });
                    }
                    1 => {
                        for (i, icon, title, sub) in [(PROGRAM, "\u{E71D}", "Program", tr("Tìm ứng dụng", "Search apps")), (EXPLORER, "\u{E8B7}", "Explorer", tr("File ổ C, D; folder:", "Files on C and D; folder:")),
                            (CALC, "\u{E8EF}", "Calculator", tr("Tính biểu thức", "Evaluate expressions")), (WEB, "\u{E721}", "Web Search", "g, yt, gh"), (SHELL, "\u{E756}", "Shell", tr("> lệnh", "> command")),
                            (SYSTEM, "\u{E7E8}", "System Commands", "shutdown, lock…"), (KILL, "\u{E711}", "Process Killer", tr("kill tên", "kill name"))] {
                            card(ui, &t, icon, title, sub, |ui| switch(ui, &t, &mut cfg.on[i]));
                        }
                    }
                    2 => {
                        card(ui, &t, "\u{E765}", tr("Mở Spark", "Open Spark"), "", |ui| choice(ui, &t, "hotkey", &mut cfg.hotkey, &["Alt+Space", "Ctrl+Space", "Alt+Shift+Space"]));
                        section(ui, &t, tr("Trong cửa sổ tìm kiếm", "Inside the search window"));
                        for (key, what) in [("Alt + 1…9", tr("Mở theo số", "Open by number")), ("Ctrl + Enter", tr("Chạy quyền admin", "Run as administrator")),
                            ("Shift + Enter", tr("Mở thư mục chứa", "Open containing folder")), ("Ctrl + Tab", tr("Tự hoàn thành", "Autocomplete")), ("Ctrl + ,", tr("Cài đặt", "Settings"))] {
                            card(ui, &t, "\u{E765}", what, "", |ui| { ui.label(RichText::new(key).color(t.text)); });
                        }
                    }
                    3 => {
                        section(ui, &t, tr("Màu sắc", "Colors"));
                        card(ui, &t, "\u{E706}", "Theme", "", |ui| choice(ui, &t, "theme", &mut cfg.theme, &[tr("Hệ thống", "System"), "Dark", "Light", "Midnight", "Nord"]));
                        card(ui, &t, "\u{E790}", tr("Màu nhấn", "Accent"), tr("A = theo Windows", "A = from Windows"), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for i in (0..=9u32).rev() {
                                let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                                let color = c(if i == 0 { win::system_accent() } else { ACCENTS[i as usize - 1] });
                                ui.painter().circle_filled(r.center(), 9.0, color);
                                if i == 0 { ui.painter().text(r.center(), Align2::CENTER_CENTER, "A", FontId::proportional(12.0), Color32::WHITE); }
                                if cfg.accent == i { ui.painter().circle_stroke(r.center(), 11.5, (2.0, t.text)); }
                                if resp.clicked() { cfg.accent = i; }
                            }
                        });
                        card(ui, &t, "\u{E73A}", tr("Tô dòng chọn theo màu nhấn", "Tint selection with accent"), "", |ui| switch(ui, &t, &mut cfg.on[TINT]));
                        section(ui, &t, tr("Hiệu ứng", "Effects"));
                        card(ui, &t, "\u{E81E}", tr("Nền cửa sổ", "Window background"), tr("Mica cần Windows 11", "Mica needs Windows 11"), |ui| choice(ui, &t, "backdrop", &mut cfg.backdrop, &[tr("Đặc", "Solid"), "Acrylic", "Mica"]));
                        if cfg.backdrop > 0 {
                            card(ui, &t, "\u{E7B3}", tr("Độ đục nền (%)", "Background opacity (%)"), "", |ui| slider(ui, &t, &mut cfg.opacity, 30, 100));
                        }
                        section(ui, &t, tr("Bố cục", "Layout"));
                        card(ui, &t, "\u{E740}", tr("Chiều rộng", "Width"), "", |ui| slider(ui, &t, &mut cfg.width, 480, 800));
                        card(ui, &t, "\u{E8CB}", tr("Chiều cao dòng", "Row height"), "", |ui| slider(ui, &t, &mut cfg.row, 48, 68));
                        card(ui, &t, "\u{E8FD}", tr("Số kết quả", "Result count"), "", |ui| slider(ui, &t, &mut cfg.max, 4, 9));
                        card(ui, &t, "\u{E739}", tr("Bo góc dòng chọn", "Selection rounding"), "", |ui| slider(ui, &t, &mut cfg.radius, 0, 18));
                        card(ui, &t, "\u{E823}", tr("Đồng hồ", "Clock"), "", |ui| switch(ui, &t, &mut cfg.on[CLOCK]));
                        card(ui, &t, "\u{E92E}", tr("Nhãn Alt+số", "Alt+number labels"), "", |ui| switch(ui, &t, &mut cfg.on[BADGES]));
                    }
                    _ => about(ui, &t),
                }
            });
        });
    });
    let after = cfg.numbers();
    if before != after {
        cfg.save();
        cfg.apply();
        if before[17] != after[17] { win::set_hotkey(cfg.hotkey); }
        if before[STARTUP] != after[STARTUP] { startup(cfg.on[STARTUP]); }
    }
    back
}

fn about(ui: &mut egui::Ui, t: &Theme) {
    let id = egui::Id::new("logo");
    let logo = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let image = egui::ColorImage::from_rgba_unmultiplied([96, 96], include_bytes!("../assets/logo96.rgba"));
        let tex = ui.ctx().load_texture("logo", image, Default::default());
        ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    });
    ui.vertical_centered(|ui| {
        ui.add_space(16.0);
        ui.add(egui::Image::new((logo.id(), vec2(88.0, 88.0))));
        ui.label(RichText::new("Spark").size(28.0).strong().color(t.text));
        ui.label(RichText::new(format!("{} {}", tr("Phiên bản", "Version"), env!("CARGO_PKG_VERSION"))).color(t.dim));
        ui.add_space(8.0);
        ui.label(RichText::new(tr("Trình tìm kiếm và khởi chạy nhanh cho Windows, viết bằng Rust thuần.", "A fast native search launcher for Windows, written in pure Rust.")).color(t.text));
        ui.add_space(16.0);
    });
    card(ui, t, "\u{E77B}", tr("Tác giả", "Author"), "", |ui| { ui.label(RichText::new("minhtrong67").color(t.text)); });
    card(ui, t, "\u{E945}", tr("AI hỗ trợ", "AI support"), "", |ui| { ui.label(RichText::new("Claude Sonnet 5.6").color(t.text)); });
}

fn startup(on: bool) {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let exe = format!("\"{}\"", std::env::current_exe().unwrap_or_default().display());
    if on { win::quiet("reg", &["add", key, "/v", "Spark", "/d", &exe, "/f"]); }
    else { win::quiet("reg", &["delete", key, "/v", "Spark", "/f"]); }
}
