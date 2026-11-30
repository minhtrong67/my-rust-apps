// Fluent File - a native file manager written in Rust + Slint (no WebView, no Electron).
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

slint::include_modules!();

mod app;
mod dialogs;
mod fmt;
mod fsops;
mod i18n;
mod keys;
mod menus;
mod model;
mod settings;
mod thumbs;
mod tools;
mod wire;

use app::*;
use model::*;
use slint::{ComponentHandle, Model as _, ModelNotify};
use std::{cell::RefCell, collections::HashSet, rc::Rc, sync::Arc, time::Duration};

pub fn refresh_language() {
    let u = ui();
    let t = u.global::<Tr>();
    t.set_rev(t.get_rev() + 1);
    sync_all();
}

/* ------------------------------------------------------------ theme */

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, s, l)
}
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f32| {
        if t < 0.0 { t += 1.0 }
        if t > 1.0 { t -= 1.0 }
        if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }
    };
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

/// Accent colour as used by the UI: darker in light mode, lighter in dark mode.
fn accent_for(seed: &str, dark: bool) -> slint::Color {
    let base = parse_color(seed).unwrap_or(slint::Color::from_rgb_u8(0, 0x78, 0xD4));
    let (h, s, l) = rgb_to_hsl(base.red() as f32 / 255.0, base.green() as f32 / 255.0, base.blue() as f32 / 255.0);
    let l2 = if dark { (l + 0.18).clamp(0.62, 0.78) } else { l.clamp(0.28, 0.42) };
    let (r, g, b) = hsl_to_rgb(h, s.max(0.35), l2);
    slint::Color::from_rgb_u8((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

pub fn apply_theme() {
    let c = ctx();
    let (dark, seed, ui_font, list_font, density, font) = {
        let mut st = c.st.borrow_mut();
        let dark = match st.s.theme.as_str() { "dark" => true, "light" => false, _ => fsops::system_dark() };
        st.dark = dark;
        let seed = if st.s.seed == "auto" { fsops::accent_color().unwrap_or_else(|| "#0078D4".into()) } else { st.s.seed.clone() };
        (dark, seed, st.s.ui_font, st.s.list_font, st.s.density.clone(), st.s.font.clone())
    };
    let u = ui();
    let t = u.global::<Theme>();
    t.set_dark(dark);
    t.set_accent(accent_for(&seed, dark));
    t.set_on_accent(if dark { slint::Color::from_rgb_u8(0, 0, 0) } else { slint::Color::from_rgb_u8(255, 255, 255) });
    t.set_scale(ui_font as f32 / 14.0);
    t.set_list_scale(list_font as f32 / 14.0);
    t.set_compact(density == "compact");
    t.set_font(ss(if font == "system" { "" } else { font.as_str() }));
    reset_models(0);
    reset_models(1);
}

pub fn toggle_fullscreen() {
    let u = ui();
    let fs = u.window().is_fullscreen();
    u.window().set_fullscreen(!fs);
}

pub fn open_recycle_bin() -> Result<(), String> {
    #[cfg(windows)]
    {
        fsops::shell_open("explorer.exe", "shell:RecycleBinFolder")
    }
    #[cfg(not(windows))]
    {
        Err("windows-only".into())
    }
}

/* ------------------------------------------------------------ tray & global shortcut (Windows) */

#[cfg(windows)]
mod tray {
    use super::*;
    use global_hotkey::{hotkey::{Code, HotKey, Modifiers}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, TrayIcon, TrayIconBuilder, TrayIconEvent};

    thread_local! {
        static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
        static HOTKEY: RefCell<Option<(GlobalHotKeyManager, HotKey)>> = const { RefCell::new(None) };
    }

    pub fn show_window() {
        let u = ui();
        let _ = u.show();
        u.window().set_minimized(false);
    }

    pub fn update() {
        let (tray_on, hk_on) = {
            let st = ctx().st.borrow();
            (st.s.tray, st.s.global_shortcut)
        };
        TRAY.with(|t| {
            let mut t = t.borrow_mut();
            if tray_on && t.is_none() {
                let menu = Menu::new();
                let open = MenuItem::with_id("open", ctx().st.borrow().tr.t("cmd.open"), true, None);
                let quit = MenuItem::with_id("quit", "Exit", true, None);
                let _ = menu.append(&open);
                let _ = menu.append(&quit);
                let icon = image::load_from_memory(include_bytes!("../assets/tray.png")).ok().and_then(|i| {
                    let rgba = i.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    tray_icon::Icon::from_rgba(rgba.into_raw(), w, h).ok()
                });
                let mut b = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Fluent File");
                if let Some(i) = icon {
                    b = b.with_icon(i);
                }
                if let Ok(ti) = b.build() {
                    *t = Some(ti);
                }
                TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
                    if let TrayIconEvent::DoubleClick { .. } = e {
                        let _ = slint::invoke_from_event_loop(show_window);
                    }
                }));
                MenuEvent::set_event_handler(Some(|e: MenuEvent| {
                    let id = e.id.0.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if id == "open" { show_window() } else { let _ = slint::quit_event_loop(); }
                    });
                }));
            } else if !tray_on {
                *t = None;
            }
        });
        HOTKEY.with(|h| {
            let mut h = h.borrow_mut();
            if hk_on && h.is_none() {
                if let Ok(m) = GlobalHotKeyManager::new() {
                    let hk = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyE);
                    if m.register(hk).is_ok() {
                        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
                            if e.state == HotKeyState::Pressed {
                                let _ = slint::invoke_from_event_loop(show_window);
                            }
                        }));
                        *h = Some((m, hk));
                    } else {
                        toast("error", &tr("err.shortcut"));
                    }
                }
            } else if !hk_on {
                if let Some((m, hk)) = h.take() {
                    let _ = m.unregister(hk);
                }
            }
        });
    }
}
#[cfg(windows)]
pub fn update_tray() {
    tray::update();
}
#[cfg(not(windows))]
pub fn update_tray() {}

/* ------------------------------------------------------------ main */

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Software rendering keeps RAM tiny (no GPU context, no texture atlas). `--gl` switches to OpenGL.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        std::env::set_var("SLINT_BACKEND", if args.iter().any(|a| a == "--gl") { "winit-femtovg" } else { "winit-software" });
    }
    let start_arg = args.iter().find(|a| !a.starts_with("--")).cloned();

    let cfg = settings::Settings::load();
    let ui = AppWindow::new().expect("cannot create window");

    let tr = i18n::I18n::new(&cfg.lang);
    let state: Shared = Rc::new(RefCell::new(AppState {
        tr,
        dark: true,
        panes: [Pane::new(), Pane::new()],
        active: 0,
        places: fsops::places().into_iter().map(|(a, b)| (a.to_string(), b)).collect(),
        drives: fsops::drives(),
        clip: None,
        undo: vec![],
        tree_open: HashSet::new(),
        tree_cache: Default::default(),
        thumbs: thumbs::Lru::new(500),
        pending: RefCell::new(HashSet::new()),
        queue: None,
        next_toast: 0,
        s: cfg,
    }));
    let rows = [0usize, 1].map(|p| Rc::new(LazyRows { st: state.clone(), pane: p, notify: ModelNotify::default() }));
    let grids = [0usize, 1].map(|p| Rc::new(LazyGrid { st: state.clone(), pane: p, notify: ModelNotify::default(), cache: RefCell::new(Default::default()) }));
    let extra = Extra {
        menu_pane: 0,
        menu_paths: vec![],
        menu_kind: String::new(),
        menu_path: String::new(),
        menu_pos: (0.0, 0.0),
        dialog_cb: None,
        toasts: vec![],
        op_start: None,
        lb_items: vec![],
        lb_idx: 0,
        dup_groups: vec![],
        usage_stack: vec![],
        style_path: None,
        style: Default::default(),
        rn_targets: vec![],
        dirty: false,
        details_token: 0,
    };
    set_ctx(Ctx { win: ui.clone_strong(), st: state.clone(), rows, grids, extra: RefCell::new(extra) });

    // thumbnail workers (2 threads, only raw pixel buffers cross threads)
    let q = thumbs::spawn_workers(2, Arc::new(|path, icon, buf| {
        let _ = slint::invoke_from_event_loop(move || thumb_ready(path, icon, buf));
    }));
    state.borrow_mut().queue = Some(q);

    wire::wire(&ui);
    apply_theme();
    dialogs::sync_settings();

    // window size / state
    {
        let st = state.borrow();
        ui.window().set_size(slint::LogicalSize::new(st.s.win_w.max(720.0), st.s.win_h.max(420.0)));
        if st.s.window_mode == "maximized" {
            ui.window().set_maximized(true);
        }
    }

    // first navigation
    {
        let (start, restore, session, dual) = {
            let st = state.borrow();
            let start = match st.s.start_tab.as_str() {
                "thispc" => String::new(),
                "downloads" => st.places.iter().find(|p| p.0 == "downloads").map(|p| p.1.clone()).unwrap_or_else(|| HOME.into()),
                "custom" if !st.s.start_path.is_empty() => st.s.start_path.clone(),
                _ => HOME.to_string(),
            };
            (start, st.s.restore_tabs, st.s.session.clone(), st.s.dual_pane)
        };
        let first = start_arg.clone().unwrap_or(start);
        if restore && start_arg.is_none() && !session.is_empty() {
            {
                let mut st = state.borrow_mut();
                st.panes[0].tabs = session.iter().map(|p| Tab { path: Some(p.clone()), back: vec![], fwd: vec![] }).collect();
                st.panes[0].active = 0;
            }
            load_tab(0, 0);
        } else {
            navigate(0, first, false);
        }
        if dual {
            navigate(1, HOME.into(), false);
        } else {
            sync_pane(1);
        }
    }
    sync_chrome();
    refresh_language();
    update_tray();

    // closing: save, then hide (tray) or quit
    {
        let ui_weak = ui.as_weak();
        ui.window().on_close_requested(move || {
            let c = ctx();
            c.st.borrow().s.save();
            if c.st.borrow().s.tray {
                slint::CloseRequestResponse::HideWindow
            } else {
                let _ = ui_weak.upgrade();
                let _ = slint::quit_event_loop();
                slint::CloseRequestResponse::HideWindow
            }
        });
    }

    // persist settings lazily (only when something changed)
    let save_timer = slint::Timer::default();
    save_timer.start(slint::TimerMode::Repeated, Duration::from_secs(2), || {
        let c = ctx();
        let dirty = std::mem::take(&mut c.extra.borrow_mut().dirty);
        if dirty {
            c.st.borrow().s.save();
        }
    });
    // follow the Windows light/dark setting when the theme is "system"
    let theme_timer = slint::Timer::default();
    theme_timer.start(slint::TimerMode::Repeated, Duration::from_secs(15), || {
        let c = ctx();
        let (is_system, was_dark) = { let st = c.st.borrow(); (st.s.theme == "system", st.dark) };
        if is_system && fsops::system_dark() != was_dark {
            apply_theme();
        }
    });
    // drives change rarely; refresh the list every 20 s while the Home / This PC page is shown
    let drive_timer = slint::Timer::default();
    drive_timer.start(slint::TimerMode::Repeated, Duration::from_secs(20), || {
        let c = ctx();
        let visible = { let st = c.st.borrow(); st.panes.iter().any(|p| matches!(p.path.as_deref(), Some(HOME) | Some(""))) };
        if visible {
            spawn(fsops::drives, |d| {
                ctx().st.borrow_mut().drives = d;
                sync_chrome();
            });
        }
    });

    ui.show().expect("cannot show window");
    ui.invoke_refocus();
    slint::run_event_loop_until_quit().expect("event loop failed");
    state.borrow().s.save();
    let _ = ui.hide();
    let _ = (&save_timer, &theme_timer, &drive_timer);
}

#[allow(dead_code)]
fn _touch(m: &dyn slint::Model<Data = FileRow>) -> usize {
    m.row_count()
}
