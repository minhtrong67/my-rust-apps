#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod config;
mod icons;
mod index;
mod mft;
mod providers;

use config::Config;
use global_hotkey::{hotkey::{Code, HotKey, Modifiers}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use index::Index;
use providers::Action;
use std::{collections::VecDeque, os::windows::process::CommandExt, process::Command, cell::Cell};

#[link(name = "user32")]
extern "system" { fn MessageBeep(kind: u32) -> i32; }
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn SetProcessWorkingSetSize(process: isize, min: usize, max: usize) -> i32;
}
/// Trả các trang nhớ đang rảnh cho Windows khi app chạy ngầm.
fn trim_memory() { unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } }

fn run(a: &Action, folder: bool) {
    match a {
        Action::Open(t) => {
            let p = std::path::Path::new(t);
            open_as_user(if folder && p.is_file() { p.parent().unwrap_or(p) } else { p }.as_os_str());
        }
        Action::Copy(t) => { if let Ok(mut c) = arboard::Clipboard::new() { let _ = c.set_text(t.clone()); } }
        Action::Run(exe, args, _) => { let _ = Command::new(exe).args(args.split(' ')).spawn(); }
        Action::Shell(ps, s) => {
            let (exe, flag) = if *ps { ("powershell", "-NoExit -Command ") } else { ("cmd", "/K ") };
            let _ = Command::new(exe).raw_arg(flag).raw_arg(s).spawn();
        }
    }
}
use slint::winit_030::{winit::platform::windows::{CornerPreference, WindowExtWindows}, WinitWindowAccessor};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{cell::RefCell, rc::Rc, sync::{mpsc, Arc, RwLock}, time::Duration};
use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, Icon, TrayIconBuilder};

slint::include_modules!();

type Shared<T> = Arc<RwLock<T>>;

/// App chạy quyền admin nên phải tự khởi động bằng Task Scheduler (khóa Run bị Windows chặn).
fn schtasks(args: &[&str]) -> bool {
    Command::new("schtasks").args(args).creation_flags(0x0800_0000)
        .output().is_ok_and(|o| o.status.success())
}
fn set_autostart(on: bool) {
    if !on { schtasks(&["/Delete", "/TN", "Lumin", "/F"]); return; }
    let Ok(exe) = std::env::current_exe() else { return };
    let tr = format!("\"{}\"", exe.display());
    schtasks(&["/Create", "/TN", "Lumin", "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"]);
}

/// Mở qua Explorer để app/tệp được mở KHÔNG kế thừa quyền admin.
fn open_as_user(target: &std::ffi::OsStr) {
    let mut quoted = std::ffi::OsString::from("\"");
    quoted.push(target);
    quoted.push("\"");
    let _ = Command::new("explorer").raw_arg(quoted).spawn();
}

fn color(hex: &str) -> slint::Color {
    let v = u32::from_str_radix(hex.trim().trim_start_matches('#'), 16).unwrap_or(0x4f8cff);
    slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn show(ui: &Launcher) {
    ui.set_query("".into());
    ui.set_items(ModelRc::default());
    ui.set_selected(0);
    let _ = ui.show();
    // Cửa sổ winit chỉ chắc chắn tồn tại sau một vòng sự kiện.
    let weak = ui.as_weak();
    Timer::single_shot(Duration::from_millis(30), move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.window().with_winit_window(|w| {
            w.set_skip_taskbar(true);
            w.set_corner_preference(CornerPreference::Round);
            if let Some(m) = w.current_monitor() {
                let (s, me, o) = (m.size(), w.outer_size(), m.position());
                w.set_outer_position(slint::winit_030::winit::dpi::PhysicalPosition::new(
                    o.x + (s.width as i32 - me.width as i32) / 2, o.y + s.height as i32 / 5));
            }
            w.focus_window();
        });
        ui.invoke_focus_input();
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = single_instance::SingleInstance::new("lumin-launcher")?;
    if !instance.is_single() { return Ok(()); }

    let ui = Launcher::new()?;
    let settings = SettingsWindow::new()?;
    let cfg: Shared<Config> = Arc::new(RwLock::new(Config::load()));
    let index: Shared<Arc<Index>> = Default::default();
    let acts: Rc<RefCell<Vec<Action>>> = Default::default();
    let armed = Rc::new(Cell::new(-1));
    let clips: Shared<VecDeque<String>> = Default::default();
    {
        let (cfg, clips) = (cfg.clone(), clips.clone());
        std::thread::spawn(move || {
            let mut board = arboard::Clipboard::new().ok();
            loop {
                std::thread::sleep(Duration::from_millis(800));
                if !cfg.read().unwrap().clipboard { clips.write().unwrap().clear(); continue; }
                let Some(t) = board.as_mut().and_then(|b| b.get_text().ok()) else { continue };
                let mut c = clips.write().unwrap();
                if t.is_empty() || t.len() > 20_000 || c.front() == Some(&t) { continue; }
                c.retain(|x| x != &t);
                c.push_front(t);
                c.truncate(50);
            }
        });
    }

    // Một luồng quét duy nhất: quét khi được yêu cầu hoặc mỗi 15 phút.
    let (rescan, rx) = mpsc::channel::<()>();
    {
        let (cfg, index, weak) = (cfg.clone(), index.clone(), ui.as_weak());
        std::thread::spawn(move || loop {
            let c = cfg.read().unwrap().clone();
            let new = Arc::new(Index::build(&c.roots, &c.excludes, c.hidden));
            let n = new.len();
            *index.write().unwrap() = new;
            trim_memory();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_status(format!("{n} mục   Enter: mở   Ctrl+Enter: mở thư mục chứa").into());
            });
            let _ = rx.recv_timeout(Duration::from_secs(300));
            while rx.try_recv().is_ok() {}
        });
    }
    ui.set_status("Đang lập chỉ mục lần đầu…".into());

    let apply = {
        let (u, s) = (ui.as_weak(), settings.as_weak());
        move |c: &Config| {
            let (u, s) = (u.unwrap(), s.unwrap());
            let (bg, fg) = match c.theme.as_str() {
                "Sáng" => ("#fafafa", "#18181b"),
                "Zinc" => ("#18181b", "#fafafa"),
                "Slate" => ("#0f172a", "#f1f5f9"),
                "Mocha" => ("#1e1e2e", "#cdd6f4"),
                "Nord" => ("#2e3440", "#eceff4"),
                "Dracula" => ("#282a36", "#f8f8f2"),
                "Tùy chỉnh" => (c.bg.as_str(), c.fg.as_str()),
                _ => ("#1f2228", "#f1f3f7"),
            };
            let t = u.global::<Theme>();
            t.set_bg(color(bg));
            t.set_fg(color(fg));
            t.set_accent(color(&c.accent));
            t.set_anim(c.anim as i64);
            t.set_font(c.font.as_str().into());
            t.set_size(c.font_size as f32);
            t.set_radius(c.radius as f32);
            t.set_show_path(c.show_path);
            u.set_win_w(c.width as f32);
            u.set_win_h(c.height as f32);
            let t = s.global::<Theme>();
            t.set_bg(color("#f3f3f3"));
            t.set_fg(color("#171a21"));
        }
    };
    apply(&cfg.read().unwrap());

    {
        let (weak, index, cfg, acts, clips, armed) = (ui.as_weak(), index.clone(), cfg.clone(), acts.clone(), clips.clone(), armed.clone());
        ui.on_search(move |q| {
            let ui = weak.unwrap();
            let ix = index.read().unwrap().clone();
            let hits = providers::query(&q, &ix, &cfg.read().unwrap(), &clips.read().unwrap());
            let mut found = Vec::new();
            let items: Vec<Item> = hits.into_iter().map(|h| {
                found.push(h.act);
                let icon = match found.last() { Some(Action::Open(p)) => icons::get(p), _ => None };
                Item { name: h.name.into(), path: h.sub.into(), tag: h.tag.into(), has_icon: icon.is_some(), icon: icon.unwrap_or_default() }
            }).collect();
            *acts.borrow_mut() = found;
            armed.set(-1);
            ui.set_selected(0);
            ui.set_items(ModelRc::new(VecModel::from(items)));
        });
    }
    {
        let (weak, acts, cfg, armed) = (ui.as_weak(), acts.clone(), cfg.clone(), armed.clone());
        ui.on_launch(move |i, folder| {
            let ui = weak.unwrap();
            if i < 0 || i as usize >= ui.get_items().row_count() { return; }
            let Some(a) = acts.borrow().get(i as usize).cloned() else { return };
            if matches!(a, Action::Run(_, _, true)) && armed.get() != i {
                armed.set(i);
                ui.set_status("Nhấn Enter lần nữa để xác nhận".into());
                return;
            }
            armed.set(-1);
            if cfg.read().unwrap().sound { unsafe { MessageBeep(0x40); } }
            run(&a, folder);
            let _ = ui.hide();
        });
    }
    let weak = ui.as_weak();
    ui.on_dismiss(move || { let _ = weak.unwrap().hide(); });

    let open_settings = {
        let (s, cfg) = (settings.as_weak(), cfg.clone());
        move || {
            let (s, c) = (s.unwrap(), cfg.read().unwrap().clone());
            s.set_roots(c.roots.join(";").into());
            s.set_excludes(c.excludes.join(";").into());
            s.set_hidden_files(c.hidden);
            s.set_theme(c.theme.into());
            s.set_bg_hex(c.bg.into());
            s.set_fg_hex(c.fg.into());
            s.set_shortcuts(c.shortcuts.into());
            s.set_w(c.width as i32);
            s.set_h(c.height as i32);
            s.set_anim(c.anim as i32);
            s.set_font(c.font.into());
            s.set_font_size(c.font_size as i32);
            s.set_radius(c.radius as i32);
            s.set_show_path(c.show_path);
            s.set_hide_blur(c.hide_blur);
            s.set_sound(c.sound);
            s.set_clipboard(c.clipboard);
            s.set_accent(c.accent.into());
            s.set_max_results(c.max_results as i32);
            s.set_autostart(schtasks(&["/Query", "/TN", "Lumin"]));
            let _ = s.show();
        }
    };
    {
        let (weak, open_settings) = (ui.as_weak(), open_settings.clone());
        ui.on_settings(move || { let _ = weak.unwrap().hide(); open_settings(); });
    }
    {
        let (s, cfg, apply) = (settings.as_weak(), cfg.clone(), apply.clone());
        settings.on_save(move || {
            let s = s.unwrap();
            let split = |v: SharedString| v.split(';').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect();
            let c = Config {
                roots: split(s.get_roots()), excludes: split(s.get_excludes()),
                hidden: s.get_hidden_files(), theme: s.get_theme().into(), bg: s.get_bg_hex().into(), fg: s.get_fg_hex().into(),
                shortcuts: s.get_shortcuts().into(), width: s.get_w() as u32, height: s.get_h() as u32,
                anim: s.get_anim() as u32,
                font: s.get_font().into(), font_size: s.get_font_size() as u32, radius: s.get_radius() as u32,
                show_path: s.get_show_path(), hide_blur: s.get_hide_blur(), sound: s.get_sound(), clipboard: s.get_clipboard(),
                accent: s.get_accent().into(), max_results: s.get_max_results() as usize,
            };
            c.save();
            apply(&c);
            *cfg.write().unwrap() = c;
            set_autostart(s.get_autostart());
            let _ = rescan.send(());
            let _ = s.hide();
        });
    }

    // Khay hệ thống
    let menu = Menu::new();
    for (id, text) in [("open", "Mở tìm kiếm"), ("settings", "Cài đặt"), ("quit", "Thoát")] {
        menu.append(&MenuItem::with_id(id, text, true, None))?;
    }
    let rgba = include_bytes!("../ui/tray.rgba").to_vec();
    let _tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Lumin")
        .with_icon(Icon::from_rgba(rgba, 32, 32)?).build()?;

    let weak = ui.as_weak();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            match e.id.0.as_str() {
                "open" => show(&ui),
                "settings" => ui.invoke_settings(),
                _ => { let _ = slint::quit_event_loop(); }
            }
        });
    }));

    // Phím tắt toàn cục
    let manager = GlobalHotKeyManager::new()?;
    let alt_space = manager.register(HotKey::new(Some(Modifiers::ALT), Code::Space)).is_ok();
    let key = if alt_space {
        "Alt+Space"
    } else if manager.register(HotKey::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::Space)).is_ok() {
        "Alt+Shift+Space (Alt+Space đang bị app khác chiếm)"
    } else {
        "chuột phải biểu tượng khay (phím tắt bị chiếm)"
    };
    ui.set_hotkey(key.into());
    let weak = ui.as_weak();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state != HotKeyState::Pressed { return; }
        let _ = weak.upgrade_in_event_loop(|ui| {
            if ui.window().is_visible() { let _ = ui.hide(); } else { show(&ui); }
        });
    }));
    if !alt_space {
        let weak = ui.as_weak();
        Timer::single_shot(Duration::from_millis(200), move || { if let Some(ui) = weak.upgrade() { show(&ui); } });
    }

    // Tự ẩn khi mất focus
    let focus = Timer::default();
    let (weak, mut had, cfg_blur) = (ui.as_weak(), false, cfg.clone());
    focus.start(TimerMode::Repeated, Duration::from_millis(200), move || {
        let Some(ui) = weak.upgrade() else { return };
        if !ui.window().is_visible() {
            if had { trim_memory(); }
            had = false;
            return;
        }
        let now = ui.window().with_winit_window(|w| w.has_focus()).unwrap_or(false);
        if had && !now && cfg_blur.read().unwrap().hide_blur { let _ = ui.hide(); trim_memory(); }
        had = now;
    });

    slint::run_event_loop_until_quit()?;
    Ok(())
}
