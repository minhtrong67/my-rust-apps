#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod file_io;
mod ui;
use ui::tr;

use file_io::Encoding;
use gpui::{prelude::*, *};
use gpui_component::{button::*, input::{Input, InputEvent, InputState}, *};
use std::path::PathBuf;

actions!(notepad, [NewTab, Open, Save, SaveAs, CloseTab, NextTab, PrevTab, ZoomIn, ZoomOut,
    ZoomReset, ToggleWrap, ToggleSidebar, ToggleTheme, InsertTime,
    Replace, GoTo, ToggleStatus, OpenSettings, Dismiss, Palette]);

struct Tab {
    id: u64,
    path: Option<PathBuf>,
    input: Entity<InputState>,
    dirty: bool,
    chars: usize,
    encoding: Encoding,
    crlf: bool,
    _sub: Subscription,
}

impl Tab {
    fn title(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name())
            .map_or(tr("Không có tiêu đề").into(), |n| n.to_string_lossy().into_owned())
    }
}

struct Notepad { tabs: Vec<Tab>, active: usize, next_id: u64, wrap: bool, sidebar: bool, font: f32,
    status: bool, family: SharedString, menu: Option<usize>, panel: u8,
    lines: bool, horizontal: bool, remember: bool, maximized: bool,
    mica: bool, drop: u8, theme: u8, lang: u8, palette: bool, pick: usize, pal: Entity<InputState>, case: bool, hit: bool, replace_open: bool,
    scroll: ScrollHandle, fbox: Entity<InputState>, in_settings: bool, fonts: Vec<SharedString>, focus: FocusHandle,
    find: Entity<InputState>, repl: Entity<InputState> }

impl Notepad {
    fn add_tab(&mut self, path: Option<PathBuf>, text: String, encoding: Encoding, crlf: bool,
        window: &mut Window, cx: &mut Context<Self>) {
        let wrap = self.wrap;
        let chars = text.chars().count();
        if let Some(p) = &path { ui::add_recent(p); }
        let input = cx.new(|cx| InputState::new(window, cx)
            .code_editor("text").line_number(self.lines).searchable(true)
            .soft_wrap(wrap).default_value(text));
        let id = self.next_id;
        self.next_id += 1;
        let _sub = cx.subscribe_in(&input, window, move |this, state, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                if let Some(t) = this.tabs.iter_mut().find(|t| t.id == id) { t.dirty = true; t.chars = state.read(cx).value().chars().count(); }
            }
            cx.notify();
        });
        cx.observe(&input, |_, _, cx| cx.notify()).detach(); // cập nhật Ln/Col
        self.tabs.push(Tab { id, path, input, dirty: false, chars, encoding, crlf, _sub });
        self.select(self.tabs.len() - 1, window, cx);
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_tab(None, String::new(), Encoding::Utf8, cfg!(windows), window, cx);
    }

    fn select(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = ix;
        self.in_settings = false;
        (self.fonts, self.drop) = (Vec::new(), 0); // chỉ giữ danh sách phông khi ở Cài đặt
        self.tabs[ix].input.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn open_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        for p in paths {
            if let Some(ix) = self.tabs.iter().position(|t| t.path.as_ref() == Some(p)) {
                self.select(ix, window, cx);
                continue;
            }
            match file_io::read(p) {
                Ok((text, enc, crlf)) => self.add_tab(Some(p.clone()), text, enc, crlf, window, cx),
                Err(e) => { let _ = window.prompt(PromptLevel::Critical, tr("Không mở được file"),
                    Some(&e.to_string()), &["OK"], cx); }
            }
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true, directories: false, multiple: true, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update_in(cx, |this, w, cx| this.open_paths(&paths, w, cx)).ok();
            }
        }).detach();
    }

    fn save(&mut self, id: u64, save_as: bool, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else { return };
        if let (Some(path), false) = (tab.path.clone(), save_as) {
            self.write(id, path, close, window, cx);
            return;
        }
        let dir = tab.path.as_ref().and_then(|p| p.parent()).map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok()).unwrap_or_default();
        let name = if tab.path.is_some() { tab.title() } else { "Untitled.txt".into() };
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                this.update_in(cx, |this, w, cx| this.write(id, path, close, w, cx)).ok();
            }
        }).detach();
    }

    fn write(&mut self, id: u64, path: PathBuf, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.id == id) else { return };
        let tab = &mut self.tabs[ix];
        let text = tab.input.read(cx).value();
        match file_io::write(&path, &text, tab.encoding, tab.crlf) {
            Ok(()) => {
                ui::add_recent(&path);
                tab.path = Some(path);
                tab.dirty = false;
                if close { self.remove(id, window, cx); }
            }
            Err(e) => { let _ = window.prompt(PromptLevel::Critical, tr("Không lưu được"),
                Some(&e.to_string()), &["OK"], cx); }
        }
        cx.notify();
    }

    fn close(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else { return };
        if !tab.dirty { return self.remove(id, window, cx); }
        let msg = format!("{} {}?", tr("Lưu thay đổi cho"), tab.title());
        let rx = window.prompt(PromptLevel::Warning, &msg, None, &[tr("Lưu"), tr("Không lưu"), tr("Hủy")], cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(choice) = rx.await else { return };
            this.update_in(cx, |this, w, cx| match choice {
                0 => this.save(id, false, true, w, cx),
                1 => this.remove(id, w, cx),
                _ => {}
            }).ok();
        }).detach();
    }

    fn remove(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.id == id) else { return };
        self.tabs.remove(ix);
        if self.tabs.is_empty() { return self.new_tab(window, cx); }
        let next = if ix < self.active { self.active - 1 } else { self.active.min(self.tabs.len() - 1) };
        self.select(next, window, cx);
    }

    fn step(&mut self, d: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select((self.active + d) % self.tabs.len(), window, cx);
    }

    fn toggle_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        for t in &self.tabs {
            t.input.update(cx, |s, cx| s.set_soft_wrap(self.wrap, window, cx));
        }
        cx.notify();
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = if cx.theme().mode.is_dark() { 0 } else { 1 };
        self.apply(window, cx);
    }

    fn insert_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // std không có múi giờ địa phương nên ghi theo UTC
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let text = format!("{:02}:{:02} UTC", s / 3600 % 24, s / 60 % 60);
        self.tabs[self.active].input.update(cx, |st, cx| st.insert(text, window, cx));
    }

    fn zoom(&mut self, size: f32, cx: &mut Context<Self>) {
        self.font = size.clamp(8., 48.);
        cx.notify();
    }
}

fn main() {
    Application::new().with_assets(gpui_component_assets::Assets).run(|cx: &mut App| {
        gpui_component::init(cx);
        macro_rules! keys {
            ($($k:literal => $a:ident),*) => {
                cx.bind_keys([$(KeyBinding::new($k, $a, Some("Notepad"))),*])
            };
        }
        keys!("secondary-n" => NewTab, "secondary-t" => NewTab, "secondary-o" => Open,
            "secondary-s" => Save, "secondary-shift-s" => SaveAs, "secondary-w" => CloseTab,
            "ctrl-tab" => NextTab, "ctrl-shift-tab" => PrevTab, "secondary-=" => ZoomIn,
            "secondary--" => ZoomOut, "secondary-0" => ZoomReset, "alt-z" => ToggleWrap,
            "secondary-b" => ToggleSidebar, "secondary-shift-l" => ToggleTheme, "f5" => InsertTime, "secondary-h" => Replace,
            "secondary-g" => GoTo, "secondary-," => OpenSettings, "secondary-shift-p" => Palette, "secondary-k" => Palette, "escape" => Dismiss);
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit() }).detach();

        cx.open_window(WindowOptions {
            titlebar: Some(TitlebarOptions { appears_transparent: true, ..Default::default() }),
            window_bounds: ui::window_bounds(cx),
            ..Default::default() }, |window, cx| {
            let view = cx.new(|cx| {
                Notepad::create(window, cx)
            });
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                if let Some(v) = weak.upgrade() { v.read(cx).save_session(window, cx); }
                let dirty = weak.upgrade().is_some_and(|v| v.read(cx).tabs.iter().any(|t| t.dirty));
                if dirty {
                    let rx = window.prompt(PromptLevel::Warning, tr("Còn thay đổi chưa lưu"),
                        Some(tr("Thoát và bỏ các thay đổi?")), &[tr("Hủy"), tr("Thoát")], cx);
                    window.spawn(cx, async move |cx| {
                        if rx.await == Ok(1) { cx.update(|w, _| w.remove_window()).ok(); }
                    }).detach();
                }
                !dirty
            });
            cx.new(|cx| Root::new(view, window, cx))
        }).expect("không mở được cửa sổ");
        cx.activate(true);
    });
}
