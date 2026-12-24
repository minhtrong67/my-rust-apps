#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod data;
mod extra;
use extra::Prefs;
use gpui_kit::component::{
    ActiveTheme, Selectable,
    button::{Button, ButtonVariants},
    input::{Editor, EditorState, Input, InputEvent, InputState},
    text::markdown,
    theme::{Theme, ThemeMode},
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;
use std::{collections::HashSet, path::PathBuf, rc::Rc, time::Duration};

actions!(fd, [Open, Save, SaveAs, Close, Format]);

#[derive(Clone, Copy, PartialEq)]
enum Mode { View, Source, Split }

struct Doc {
    id: usize,
    path: Option<PathBuf>,
    ext: String,
    editor: Entity<EditorState>,
    mode: Mode,
    dirty: bool,
    stale: bool,
    history: Vec<String>,
    rows: Vec<Vec<String>>,
    json: Result<Value, String>,
    open: HashSet<String>,
    tree: Vec<(usize, String, String)>, // độ sâu, nhãn, JSON pointer
    _sub: Subscription,
    filter: Entity<InputState>,
    _filter: Subscription,
    sort: Option<(usize, bool)>,
    visible: Rc<Vec<usize>>,
}

impl Doc {
    fn text(&self, cx: &App) -> String { self.editor.read(cx).value().to_string() }
    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("Mới.{}", self.ext))
    }
    fn refresh(&mut self, cx: &App) {
        if !std::mem::take(&mut self.stale) { return; }
        let text = self.text(cx);
        match data::kind(&self.ext) {
            "table" => { self.rows = data::rows(&self.ext, &text); self.index(cx); }
            "json" => { self.json = data::json(&self.ext, &text); self.flatten(); }
            _ => {}
        }
    }
    fn index(&mut self, cx: &App) {
        let q = self.filter.read(cx).value().to_lowercase();
        let rows = &self.rows;
        let mut ids: Vec<usize> = (1..rows.len()).filter(|&i| q.is_empty() || rows[i].iter().any(|v| v.to_lowercase().contains(&q))).collect();
        if let Some((c, desc)) = self.sort {
            // Số đứng trước chữ để thứ tự luôn nhất quán
            let key = |i: usize| { let v = rows[i].get(c).map_or("", String::as_str); let n = v.trim().parse::<f64>().ok(); (n.is_none(), n.unwrap_or(0.), v) };
            ids.sort_by(|&a, &b| {
                let (x, y) = (key(a), key(b));
                let o = x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(x.2.cmp(y.2));
                if desc { o.reverse() } else { o }
            });
        }
        if !rows.is_empty() { ids.insert(0, 0); }
        self.visible = Rc::new(ids);
    }
    fn flatten(&mut self) {
        fn walk(v: &Value, key: &str, path: String, depth: usize, open: &HashSet<String>, out: &mut Vec<(usize, String, String)>) {
            let kids: Vec<(String, &Value)> = match v {
                Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), v)).collect(),
                Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
                _ => return out.push((depth, format!("{key}: {v}"), path)),
            };
            let expanded = open.contains(&path);
            out.push((depth, format!("{} {key}  ({})", if expanded { "▾" } else { "▸" }, kids.len()), path.clone()));
            if expanded {
                for (k, v) in kids {
                    let p = format!("{path}/{}", k.replace('~', "~0").replace('/', "~1"));
                    walk(v, &k, p, depth + 1, open, out);
                }
            }
        }
        self.tree.clear();
        if let Ok(v) = &self.json { walk(v, "root", String::new(), 0, &self.open, &mut self.tree); }
    }
}

struct FluentData {
    docs: Vec<Doc>,
    active: usize,
    next: usize,
    cell: Entity<InputState>,
    sel: (usize, usize),
    toast: String,
    focus: FocusHandle,
    _sub: Subscription,
    prefs: Prefs,
    settings: bool,
    node: Option<String>,
    edits: usize,
}

impl FluentData {
    fn persist(&self) {
        let files: Vec<PathBuf> = self.docs.iter().filter_map(|d| d.path.clone()).collect();
        extra::save_prefs(self.prefs, &files);
    }
    // Tự lưu sau 1,5 giây ngừng gõ
    fn bump(&mut self, cx: &mut Context<Self>) {
        if !self.prefs.autosave { return; }
        self.edits += 1;
        let n = self.edits;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| if this.edits == n {
                let due: Vec<_> = this.docs.iter().filter(|d| d.dirty).filter_map(|d| Some((d.id, d.path.clone()?))).collect();
                for (id, p) in due { this.write(id, p, cx); }
            });
        }).detach();
    }
    fn set_node(&mut self, s: String, window: &mut Window, cx: &mut Context<Self>) {
        let d = &self.docs[self.active];
        if d.ext == "jsonc" || d.ext == "json5" { self.toast = "Cây chỉ đọc để giữ chú thích".into(); return cx.notify(); }
        let (Some(p), Ok(mut v)) = (&self.node, d.json.clone()) else { return };
        let Some(slot) = v.pointer_mut(p) else { return };
        *slot = serde_json::from_str(&s).unwrap_or(Value::String(s));
        let text = data::dump(&d.ext, &v);
        self.change(text, window, cx);
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cell = cx.new(|cx| InputState::new(window, cx));
        let _sub = cx.subscribe_in(&cell, window, |this, input, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                let v = input.read(cx).value().to_string();
                if data::kind(&this.docs[this.active].ext) == "json" { return this.set_node(v, window, cx); }
                let (r, c) = this.sel;
                this.edit_table(window, cx, |rows| {
                    if let Some(row) = rows.get_mut(r) {
                        if row.len() <= c { row.resize(c + 1, String::new()); }
                        row[c] = v;
                    }
                });
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self { docs: vec![], active: 0, next: 0, cell, sel: (0, 0), toast: String::new(), focus, _sub, prefs: extra::load_prefs().0, settings: false, node: None, edits: 0 };
        let (prefs, session) = extra::load_prefs();
        if let Some(dark) = prefs.dark { Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx); }
        if prefs.restore { for p in session { if p.is_file() { this.load(p, window, cx); } } }
        for p in std::env::args_os().skip(1) { this.load(p.into(), window, cx); }
        if this.docs.is_empty() {
            this.add(None, "md", "# Fluent Data\n\nKéo thả file vào đây hoặc nhấn **Ctrl+O**.\n".into(), window, cx);
        }
        this
    }

    fn add(&mut self, path: Option<PathBuf>, ext: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.next += 1;
        let id = self.next;
        let lang = match data::kind(ext) { "json" => "json", "md" => "markdown", _ => "text" };
        let editor = cx.new(|cx| EditorState::new(window, cx).language(lang).soft_wrap(true).searchable(true).default_value(text));
        let _sub = cx.subscribe(&editor, move |this: &mut Self, _, e: &InputEvent, cx| {
            if let (InputEvent::Change, Some(d)) = (e, this.docs.iter_mut().find(|d| d.id == id)) {
                d.dirty = true;
                d.stale = true;
                cx.notify();
                this.bump(cx);
            }
        });
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Lọc bảng"));
        let _filter = cx.subscribe(&filter, move |this: &mut Self, _, e: &InputEvent, cx| {
            if let (InputEvent::Change, Some(d)) = (e, this.docs.iter_mut().find(|d| d.id == id)) { d.index(cx); cx.notify(); }
        });
        self.node = None;
        self.docs.push(Doc {
            id, path, ext: ext.into(), editor, mode: Mode::View, dirty: false, stale: true,
            history: vec![], rows: vec![], json: Ok(Value::Null), open: HashSet::from([String::new()]), tree: vec![], _sub, filter, _filter, sort: None, visible: Rc::default(),
        });
        self.active = self.docs.len() - 1;
        self.sel = (0, 0);
        cx.notify();
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.docs.iter().position(|d| d.path.as_ref() == Some(&path)) {
            self.active = i;
            return cx.notify();
        }
        match data::read(&path) {
            Ok(text) => {
                let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                self.add(Some(path), &ext, text, window, cx);
                self.persist();
            }
            Err(e) => { self.toast = e; cx.notify(); }
        }
    }

    fn replace(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.docs[self.active];
        d.editor.update(cx, |e, cx| e.set_value(text, window, cx));
        d.dirty = true;
        d.stale = true;
        cx.notify();
        self.bump(cx);
    }

    fn change(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.docs[self.active].text(cx);
        let h = &mut self.docs[self.active].history;
        h.push(old);
        if h.len() > 10 { h.remove(0); }
        self.replace(text, window, cx);
    }

    fn edit_table(&mut self, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Vec<Vec<String>>)) {
        let d = &self.docs[self.active];
        let delim = data::delimiter(&d.ext, &d.text(cx));
        let mut rows = d.rows.clone();
        f(&mut rows);
        self.change(data::to_csv(&rows, delim), window, cx);
    }

    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        let pick = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = pick.await {
                let _ = this.update_in(cx, |this, window, cx| for p in paths { this.load(p, window, cx) });
            }
        }).detach();
    }

    fn save(&mut self, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.prefs.fmt {
            let d = &self.docs[self.active];
            let old = d.text(cx);
            if let Ok(t) = data::format(&d.ext, &old) && t != old { self.change(t, window, cx); }
        }
        let d = &self.docs[self.active];
        let (id, path) = (d.id, d.path.clone());
        if let (false, Some(p)) = (save_as, &path) { return self.write(id, p.clone(), cx); }
        let dir = path.as_ref().and_then(|p| p.parent()).map(PathBuf::from).unwrap_or_default();
        let pick = cx.prompt_for_new_path(&dir, Some(&d.name()));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(p))) = pick.await { let _ = this.update(cx, |this, cx| this.write(id, p, cx)); }
        }).detach();
    }

    fn write(&mut self, id: usize, path: PathBuf, cx: &mut Context<Self>) {
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return };
        self.toast = match data::write(&path, &d.text(cx)) {
            Ok(()) => { d.path = Some(path); d.dirty = false; "Đã lưu".into() }
            Err(e) => e.to_string(),
        };
        self.persist();
        cx.notify();
    }

    fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.docs.retain(|d| d.id != id);
        if self.docs.is_empty() { self.add(None, "md", String::new(), window, cx); }
        self.active = self.active.min(self.docs.len() - 1);
        self.node = None;
        self.persist();
        cx.notify();
    }

    fn close(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.docs.iter().any(|d| d.id == id && d.dirty) { return self.remove(id, window, cx); }
        let answer = window.prompt(PromptLevel::Warning, "Bỏ các thay đổi chưa lưu?", None, &["Bỏ", "Hủy"], cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) { let _ = this.update_in(cx, |this, window, cx| this.remove(id, window, cx)); }
        }).detach();
    }

    fn format(&mut self, _: &Format, window: &mut Window, cx: &mut Context<Self>) {
        let d = &self.docs[self.active];
        match data::format(&d.ext, &d.text(cx)) {
            Ok(t) => { self.toast = "Đã định dạng".into(); self.change(t, window, cx); }
            Err(e) => { self.toast = e; cx.notify(); }
        }
    }

    fn view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let d = &self.docs[self.active];
        let (hover, border) = (cx.theme().muted, cx.theme().border);
        match data::kind(&d.ext) {
            "table" => {
                let cols = d.rows.iter().map(Vec::len).max().unwrap_or(1);
                let button = |id: &'static str, label: &'static str, f: fn(&mut Vec<Vec<String>>, (usize, usize))| {
                    Button::new(id).ghost().label(label).on_click(cx.listener(move |this, _, window, cx| {
                        let sel = this.sel;
                        this.edit_table(window, cx, |rows| f(rows, sel));
                    }))
                };
                let bar = div().flex().gap_1().p_2()
                    .child(div().flex_1().child(Input::new(&self.cell)))
                    .child(div().w(px(180.)).child(Input::new(&d.filter)))
                    .child(Button::new("sort").ghost().label("Sắp xếp").on_click(cx.listener(|this, _, _, cx| {
                        let c = this.sel.1;
                        let d = &mut this.docs[this.active];
                        d.sort = match d.sort { Some((x, false)) if x == c => Some((c, true)), Some((x, true)) if x == c => None, _ => Some((c, false)) };
                        d.index(cx);
                        cx.notify();
                    })))
                    .child(button("ar", "+ Dòng", |r, _| { let n = r.first().map_or(1, Vec::len); r.push(vec![String::new(); n]); }))
                    .child(button("ac", "+ Cột", |r, _| r.iter_mut().enumerate().for_each(|(i, x)| x.push(if i == 0 { "cột mới".into() } else { String::new() }))))
                    .child(button("dr", "Xóa dòng", |r, s| { if s.0 > 0 && s.0 < r.len() { r.remove(s.0); } }))
                    .child(button("dc", "Xóa cột", |r, s| r.iter_mut().for_each(|x| if x.len() > 1 && s.1 < x.len() { x.remove(s.1); })));
                let ids = d.visible.clone();
                let list = uniform_list("table", ids.len(), cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range.map(|i| ids[i]).map(|r| div().flex().w(px(180. * cols as f32)).children((0..cols).map(|c| {
                        let v = this.docs[this.active].rows[r].get(c).cloned().unwrap_or_default();
                        let primary = cx.theme().primary;
                        div().id(("cell", r * cols + c)).w(px(180.)).h(px(32.)).px_2().py_1().truncate().border_1()
                            .border_color(if this.sel == (r, c) { primary } else { border })
                            .when(r == 0, |e| e.font_weight(FontWeight::BOLD).bg(hover))
                            .child(v.clone())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.sel = (r, c);
                                this.cell.update(cx, |i, cx| i.set_value(v.clone(), window, cx));
                                cx.notify();
                            }))
                    }))).collect::<Vec<_>>()
                })).with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained).flex_1();
                div().size_full().flex().flex_col().child(bar).child(list).into_any_element()
            }
            "json" => match &d.json {
                Err(e) => div().p_4().child(format!("JSON chưa hợp lệ, hãy sửa ở Mã nguồn. {e}")).into_any_element(),
                Ok(_) => div().size_full().flex().flex_col().child(div().p_2().child(Input::new(&self.cell))).child(uniform_list("tree", d.tree.len(), cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range.map(|i| {
                        let (depth, label, path) = this.docs[this.active].tree[i].clone();
                        div().id(("node", i)).h(px(26.)).pl(px(12. + 18. * depth as f32)).truncate().hover(|s| s.bg(hover))
                            .child(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let d = &mut this.docs[this.active];
                                match d.json.as_ref().ok().and_then(|v| v.pointer(&path)) {
                                    Some(Value::Object(_) | Value::Array(_)) => {
                                        if !d.open.remove(&path) { d.open.insert(path.clone()); }
                                        d.flatten();
                                    }
                                    Some(v) => {
                                        let s = v.to_string();
                                        this.node = Some(path.clone());
                                        this.cell.update(cx, |i, cx| i.set_value(s, window, cx));
                                    }
                                    None => {}
                                }
                                cx.notify();
                            }))
                    }).collect::<Vec<_>>()
                })).flex_1()).into_any_element(),
            },
            _ => div().size_full().p_4().child(markdown(d.text(cx)).selectable(true).scrollable(true)).into_any_element(),
        }
    }
}

impl Render for FluentData {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.docs[self.active].refresh(cx);
        let view = self.view(cx);
        let d = &self.docs[self.active];
        let (mode, kind) = (d.mode, data::kind(&d.ext));
        let (bg, fg, border) = (cx.theme().background, cx.theme().foreground, cx.theme().border);
        let button = |id: &'static str, label: &'static str| Button::new(id).ghost().label(label);
        let new = |ext: &'static str, label: &'static str, text: &'static str| {
            button(ext, label).on_click(cx.listener(move |this, _, window, cx| this.add(None, ext, text.into(), window, cx)))
        };
        let tab = |m: Mode, id: &'static str, label: &'static str| {
            button(id, label).selected(mode == m).on_click(cx.listener(move |this, _, _, cx| { this.docs[this.active].mode = m; cx.notify(); }))
        };
        let header = div().flex().flex_wrap().gap_1().p_2()
            .child(new("csv", "+ CSV", "cột 1,cột 2\n,\n")).child(new("json", "+ JSON", "{}")).child(new("md", "+ MD", ""))
            .child(button("open", "Mở").on_click(cx.listener(|this, _, w, cx| this.open(&Open, w, cx))))
            .child(button("save", "Lưu").on_click(cx.listener(|this, _, w, cx| this.save(false, w, cx))))
            .child(button("saveas", "Lưu thành").on_click(cx.listener(|this, _, w, cx| this.save(true, w, cx))))
            .child(button("undo", "Hoàn tác").on_click(cx.listener(|this, _, w, cx| {
                if let Some(t) = this.docs[this.active].history.pop() { this.replace(t, w, cx); }
            })))
            .child(button("format", "Định dạng").on_click(cx.listener(|this, _, w, cx| this.format(&Format, w, cx))))
            .child(div().flex_1())
            .child(tab(Mode::View, "view", match kind { "table" => "Bảng", "json" => "Cây", _ => "Xem" }))
            .child(tab(Mode::Source, "source", "Mã nguồn"))
            .when(kind == "md", |e| e.child(tab(Mode::Split, "split", "Chia đôi")))
            .child(button("settings", "Cài đặt").selected(self.settings).on_click(cx.listener(|this, _, _, cx| { this.settings = !this.settings; cx.notify(); })))
            .child(button("theme", "Sáng/Tối").on_click(cx.listener(|this, _, window, cx| {
                let next = if cx.theme().mode.is_dark() { ThemeMode::Light } else { ThemeMode::Dark };
                Theme::change(next, Some(window), cx);
                this.prefs.dark = Some(next.is_dark());
                this.persist();
            })));
        let toggle = |id: &'static str, label: &'static str, on: bool, f: fn(&mut Prefs)| {
            button(id, label).selected(on).on_click(cx.listener(move |this, _, _, cx| { f(&mut this.prefs); this.persist(); cx.notify(); }))
        };
        let p = self.prefs;
        let settings = div().flex().gap_1().px_2()
            .child(toggle("restore", "Khôi phục phiên", p.restore, |p| p.restore = !p.restore))
            .child(toggle("auto", "Tự lưu", p.autosave, |p| p.autosave = !p.autosave))
            .child(toggle("fmt", "Định dạng khi lưu", p.fmt, |p| p.fmt = !p.fmt));
        let tabs = div().flex().gap_1().px_2().children(self.docs.iter().enumerate().map(|(i, d)| {
            let id = d.id;
            div().flex()
                .child(Button::new(("tab", id)).ghost().selected(i == self.active)
                    .label(format!("{}{}", d.name(), if d.dirty { " •" } else { "" }))
                    .on_click(cx.listener(move |this, _, _, cx| { this.active = i; this.sel = (0, 0); this.node = None; cx.notify(); })))
                .child(Button::new(("close", id)).ghost().label("×").on_click(cx.listener(move |this, _, w, cx| this.close(id, w, cx))))
        }));
        let source = || div().flex_1().min_w_0().h_full().child(Editor::new(&d.editor).h_full());
        let body = div().flex().flex_1().min_h_0().m_2().border_1().border_color(border).rounded_lg().overflow_hidden();
        let body = match mode {
            Mode::View => body.child(div().size_full().child(view)),
            Mode::Source => body.child(source()),
            Mode::Split => body.child(source()).child(div().flex_1().min_w_0().h_full().child(view)),
        };
        let path = d.path.as_ref().map_or("Chưa lưu vào file".into(), |p| p.display().to_string());
        let status = div().flex().gap_3().px_3().py_1().text_xs().border_t_1().border_color(border)
            .child(div().flex_1().truncate().child(path)).child(self.toast.clone()).child(d.ext.to_uppercase());
        div().key_context("FluentData").track_focus(&self.focus).size_full().flex().flex_col().bg(bg).text_color(fg)
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::format))
            .on_action(cx.listener(|this, _: &Save, w, cx| this.save(false, w, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, w, cx| this.save(true, w, cx)))
            .on_action(cx.listener(|this, _: &Close, w, cx| { let id = this.docs[this.active].id; this.close(id, w, cx) }))
            .on_drop(cx.listener(|this, p: &ExternalPaths, w, cx| for p in p.paths() { this.load(p.clone(), w, cx) }))
            .child(header).when(self.settings, |e| e.child(settings)).child(tabs).child(body).child(status)
    }
}

fn main() {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx: &mut App| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-o", Open, None),
            KeyBinding::new("ctrl-s", Save, None),
            KeyBinding::new("ctrl-shift-s", SaveAs, None),
            KeyBinding::new("ctrl-w", Close, None),
            KeyBinding::new("alt-shift-f", Format, None),
        ]);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let view = cx.new(|cx| FluentData::new(window, cx));
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                let dirty = weak.upgrade().is_some_and(|v| v.read(cx).docs.iter().any(|d| d.dirty));
                if !dirty { cx.quit(); return true; }
                let answer = window.prompt(PromptLevel::Warning, "Còn tab chưa lưu. Vẫn thoát?", None, &["Thoát", "Hủy"], cx);
                cx.spawn(async move |cx| if answer.await == Ok(0) { let _ = cx.update(|cx| cx.quit()); }).detach();
                false
            });
            view
        }).detach();
    });
}
