#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod guard;
mod icons;
mod memory;
mod system;
mod winapi;
mod services;
mod startup;

use data::{Monitor, Proc};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use slint::winit_030::{winit, WinitWindowAccessor};
use std::hash::{Hash, Hasher};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

slint::include_modules!();

// chỉ số trong cfg
const LANG: usize = 0;
const THEME: usize = 1;
const YOU: usize = 2;
const ACCENT: usize = 3;
const FONT: usize = 4;
const SYSFONT: usize = 5;
const GLASS: usize = 6;
const SPEED: usize = 7;
const START: usize = 8;
const GROUP: usize = 9;
const CONFIRM: usize = 10;
const DENSE: usize = 11;
const TOP: usize = 12;
const REMEMBER: usize = 13;
const MAXIMIZE: usize = 14;
const N: usize = 15;
const DEFAULTS: [usize; N] = [0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0];
const OPTIONS: [usize; N] = [3, 3, 2, 12, 3, 2, 2, 4, 3, 2, 2, 2, 2, 2, 2];

thread_local! { static TOAST: Timer = Timer::default(); }

/// Rút gọn chuỗi cho toast
fn short(s: &str) -> String {
    if s.chars().count() <= 28 { s.to_string() } else { format!("{}…", s.chars().take(27).collect::<String>()) }
}

// 1536 -> "1.50 KB"
fn size(b: f64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b, 0);
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    let digits = if i == 0 || v >= 100.0 { 0 } else if v >= 10.0 { 1 } else { 2 };
    format!("{v:.digits$} {}", U[i])
}
fn rate(b: f64) -> String { size(b) + "/s" }

// (chữ hiển thị, giá trị để sắp xếp)
type Cell = (String, f64);

struct State {
    mon: Monitor,
    page: i32,
    sort: usize,
    desc: bool,
    query: String,
    selected: String,
    // (tiêu đề, nội dung, nút xác nhận; rỗng = chỉ thông báo)
    dialog: Option<(String, String, String)>,
    icons: icons::Icons,
    pending: &'static str, // thao tác đang chờ xác nhận
    shown: Vec<u64>, // băm từng dòng đang hiển thị để bỏ qua dòng không đổi
    status: String,
    cfg: [usize; N],
    sys_vi: bool,
    size: (f32, f32),
    more_icons: bool,
    vi: bool,
    accent: Option<([u8; 3], [u8; 3])>,
    tab: i32,
    perf: i32,
    services: Vec<Vec<String>>,
    startup: Vec<startup::Entry>,
    rows: Rc<VecModel<Row>>,
}

fn text(s: impl Into<String>) -> Cell { (s.into(), 0.0) }
fn mb(b: f64) -> Cell { (size(b), b) }
fn pct(v: f32) -> Cell { (format!("{v:.1}%"), v as f64) }
fn num(v: u32) -> Cell { (v.to_string(), v as f64) }

fn strings(v: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>()))
}

fn config() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("RustManager.cfg")
}

/// Đọc cài đặt dạng khoá=giá trị; thiếu hoặc lỗi thì dùng mặc định
fn load_config() -> ([usize; N], (f32, f32)) {
    let (mut cfg, mut size) = (DEFAULTS, (1100.0, 720.0));
    for l in std::fs::read_to_string(config()).unwrap_or_default().lines() {
        let Some((k, v)) = l.trim().split_once('=') else { continue };
        let Ok(v) = v.trim().parse::<f32>() else { continue };
        match k {
            "w" => size.0 = v.clamp(900.0, 8000.0),
            "h" => size.1 = v.clamp(600.0, 8000.0),
            _ => if let Some(i) = k.strip_prefix('s').and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < N) {
                cfg[i] = (v as usize).min(OPTIONS[i] - 1);
            },
        }
    }
    (cfg, size)
}

fn save_config(cfg: &[usize; N], size: (f32, f32)) {
    let mut s = String::new();
    for (i, v) in cfg.iter().enumerate() { s += &format!("s{i}={v}\n"); }
    s += &format!("w={:.0}\nh={:.0}\n", size.0, size.1);
    let _ = std::fs::write(config(), s);
}

impl State {
    fn tr(&self, vi: &'static str, en: &'static str) -> &'static str {
        if self.vi { vi } else { en }
    }

    fn processes(&self) -> Vec<Proc> {
        if self.cfg[GROUP] == 0 { return self.mon.procs.clone(); }
        let mut map = HashMap::<&str, Proc>::new();
        for p in &self.mon.procs {
            map.entry(&p.name)
                .and_modify(|g| {
                    g.cpu += p.cpu;
                    g.mem += p.mem;
                    g.disk += p.disk;
                    g.count += 1;
                    g.pid = g.pid.min(p.pid);
                })
                .or_insert_with(|| p.clone());
        }
        map.into_values().collect()
    }

    fn table(&self) -> (&'static [&'static str], &'static [f32], Vec<(String, Vec<Cell>)>) {
        match self.page {
            0 => (&["Tên", "PID", "CPU", "RAM", "Disk"], &[4., 1., 1., 1.4, 1.4],
                self.processes().into_iter()
                    .filter(|p| guard::is_windows(p.pid, &p.name, &p.exe) == (self.tab == 1)).map(|p| {
                    let name = if p.count > 1 { format!("{} ({})", p.label, p.count) } else { p.label.clone() };
                    (p.pid.to_string(), vec![text(name), num(p.pid), pct(p.cpu), mb(p.mem as f64),
                        (rate(p.disk), p.disk)])
                }).collect()),
            2 => (&["Tên", "CPU time", "Disk"], &[4., 1., 1.],
                self.mon.history.iter().map(|(n, (cpu, disk))| {
                    let s = *cpu as u64;
                    let time = format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
                    (n.clone(), vec![text(n.clone()), (time, *cpu), mb(*disk as f64)])
                }).collect()),
            3 => (&["Tên", "Trạng thái", "Nhà phát hành", "Lệnh"], &[2., 1., 2., 4.],
                self.startup.iter().enumerate().map(|(i, e)| {
                    let state = if e.enabled { "Enabled" } else { "Disabled" };
                    let scope = if e.user { "" } else { " (hệ thống)" };
                    (i.to_string(), vec![text(e.name.clone()), text(format!("{state}{scope}")), text(e.publisher.clone()), text(e.command.clone())])
                }).collect()),
            4 => {
                let mut m = HashMap::<&str, (u32, f32, u64)>::new();
                for p in &self.mon.procs {
                    let e = m.entry(&p.user).or_default();
                    e.0 += 1;
                    e.1 += p.cpu;
                    e.2 += p.mem;
                }
                (&["User", "Tiến trình", "CPU", "RAM"], &[3., 1., 1., 1.],
                    m.into_iter().map(|(u, (n, c, r))| (u.to_string(), vec![text(u), num(n), pct(c), mb(r as f64)])).collect())
            }
            5 => (&["Tên", "PID", "Trạng thái", "Người dùng", "CPU", "RAM", "Mô tả", "Đường dẫn"], &[2., 0.7, 1., 1., 0.7, 1., 2.5, 3.],
                self.mon.procs.iter().map(|p| (p.pid.to_string(), vec![text(p.name.clone()), num(p.pid),
                    text(p.status.clone()), text(p.user.clone()), pct(p.cpu), mb(p.mem as f64),
                    text(p.label.clone()), text(p.exe.clone())])).collect()),
            6 => (&["Tên", "PID", "Mô tả", "Trạng thái"], &[2., 0.8, 4., 1.],
                self.services.iter().map(|s| (s[0].clone(), vec![text(s[0].clone()),
                    (s[1].clone(), s[1].parse().unwrap_or(0.0)), text(s[2].clone()), text(s[3].clone())])).collect()),
            _ => (&[], &[], Vec::new()),
        }
    }

    fn render(&mut self, ui: &App) {
        self.vi = match self.cfg[LANG] { 1 => false, 2 => true, _ => self.sys_vi };
        ui.set_page(self.page);
        ui.set_selected(self.selected.as_str().into());
        if !self.status.is_empty() {
            let msg = std::mem::take(&mut self.status);
            ui.set_toast(msg.as_str().into());
            ui.set_toast_on(true);
            let w = ui.as_weak();
            TOAST.with(|t| t.start(TimerMode::SingleShot, Duration::from_millis(3200), move || {
                if let Some(u) = w.upgrade() { u.set_toast_on(false); }
            }));
        }
        if ui.get_query() != self.query.as_str() { ui.set_query(self.query.as_str().into()); }
        self.render_bar(ui);
        ui.set_sort_col(self.sort as i32);
        ui.set_desc(self.desc);

        let theme = ui.global::<T>();
        theme.set_mode(self.cfg[THEME] as i32);
        theme.set_accent(self.cfg[ACCENT] as i32);
        theme.set_fs([0.9, 1.0, 1.12][self.cfg[FONT]]);
        theme.set_sys_font(self.cfg[SYSFONT] == 1);
        theme.set_glass(self.cfg[GLASS] == 1);
        theme.set_you(self.cfg[YOU] == 1 && self.accent.is_some());
        if let Some((l, d)) = self.accent {
            theme.set_you_light(slint::Color::from_rgb_u8(l[0], l[1], l[2]));
            theme.set_you_dark(slint::Color::from_rgb_u8(d[0], d[1], d[2]));
        }
        ui.global::<L>().set_vi(self.vi);
        ui.set_tab(self.tab);
        ui.set_perf(self.perf);
        ui.set_compact(self.cfg[DENSE] == 1);
        ui.set_on_top(self.cfg[TOP] == 1);

        let labels: Vec<&str> = self.action_keys().iter().map(|k| match *k {
            "end" => self.tr("Kết thúc", "End task"),
            "eco" => self.tr("Chế độ hiệu quả", "Efficiency mode"),
            "run" => self.tr("Chạy tác vụ mới", "Run new task"),
            "enable" => self.tr("Bật", "Enable"),
            "disable" => self.tr("Tắt", "Disable"),
            "restart" => self.tr("Khởi động lại", "Restart"),
            "services" => self.tr("Mở Services", "Open Services"),
            "clear" => self.tr("Xoá lịch sử", "Delete usage history"),
            other => other,
        }).collect();
        ui.set_actions(strings(&labels));
        ui.set_dlg_input(self.pending == "run");
        let summary = if matches!(self.page, 0 | 4 | 5) {
            let m = &self.mon;
            let last = |q: &std::collections::VecDeque<f32>| *q.back().unwrap_or(&0.0) as f64;
            vec![
                format!("CPU {:.0}%", last(&m.cpu)),
                format!("{} {:.0}%", self.tr("Bộ nhớ", "Memory"), m.used_mem as f64 / m.total_mem as f64 * 100.0),
                format!("{} {}", self.tr("Ổ đĩa", "Disk"), rate(last(&m.io))),
                format!("{} {}", self.tr("Mạng", "Network"), rate(last(&m.down) + last(&m.up))),
            ]
        } else { Vec::new() };
        ui.set_summary(strings(&summary.iter().map(String::as_str).collect::<Vec<_>>()));

        if self.page == 7 {
            let yn = vec![self.tr("Tắt", "Off"), self.tr("Bật", "On")];
            let sys = self.tr("Hệ thống", "System");
            // (khoá cfg, tiêu đề, lựa chọn, kiểu: 0 nút, 1 màu, 2 công tắc, 3 nhóm)
            let list: Vec<(i32, &str, Vec<&str>, i32)> = vec![
                (-1, self.tr("Giao diện", "Appearance"), vec![], 3),
                (LANG as i32, self.tr("Ngôn ngữ", "Language"), vec![sys, "English", "Tiếng Việt"], 0),
                (THEME as i32, self.tr("Chế độ", "Theme"), vec![sys, self.tr("Sáng", "Light"), self.tr("Tối", "Dark")], 0),
                (YOU as i32, self.tr("Material You (màu theo Windows)", "Material You (Windows color)"), yn.clone(), 2),
                (ACCENT as i32, self.tr("Màu chủ đạo", "Accent color"), vec![], 1),
                (FONT as i32, self.tr("Cỡ chữ", "Font size"), vec![self.tr("Nhỏ", "Small"), self.tr("Vừa", "Medium"), self.tr("Lớn", "Large")], 0),
                (SYSFONT as i32, self.tr("Dùng font hệ thống", "Use system font"), yn.clone(), 2),
                (GLASS as i32, self.tr("Hiệu ứng kính mờ", "Frosted glass"), yn.clone(), 2),
                (-1, self.tr("Hành vi", "Behavior"), vec![], 3),
                (SPEED as i32, self.tr("Tốc độ cập nhật", "Update speed"), vec!["1s", "2s", "5s", self.tr("Dừng", "Paused")], 0),
                (START as i32, self.tr("Trang khởi đầu", "Start page"), vec![self.tr("Tiến trình", "Processes"), self.tr("Hiệu năng", "Performance"), self.tr("Chi tiết", "Details")], 0),
                (GROUP as i32, self.tr("Gom tiến trình theo app", "Group by app"), yn.clone(), 2),
                (CONFIRM as i32, self.tr("Hỏi trước khi kết thúc", "Confirm before ending"), yn.clone(), 2),
                (DENSE as i32, self.tr("Mật độ dòng", "Row density"), vec![self.tr("Thoáng", "Comfortable"), self.tr("Gọn", "Compact")], 0),
                (-1, self.tr("Cửa sổ", "Window"), vec![], 3),
                (TOP as i32, self.tr("Luôn ở trên cùng", "Always on top"), yn.clone(), 2),
                (REMEMBER as i32, self.tr("Ghi nhớ kích thước", "Remember size"), yn.clone(), 2),
                (MAXIMIZE as i32, self.tr("Luôn mở phóng to", "Always start maximized"), yn.clone(), 2),
                (99, self.tr("Khôi phục mặc định", "Reset to defaults"), vec![self.tr("Đặt lại", "Reset")], 0),
            ];
            let prefs: Vec<Setting> = list.iter().map(|(key, title, o, kind)| Setting {
                title: (*title).into(),
                options: strings(o),
                sel: self.cfg.get(*key as usize).map_or(-1, |v| *v as i32),
                kind: *kind,
                enabled: !(*key == ACCENT as i32 && self.cfg[YOU] == 1 && self.accent.is_some()),
                key: *key,
            }).collect();
            ui.set_prefs(ModelRc::new(VecModel::from(prefs)));
            return;
        }
        if self.page == 1 {
            self.render_perf(ui);
            return;
        }

        let (titles, weights, mut data) = self.table();
        let q = self.query.to_lowercase();
        data.retain(|(_, c)| q.is_empty() || c.iter().any(|c| c.0.to_lowercase().contains(&q)));
        if self.sort < titles.len() {
            let i = self.sort;
            data.sort_by(|a, b| a.1[i].1.total_cmp(&b.1[i].1)
                .then_with(|| a.1[i].0.to_lowercase().cmp(&b.1[i].0.to_lowercase())));
            if self.desc { data.reverse(); }
        }
        let titles: Vec<&str> = titles.iter().map(|t| if self.vi { *t } else {
            match *t { "Tên" => "Name", "Trạng thái" => "Status", "Lệnh" => "Command", "Tiến trình" => "Processes",
                "Đường dẫn" => "Path", "Nhà phát hành" => "Publisher", "Người dùng" => "User", "Mô tả" => "Description", other => other }
        }).collect();
        ui.set_titles(strings(&titles));
        let sum: f32 = weights.iter().sum();
        let mut at = 0.0;
        let offsets: Vec<f32> = weights.iter().map(|w| { let o = at; at += w / sum; o }).collect();
        ui.set_offsets(ModelRc::new(VecModel::from(offsets)));
        ui.set_weights(ModelRc::new(VecModel::from(weights.iter().map(|w| w / sum).collect::<Vec<_>>())));

        // tên -> exe để lấy icon và đánh giá rủi ro
        let exes: HashMap<&str, &str> = self.mon.procs.iter()
            .filter(|p| !p.exe.is_empty()).map(|p| (p.name.as_str(), p.exe.as_str())).collect();

        // Cập nhật tại chỗ để giữ vị trí cuộn, chỉ đụng vào dòng thay đổi
        self.shown.truncate(data.len());
        let (mut budget, mut pending) = (24u32, false);
        for (i, (id, cells)) in data.iter().enumerate() {
            let name = cells[0].0.split(" (").next().unwrap_or_default();
            let (exe, locked) = match self.page {
                0 | 5 => {
                    let pid = id.parse().unwrap_or(0);
                    let p = self.mon.procs.iter().find(|p| p.pid == pid);
                    let (n, e) = p.map_or((name, ""), |p| (p.name.as_str(), p.exe.as_str()));
                    (exes.get(n).copied().unwrap_or(e).to_string(),
                        guard::is_windows(pid, n, e) || pid == std::process::id())
                }
                2 => (exes.get(name).copied().unwrap_or_default().to_string(), false),
                3 => (id.parse::<usize>().ok().and_then(|i| self.startup.get(i))
                    .map(|e| exe_of(&e.command)).unwrap_or_default(), false),
                6 => (String::new(), guard::critical_service(id)),
                _ => (String::new(), false),
            };
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (id, &exe, locked).hash(&mut h);
            cells.iter().for_each(|c| c.0.hash(&mut h));
            let h = h.finish();
            if self.shown.get(i) == Some(&h) { continue; }

            let (icon, deferred) = self.icons.get(&exe, &mut budget);
            pending |= deferred;
            let h = if deferred { 0 } else { h };
            let c: Vec<SharedString> = cells.iter().map(|c| c.0.as_str().into()).collect();
            let row = Row {
                id: id.as_str().into(),
                c: ModelRc::new(VecModel::from(c)),
                has_icon: icon.is_some(),
                icon: icon.unwrap_or_default(),
                letter: name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into(),
                locked,
                heat: ModelRc::new(VecModel::from(self.heat(cells))),
            };
            if i < self.rows.row_count() { self.rows.set_row_data(i, row) } else { self.rows.push(row) }
            if i < self.shown.len() { self.shown[i] = h } else { self.shown.push(h) }
        }
        self.more_icons = pending;
        while self.rows.row_count() > data.len() {
            self.rows.remove(self.rows.row_count() - 1);
        }
    }

    fn render_perf(&self, ui: &App) {
        let m = &self.mon;
        let stat = |label: &str, value: String, fill: f32| Stat { label: label.into(), value: value.into(), fill };
        let last = |q: &std::collections::VecDeque<f32>| *q.back().unwrap_or(&0.0);
        // đồ thị mạng/đĩa tự co theo đỉnh
        let scaled = |q: &std::collections::VecDeque<f32>| {
            let max = q.iter().copied().fold(1024.0, f32::max);
            q.iter().map(|v| v / max * 100.0).collect::<Vec<_>>()
        };
        let peak = |q: &std::collections::VecDeque<f32>| rate(q.iter().copied().fold(0.0, f32::max) as f64);
        let (graph, head, sub, stats) = match self.perf {
            0 => {
                let up = sysinfo::System::uptime();
                let mut s = vec![
                    stat(self.tr("Tốc độ", "Speed"), format!("{:.2} GHz", m.mhz as f64 / 1000.0), -1.0),
                    stat(self.tr("Số luồng", "Logical processors"), m.cores.len().to_string(), -1.0),
                    stat(self.tr("Tiến trình", "Processes"), m.procs.len().to_string(), -1.0),
                    stat(self.tr("Thời gian hoạt động", "Up time"), format!("{}d {:02}:{:02}", up / 86400, up / 3600 % 24, up / 60 % 60), -1.0),
                ];
                s.extend(m.cores.iter().enumerate().map(|(i, c)| stat(&format!("CPU {i}"), format!("{c:.0}%"), c / 100.0)));
                (m.cpu.iter().copied().collect(), format!("{:.0}%", last(&m.cpu)), m.brand.clone(), s)
            }
            1 => {
                let (used, total) = (m.used_mem as f64, m.total_mem as f64);
                (m.ram.iter().copied().collect(), format!("{} / {}", size(used), size(total)), "RAM".to_string(), vec![
                    stat(self.tr("Đang dùng", "In use"), size(used), (used / total) as f32),
                    stat(self.tr("Còn trống", "Available"), size(total - used), ((total - used) / total) as f32),
                    stat(self.tr("Tổng", "Total"), size(total), -1.0),
                    stat("Swap", format!("{} / {}", size(m.swap.0 as f64), size(m.swap.1 as f64)), m.swap.0 as f32 / m.swap.1.max(1) as f32),
                ])
            }
            2 => {
                let mut s = vec![stat(self.tr("Đỉnh gần đây", "Recent peak"), peak(&m.io), -1.0)];
                s.extend(m.disks.iter().map(|d| {
                    let (total, free) = (d.total_space(), d.available_space());
                    stat(&format!("{} · {}", d.mount_point().display(), d.file_system().to_string_lossy()),
                        format!("{} {}", size(free as f64), self.tr("trống", "free")),
                        (total - free) as f32 / total.max(1) as f32)
                }));
                (scaled(&m.io), rate(last(&m.io) as f64), self.tr("Đọc + ghi của các tiến trình", "Process read + write").to_string(), s)
            }
            _ => (scaled(&m.down), rate(last(&m.down) as f64), self.tr("Tải xuống", "Download").to_string(), vec![
                stat(self.tr("Tải xuống", "Download"), rate(last(&m.down) as f64), -1.0),
                stat(self.tr("Tải lên", "Upload"), rate(last(&m.up) as f64), -1.0),
                stat(self.tr("Đỉnh tải xuống", "Peak download"), peak(&m.down), -1.0),
                stat(self.tr("Đỉnh tải lên", "Peak upload"), peak(&m.up), -1.0),
            ]),
        };
        ui.set_graph(ModelRc::new(VecModel::from(graph)));
        ui.set_headline(head.into());
        ui.set_subline(sub.into());
        ui.set_stats(ModelRc::new(VecModel::from(stats)));
    }

    fn go(&mut self, page: i32) {
        self.page = page;
        self.selected.clear();
        self.query.clear();
        self.status.clear();
        self.dialog = None;
        self.shown.clear();
        self.pending = "";
        self.sort = if page == 0 { 3 } else if page == 2 { 1 } else { 0 };
        self.desc = page == 0 || page == 2;
        if page == 3 { self.startup = startup::list(); }
        if page == 6 { self.services = services::list(); }
    }

    fn render_bar(&self, ui: &App) {
        let m = &self.mon;
        let up = sysinfo::System::uptime();
        let pct = m.used_mem as f64 / m.total_mem as f64 * 100.0;
        let items = [
            format!("CPU {:.0}%", m.cpu.back().unwrap_or(&0.0)),
            format!("RAM {pct:.0}% · {}", size(m.used_mem as f64)),
            format!("{} {}", m.procs.len(), self.tr("tiến trình", "processes")),
            format!("{} {}d {:02}:{:02}", self.tr("Hoạt động", "Up"), up / 86400, up / 3600 % 24, up / 60 % 60),
        ];
        ui.set_bar(strings(&items.iter().map(String::as_str).collect::<Vec<_>>()));
        ui.set_bar_right(match self.cfg[SPEED] {
            3 => self.tr("Đã dừng cập nhật", "Updates paused").into(),
            i => format!("{} {}s", self.tr("Cập nhật mỗi", "Refresh"), [1, 2, 5][i]),
        }.into());
    }

    fn save(&self) { save_config(&self.cfg, self.size); }

    fn action_keys(&self) -> Vec<&'static str> {
        match self.page {
            0 if self.tab == 0 => vec!["end", "eco", "run"],
            0 => vec!["run"],
            5 => vec!["end", "run"],
            3 => vec!["enable", "disable"],
            6 => vec!["start", "stop", "restart", "services"],
            2 => vec!["clear"],
            _ => vec![],
        }
    }

    fn heat(&self, cells: &[Cell]) -> Vec<f32> {
        let scales: &[(usize, f64)] = match self.page {
            0 => &[(2, 25.0), (3, 1.5e9), (4, 5e6)],
            5 => &[(4, 25.0), (5, 1.5e9)],
            4 => &[(2, 25.0), (3, 4e9)],
            _ => &[],
        };
        (0..cells.len()).map(|i| scales.iter().find(|s| s.0 == i)
            .map_or(0.0, |s| (cells[i].1 / s.1).clamp(0.0, 1.0).sqrt() as f32)).collect()
    }

    fn done(&self, ok: bool, vi: &'static str, en: &'static str, name: &str) -> String {
        if ok { format!("{}: {}", self.tr(vi, en), short(name)) }
        else { self.tr("Thất bại. Thử chạy bằng Admin.", "Failed. Try running as Admin.").into() }
    }

    fn act(&mut self, i: i32) {
        let Some(&key) = self.action_keys().get(i as usize) else { return };
        if !matches!(key, "run" | "services" | "clear") && self.selected.is_empty() { return; }
        let sel = self.selected.clone();
        match key {
            "end" => self.ask_end(),
            "eco" => {
                let Some((pid, name)) = self.target().map(|p| (p.pid, p.name.clone())) else { return };
                let group = self.cfg[GROUP] == 1;
                let n = self.mon.procs.iter()
                    .filter(|p| if group { p.name == name } else { p.pid == pid })
                    .filter(|p| p.pid != std::process::id() && !guard::is_windows(p.pid, &p.name, &p.exe))
                    .filter(|p| winapi::efficiency(p.pid)).count();
                self.status = if n > 0 { format!("{}: {}", self.tr("Chế độ hiệu quả", "Efficiency mode"), short(&name)) }
                    else { self.tr("Không áp dụng được", "Could not apply").into() };
            }
            "run" => {
                self.pending = "run";
                self.dialog = Some((self.tr("Chạy tác vụ mới", "Run new task").into(),
                    self.tr("Nhập chương trình, thư mục hoặc địa chỉ web.", "Enter a program, folder or web address.").into(),
                    self.tr("Chạy", "Run").into()));
            }
            "enable" | "disable" => {
                let entry = sel.parse::<usize>().ok().and_then(|i| self.startup.get(i)).cloned();
                let Some(e) = entry else { return };
                self.status = if !e.user {
                    self.tr("Mục hệ thống, không thể đổi", "System entry, read-only").into()
                } else if startup::set_enabled(&e.name, key == "enable", e.folder).is_ok() {
                    String::new()
                } else {
                    self.tr("Cần quyền Admin", "Needs Admin").into()
                };
                self.startup = startup::list();
            }
            "start" => {
                let ok = services::control("start", &sel);
                self.status = self.done(ok, "Đã bật", "Started", &sel);
                self.services = services::list();
            }
            "stop" | "restart" => {
                if guard::critical_service(&sel) {
                    self.dialog = Some((self.tr("Không thể dừng", "Cannot stop").into(),
                        format!("{}: {}", short(&sel), self.tr("service cốt lõi của Windows.", "core Windows service.")),
                        String::new()));
                } else {
                    self.pending = key;
                    self.dialog = Some((self.tr("Xác nhận", "Confirm").into(),
                        format!("{}: {}", short(&sel), self.tr("app phụ thuộc có thể ngừng chạy.", "dependent apps may stop.")),
                        self.tr("Đồng ý", "Continue").into()));
                }
            }
            "services" => { system::run("services.msc"); }
            "clear" => {
                self.mon.history.clear();
                self.status = self.tr("Đã xoá lịch sử", "History cleared").into();
            }
            _ => {}
        }
    }

    fn target(&self) -> Option<&Proc> {
        let pid: u32 = self.selected.parse().ok()?;
        self.mon.procs.iter().find(|p| p.pid == pid)
    }

    fn ask_end(&mut self) {
        let Some(p) = self.target() else { return };
        let name = p.name.clone();
        if guard::is_windows(p.pid, &p.name, &p.exe) || p.pid == std::process::id() {
            self.dialog = Some((self.tr("Không được phép tắt", "Not allowed").into(),
                format!("{name}: {}", self.tr("tiến trình của Windows hoặc của chính ứng dụng, chỉ được xem.", "Windows or own process, view only.")),
                String::new()));
        } else if self.cfg[CONFIRM] == 1 {
            self.dialog = Some((self.tr("Kết thúc tiến trình?", "End process?").into(),
                format!("{name}: {}", self.tr("dữ liệu chưa lưu sẽ bị mất.", "unsaved data will be lost.")),
                self.tr("Kết thúc", "End task").into()));
        } else {
            self.kill_selected();
        }
    }

    fn answer(&mut self, ok: bool, text: String) {
        let pending = std::mem::take(&mut self.pending);
        let can_run = self.dialog.take().is_some_and(|d| !d.2.is_empty());
        if !ok || !can_run { return; }
        let sel = self.selected.clone();
        match pending {
            "run" => {
                let t = text.trim();
                if !t.is_empty() {
                    self.status = if system::run(t) { short(t) } else { self.tr("Không chạy được", "Could not run").into() };
                }
            }
            "stop" => {
                let ok = services::control("stop", &sel);
                self.status = self.done(ok, "Đã dừng", "Stopped", &sel);
            }
            "restart" => {
                let ok = services::restart(&sel);
                self.status = self.done(ok, "Đã khởi động lại", "Restarted", &sel);
            }
            _ => self.kill_selected(),
        }
        if self.page == 6 { self.services = services::list(); }
    }

    fn kill_selected(&mut self) {
        let Some((pid, name)) = self.target().map(|p| (p.pid, p.name.clone())) else { return };
        let group = self.cfg[GROUP] == 1 && self.page == 0;
        // Không bao giờ tắt tiến trình Windows, kể cả khi cùng tên
        let done = self.mon.procs.iter()
            .filter(|p| if group { p.name == name } else { p.pid == pid })
            .filter(|p| p.pid != std::process::id() && !guard::is_windows(p.pid, &p.name, &p.exe))
            .fold(false, |done, p| self.mon.kill(p.pid) || done);
        self.status = if done { format!("{}: {}", self.tr("Đã kết thúc", "Ended"), short(&name)) }
            else { self.tr("Thất bại. Thử chạy bằng Admin.", "Failed. Try running as Admin.").into() };
        self.selected.clear();
    }

    fn choose(&mut self, i: i32, option: i32) {
        let i = i as usize;
        match self.cfg.get_mut(i) {
            Some(v) => *v = option as usize,
            None => self.cfg = DEFAULTS,
        }
        self.save();
    }
}

use startup::exe_of;

fn main() -> Result<(), slint::PlatformError> {
    let ui = App::new()?;
    let rows = Rc::new(VecModel::<Row>::default());
    ui.set_rows(ModelRc::from(rows.clone()));

    let (cfg, size) = load_config();

    let mut state = State {
        mon: Monitor::new(),
        page: 0,
        sort: 3,
        desc: true,
        query: String::new(),
        selected: String::new(),
        dialog: None,
        icons: Default::default(),
        shown: Vec::new(),
        pending: "",
        status: String::new(),
        cfg,
        sys_vi: system::is_vietnamese(),
        size,
        more_icons: false,
        vi: true,
        accent: system::accent().map(system::tones),
        tab: 0,
        perf: 0,
        services: Vec::new(),
        startup: Vec::new(),
        rows,
    };
    state.go([0, 1, 5][cfg[START]]);
    state.render(&ui);
    let st = Rc::new(RefCell::new(state));

    // Cửa sổ: áp dụng kích thước đã nhớ hoặc phóng to trước khi hiện
    if cfg[MAXIMIZE] == 1 {
        ui.window().set_maximized(true);
    } else if cfg[REMEMBER] == 1 {
        ui.window().set_size(slint::LogicalSize::new(size.0, size.1));
    }
    let save_window = {
        let st = st.clone();
        move |ui: &App| {
            let mut s = st.borrow_mut();
            let w = ui.window();
            if !w.is_maximized() && !w.is_minimized() {
                let sz = w.size().to_logical(w.scale_factor());
                if sz.width >= 600.0 && sz.height >= 400.0 { s.size = (sz.width, sz.height); }
            }
            s.save();
        }
    };
    {
        let (w, save) = (ui.as_weak(), save_window.clone());
        ui.window().on_close_requested(move || {
            if let Some(u) = w.upgrade() { save(&u); }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let (w, save) = (ui.as_weak(), save_window.clone());
        ui.on_close_app(move || {
            if let Some(u) = w.upgrade() { save(&u); }
            let _ = slint::quit_event_loop();
        });
    }
    {
        let w = ui.as_weak();
        ui.on_minimize(move || { if let Some(u) = w.upgrade() { u.window().set_minimized(true); } });
        let w = ui.as_weak();
        ui.on_toggle_max(move || {
            if let Some(u) = w.upgrade() {
                let now = !u.window().is_maximized();
                u.window().set_maximized(now);
                u.set_win_max(now);
            }
        });
        let w = ui.as_weak();
        ui.on_drag_window(move || {
            if let Some(u) = w.upgrade() { u.window().with_winit_window(|win| { let _ = win.drag_window(); }); }
        });
        let w = ui.as_weak();
        ui.on_resize_window(move |d| {
            use winit::window::ResizeDirection as R;
            let dir = match d { 0 => R::North, 1 => R::South, 2 => R::West, 3 => R::East, 4 => R::NorthWest, 5 => R::NorthEast, 6 => R::SouthWest, _ => R::SouthEast };
            if let Some(u) = w.upgrade() { u.window().with_winit_window(|win| { let _ = win.drag_resize_window(dir); }); }
        });
    }

    // Mỗi sự kiện: đổi state rồi vẽ lại
    macro_rules! hook {
        ($on:ident, |$s:ident $(, $a:ident)*| $body:expr) => {{
            let st = st.clone();
            let weak = ui.as_weak();
            ui.$on(move |$($a),*| {
                let Some(ui) = weak.upgrade() else { return };
                let mut $s = st.borrow_mut();
                $body;
                $s.render(&ui);
            });
        }};
    }
    hook!(on_go, |s, page| s.go(page));
    hook!(on_search, |s, q| s.query = q.to_string());
    hook!(on_sort_by, |s, col| {
        let col = col as usize;
        s.desc = s.sort == col && !s.desc;
        s.sort = col;
    });
    hook!(on_pick, |s, id| {
        s.selected = id.to_string();
    });
    hook!(on_act, |s, i| s.act(i));
    hook!(on_dialog, |s, ok, text| s.answer(ok, text.to_string()));
    hook!(on_choose, |s, i, o| s.choose(i, o));
    hook!(on_perf_to, |s, i| s.perf = i);
    hook!(on_tab_to, |s, i| {
        s.tab = i;
        s.selected.clear();
    });

    // Lần đo thứ hai sau khi cửa sổ đã hiện, để CPU/Disk có số liệu
    {
        let (st, w) = (st.clone(), ui.as_weak());
        Timer::single_shot(Duration::from_millis(300), move || {
            if let Some(u) = w.upgrade() {
                let mut s = st.borrow_mut();
                s.mon.refresh();
                s.render(&u);
            }
        });
    }

    let timer = Timer::default();
    let weak = ui.as_weak();
    let (mut tick, mut hidden, mut age) = (0u32, 0u32, 0u32);
    timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = st.borrow_mut();
        if ui.window().is_minimized() {
            // Thu nhỏ: không vẽ, lấy mẫu thưa và trả RAM
            hidden += 1;
            if hidden == 1 { memory::trim(); }
            if hidden % 20 == 0 { s.mon.refresh(); }
            tick = 999;
            return;
        }
        hidden = 0;
        age += 1;
        tick += 1;
        ui.set_win_max(ui.window().is_maximized());
        if age == 12 { memory::trim(); }
        let due = s.cfg[SPEED] < 3 && tick >= [4, 8, 20][s.cfg[SPEED]];
        if due {
            tick = 0;
            s.mon.refresh();
        }
        if due || s.more_icons { s.render(&ui); }
    });

    ui.show()?;
    #[cfg(windows)]
    ui.window().with_winit_window(|w| {
        use winit::platform::windows::WindowExtWindows;
        w.set_undecorated_shadow(true);
    });
    ui.run()
}
