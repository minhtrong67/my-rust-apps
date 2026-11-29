//! Context menus and the command dispatcher shared by menus, shortcuts and the command palette.
use crate::{app::*, dialogs, fsops, model::*, settings::{pk, Layout}, MenuEntry, State};
use slint::{ComponentHandle, Color};

/// (menu group, id, label key) - the items the user can switch off in Settings > Context menu.
pub const TOGGLEABLE: &[(&str, &str, &str)] = &[
    ("file", "f-open-tab", "cmd.openNewTab"),
    ("file", "f-open-window", "cmd.openNewWindow"),
    ("file", "f-open-with", "cmd.openWith"),
    ("file", "f-extract", "cmd.extractAll"),
    ("file", "f-compress", "cmd.compress"),
    ("file", "f-tags", "tag.title"),
    ("file", "f-pin", "cmd.pin"),
    ("file", "f-copy-path", "cmd.copyPath"),
    ("file", "f-wallpaper", "cmd.setWallpaper"),
    ("file", "f-random", "cmd.randomRename"),
    ("file", "f-style", "cmd.customizeFolder"),
    ("file", "f-props", "cmd.properties"),
    ("folder", "d-usage", "cmd.usage"),
    ("folder", "d-dupes", "cmd.dupes"),
    ("folder", "d-terminal", "cmd.openTerminal"),
    ("bg", "b-new", "cmd.new"),
    ("bg", "b-sort", "cmd.sortBy"),
    ("bg", "b-view", "cmd.view"),
    ("bg", "b-group", "cmd.groupBy"),
    ("bg", "b-terminal", "cmd.openTerminal"),
    ("bg", "b-tools", "cmd.more"),
];

fn on(id: &str) -> bool {
    ctx().st.borrow().s.menu_on(id, true)
}
fn sep() -> MenuEntry {
    MenuEntry { sep: true, enabled: true, ..Default::default() }
}
fn title(l: impl AsRef<str>) -> MenuEntry {
    MenuEntry { title: true, label: ss(l), enabled: true, ..Default::default() }
}
fn item(id: &str, key: &str, icon: &str) -> MenuEntry {
    menu_entry(id, tr(key), icon)
}
fn kbd(mut m: MenuEntry, k: &str) -> MenuEntry {
    m.kbd = ss(k);
    m
}
fn off(mut m: MenuEntry, enabled: bool) -> MenuEntry {
    m.enabled = enabled;
    m
}
fn danger(mut m: MenuEntry) -> MenuEntry {
    m.danger = true;
    m
}
fn checked(mut m: MenuEntry, c: bool) -> MenuEntry {
    m.check = c;
    m
}
fn sub(mut m: MenuEntry) -> MenuEntry {
    m.submenu = true;
    m
}

pub fn show_menu(entries: Vec<MenuEntry>, x: f32, y: f32) {
    let u = ui();
    let s = u.global::<State>();
    s.set_menu(model(entries));
    s.set_menu_x(x);
    s.set_menu_y(y);
    u.invoke_show_menu();
}

fn remember(p: usize, paths: Vec<String>, kind: &str, path: &str, x: f32, y: f32) {
    let c = ctx();
    let mut ex = c.extra.borrow_mut();
    ex.menu_pane = p;
    ex.menu_paths = paths;
    ex.menu_kind = kind.to_string();
    ex.menu_path = path.to_string();
    ex.menu_pos = (x, y);
}

/* ------------------------------------------------------------ builders */

fn tag_entries(paths: &[String]) -> Vec<MenuEntry> {
    let c = ctx();
    let st = c.st.borrow();
    let mut v = vec![title(st.tr.t("tag.title"))];
    for id in TAG_IDS {
        let bit = tag_bit(id);
        let all = !paths.is_empty() && paths.iter().all(|p| st.s.tags.get(&pk(p)).copied().unwrap_or(0) & bit != 0);
        let mut m = menu_entry(&format!("tag:{id}"), tag_label(&st, id), "");
        m.has_swatch = true;
        m.swatch = tag_color(id);
        m.check = all;
        v.push(m);
    }
    v.push(item("tag-clear", "tag.clear", "x"));
    v
}

fn with_entries() -> Vec<MenuEntry> {
    vec![item("with:terminal", "cmd.openTerminal", "terminal"), item("with:powershell", "cmd.openPowershell", "terminal"), item("with:code", "cmd.openCode", "code"), item("with:notepad", "cmd.openNotepad", "file-text"), item("with:winrar", "cmd.openWinrar", "archive")]
}

fn new_entries() -> Vec<MenuEntry> {
    vec![item("new:folder", "name.newFolder", "folder"), sep(), item("new:text", "name.newText", "file-text"), item("new:markdown", "name.newMarkdown", "file-text"), item("new:json", "name.newJson", "code"), item("new:html", "name.newHtml", "code"), item("new:csv", "name.newCsv", "sheet")]
}

fn sort_entries(p: usize) -> Vec<MenuEntry> {
    let lay = ctx().st.borrow().layout(p);
    let mut v = vec![title(tr("cmd.sortBy"))];
    for k in ["name", "modified", "created", "type", "size"] {
        v.push(checked(item(&format!("sort:{k}"), &format!("sort.{k}"), ""), lay.sort_key == k));
    }
    v.push(sep());
    v.push(checked(item("sortdir:asc", "sort.asc", "chevron-up"), lay.sort_asc));
    v.push(checked(item("sortdir:desc", "sort.desc", "chevron-down"), !lay.sort_asc));
    v
}
fn group_entries(p: usize) -> Vec<MenuEntry> {
    let lay = ctx().st.borrow().layout(p);
    let mut v = vec![title(tr("cmd.groupBy"))];
    for k in ["none", "name", "type", "modified", "size"] {
        v.push(checked(item(&format!("group:{k}"), &format!("group.{k}"), ""), lay.group_by == k));
    }
    v
}
fn view_entries(p: usize) -> Vec<MenuEntry> {
    let c = ctx();
    let lay = c.st.borrow().layout(p);
    let s = c.st.borrow();
    let mut v = vec![title(tr("cmd.view"))];
    for (id, key, icon) in [("details", "view.details", "list"), ("small", "view.small", "grid"), ("grid", "view.medium", "grid"), ("large", "view.large", "grid")] {
        v.push(checked(item(&format!("view:{id}"), key, icon), lay.view == id));
    }
    v.push(sep());
    v.push(checked(item("cmd:hidden", "view.hidden", "eye"), s.s.show_hidden));
    v.push(checked(item("cmd:ext", "view.ext", "file"), s.s.show_ext));
    v.push(checked(item("cmd:checks", "view.checks", "check"), s.s.show_checks));
    v.push(checked(item("cmd:details-pane", "view.detailsPane", "panel-right"), s.s.show_details));
    v.push(checked(item("cmd:nav-pane", "view.nav", "panel-left"), s.s.show_nav));
    v.push(checked(item("cmd:dual", "view.dual", "columns"), s.s.dual_pane));
    v.push(item("cmd:fullscreen", "view.fullscreen", "grid"));
    v
}
fn filter_entries(p: usize) -> Vec<MenuEntry> {
    let k = ctx().st.borrow().panes[p].kind.clone();
    let mut v = vec![title(tr("cmd.filter"))];
    for (id, key) in [("all", "filter.all"), ("folders", "filter.folders"), ("docs", "filter.docs"), ("images", "filter.images"), ("video", "filter.video"), ("audio", "filter.audio"), ("archives", "filter.archives"), ("code", "filter.code"), ("tagged", "filter.tagged")] {
        v.push(checked(item(&format!("kind:{id}"), key, ""), k == id));
    }
    v
}
fn tools_entries() -> Vec<MenuEntry> {
    let mut v = vec![item("cmd:adv-search", "cmd.advSearch", "search"), item("cmd:dupes", "cmd.dupes", "layers"), item("cmd:usage", "cmd.usage", "pie"), sep(), title(tr("sys.title"))];
    for (id, key) in [("taskmgr", "sys.taskmgr"), ("control", "sys.control"), ("settings", "sys.settings"), ("diskmgmt", "sys.diskmgmt"), ("devmgmt", "sys.devmgmt"), ("services", "sys.services"), ("eventvwr", "sys.eventvwr"), ("cleanmgr", "sys.cleanmgr"), ("sysinfo", "sys.sysinfo"), ("envvars", "sys.envvars"), ("network", "sys.network"), ("programs", "sys.programs"), ("regedit", "sys.regedit")] {
        v.push(item(&format!("sys:{id}"), key, "wrench"));
    }
    v.push(sep());
    v.push(item("cmd:clean-temp", "sys.cleanTemp", "trash"));
    v
}

fn custom_entries(scope: &str, v: &mut Vec<MenuEntry>) {
    let list: Vec<_> = ctx().st.borrow().s.custom_menu.iter().filter(|c| c.scope == scope).map(|c| (c.id.clone(), c.label.clone())).collect();
    if !list.is_empty() {
        v.push(sep());
        for (id, l) in list {
            v.push(menu_entry(&format!("custom:{id}"), l, "code"));
        }
    }
}

fn random_entries() -> Vec<MenuEntry> {
    let c = ctx();
    let st = c.st.borrow();
    let mut v = vec![title(st.tr.t("menu.random.builtin"))];
    for (k, pat) in [("rr.alnum", "{a:10}"), ("rr.letters", "{l:8}"), ("rr.digits", "{d:8}"), ("rr.guid", "{guid}"), ("rr.keep", "{name}_{a:5}"), ("rr.datetime", "{date}_{time}_{d:3}"), ("rr.words", "{word}-{word}")] {
        v.push(menu_entry(&format!("random:{pat}"), st.tr.t(k), "refresh"));
    }
    if !st.s.random_styles.is_empty() {
        v.push(sep());
        for r in &st.s.random_styles {
            v.push(menu_entry(&format!("random:{}", r.pattern), r.label.clone(), "refresh"));
        }
    }
    v
}

/// Right click on a file / folder row.
pub fn row_menu(p: usize, row: i32, x: f32, y: f32) {
    set_active(p);
    let Some(oi) = order_of_row(p, row) else { return };
    let (path, selected) = {
        let st = ctx().st.borrow();
        let Some(e) = st.panes[p].entry_at_order(oi) else { return };
        (e.path.clone(), st.panes[p].selected.contains(&e.path))
    };
    if !selected {
        select_order(p, oi, false, false);
    }
    let sel: Vec<(String, String, bool)> = ctx().st.borrow().panes[p].selected_entries().iter().map(|e| (e.path.clone(), e.name.clone(), e.is_dir)).collect();
    let paths: Vec<String> = sel.iter().map(|s| s.0.clone()).collect();
    let single = sel.len() == 1;
    let only_dir = single && sel[0].2;
    let any_file = sel.iter().any(|s| !s.2);
    let kind = if sel.len() > 1 { "multi" } else if only_dir { "folder" } else { "file" };
    remember(p, paths.clone(), kind, &path, x, y);
    let in_trash = false;
    let mut v = vec![kbd(item("open", "cmd.open", "external"), "Enter")];
    if only_dir && on("f-open-tab") { v.push(item("open-tab", "cmd.openNewTab", "plus")); }
    if only_dir && on("f-open-window") { v.push(item("open-window", "cmd.openNewWindow", "external")); }
    if single && !sel[0].2 {
        v.push(kbd(item("preview", "cmd.preview", "eye"), "Space"));
        if on("f-open-with") { v.push(sub(item("sub:with", "cmd.openWith", "app"))); }
    }
    if on("f-extract") && single && is_archive(&sel[0].1) {
        v.push(sep());
        v.push(item("extract-here", "cmd.extractHere", "archive"));
        v.push(menu_entry("extract-to", ctx().st.borrow().tr.tv("cmd.extractTo", &[("name", stem_of(&sel[0].1).to_string())]), "archive"));
    }
    v.push(sep());
    v.push(kbd(item("cut", "cmd.cut", "scissors"), "Ctrl+X"));
    v.push(kbd(item("copy", "cmd.copy", "copy"), "Ctrl+C"));
    if only_dir { v.push(off(kbd(item("paste-into", "cmd.paste", "clipboard"), "Ctrl+V"), ctx().st.borrow().clip.is_some())); }
    if ctx().st.borrow().s.dual_pane {
        v.push(item("copy-other", "cmd.copyOther", "arrow-right"));
        v.push(item("move-other", "cmd.moveOther", "arrow-right"));
    }
    if on("f-copy-path") { v.push(kbd(item("copy-path", "cmd.copyPath", "copy"), "Ctrl+Shift+C")); }
    v.push(sep());
    v.push(kbd(item("rename", "cmd.rename", "pencil"), "F2"));
    if on("f-random") { v.push(sub(item("sub:random", "cmd.randomRename", "refresh"))); }
    if on("f-compress") { v.push(sub(item("sub:compress", "cmd.compress", "archive"))); }
    if on("f-tags") { v.push(sub(item("sub:tags", "tag.title", "tag"))); }
    if only_dir && on("f-pin") { v.push(item("pin-toggle", if is_pinned(&path) { "cmd.unpin" } else { "cmd.pin" }, "pin")); }
    if only_dir && on("f-style") { v.push(item("style", "cmd.customizeFolder", "palette")); }
    if single && !sel[0].2 && cat_of_ext(&ext_of(&sel[0].1)) == Some("image") && on("f-wallpaper") { v.push(item("wallpaper", "cmd.setWallpaper", "wallpaper")); }
    if only_dir && on("d-terminal") { v.push(item("with:terminal", "cmd.openTerminal", "terminal")); }
    if only_dir && on("d-usage") { v.push(item("usage-here", "cmd.usage", "pie")); }
    if only_dir && on("d-dupes") { v.push(item("dupes-here", "cmd.dupes", "layers")); }
    let _ = (any_file, in_trash);
    custom_entries(if only_dir { "folder" } else { "file" }, &mut v);
    v.push(sep());
    v.push(kbd(danger(item("delete", "cmd.delete", "trash")), "Del"));
    v.push(kbd(danger(item("delete-perm", "cmd.deletePerm", "trash")), "Shift+Del"));
    if on("f-props") { v.push(sep()); v.push(kbd(item("props", "cmd.properties", "info"), "Alt+Enter")); }
    show_menu(v, x, y);
}

/// Right click on empty space.
pub fn bg_menu(p: usize, x: f32, y: f32) {
    set_active(p);
    clear_selection(p);
    let dir = current_dir(p);
    remember(p, vec![], "bg", dir.as_deref().unwrap_or(""), x, y);
    if dir.is_none() {
        return;
    }
    let mut v = vec![];
    if on("b-new") { v.push(sub(item("sub:new", "cmd.new", "plus"))); v.push(sep()); }
    if on("b-view") { v.push(sub(item("sub:view", "cmd.view", "list"))); }
    if on("b-sort") { v.push(sub(item("sub:sort", "cmd.sortBy", "sort"))); }
    if on("b-group") { v.push(sub(item("sub:group", "cmd.groupBy", "layers"))); }
    v.push(item("refresh", "common.reset", "refresh"));
    v.push(sep());
    v.push(off(kbd(item("paste", "cmd.paste", "clipboard"), "Ctrl+V"), ctx().st.borrow().clip.is_some()));
    v.push(kbd(item("select-all", "cmd.selectAll", "check"), "Ctrl+A"));
    v.push(kbd(item("undo", "cmd.undo", "undo"), "Ctrl+Z"));
    if on("b-terminal") { v.push(item("with:terminal", "cmd.openTerminal", "terminal")); }
    if on("b-tools") { v.push(sub(item("sub:tools", "cmd.more", "briefcase"))); }
    custom_entries("bg", &mut v);
    v.push(sep());
    v.push(item("props", "cmd.properties", "info"));
    show_menu(v, x, y);
}

pub fn path_menu(p: usize, path: &str, drive: bool, x: f32, y: f32) {
    remember(p, vec![path.to_string()], "other", path, x, y);
    let mut v = vec![item("open-path", "cmd.open", "external"), item("open-tab", "cmd.openNewTab", "plus"), item("open-window", "cmd.openNewWindow", "external")];
    if !drive {
        v.push(item("pin-toggle", if is_pinned(path) { "cmd.unpin" } else { "cmd.pin" }, "pin"));
    }
    v.push(item("copy-path", "cmd.copyPath", "copy"));
    v.push(item("with:terminal", "cmd.openTerminal", "terminal"));
    v.push(sep());
    v.push(item(if drive { "props-drive" } else { "props" }, "cmd.properties", "info"));
    show_menu(v, x, y);
}

pub fn quick_menu(key: &str, path: &str, x: f32, y: f32) {
    let p = ctx().st.borrow().active;
    remember(p, vec![path.to_string()], "quick", path, x, y);
    ctx().extra.borrow_mut().menu_kind = format!("quick:{key}");
    let v = vec![item("open-path", "cmd.open", "external"), item("open-tab", "cmd.openNewTab", "plus"), sep(), item("quick-up", "quick.moveUp", "chevron-up"), item("quick-down", "quick.moveDown", "chevron-down"), item("quick-remove", "common.delete", "x"), sep(), item("props", "cmd.properties", "info")];
    show_menu(v, x, y);
}

pub fn tab_menu(p: usize, i: usize, x: f32, y: f32) {
    remember(p, vec![i.to_string()], "tab", "", x, y);
    let n = ctx().st.borrow().panes[p].tabs.len();
    let v = vec![item("tab-dup", "tab.new", "plus"), item("tab-left", "quick.moveUp", "chevron-left"), item("tab-right", "quick.moveDown", "chevron-right"), sep(), off(item("tab-close", "tab.close", "x"), n > 1)];
    show_menu(v, x, y);
}

pub fn history_menu(p: usize, back: bool, x: f32, y: f32) {
    remember(p, vec![], if back { "hist-back" } else { "hist-fwd" }, "", x, y);
    let st = ctx().st.borrow();
    let tb = &st.panes[p].tabs[st.panes[p].active];
    let list: Vec<(usize, String)> = (if back { &tb.back } else { &tb.fwd }).iter().enumerate().rev().take(12).map(|(i, s)| (i, s.clone())).collect();
    drop(st);
    let v: Vec<MenuEntry> = list.into_iter().map(|(i, s)| menu_entry(&format!("hist:{i}"), if s.is_empty() { tr("place.thispc") } else if s == HOME { tr("place.home") } else { base_name(&s) }, "folder")).collect();
    if !v.is_empty() {
        show_menu(v, x, y);
    }
}

pub fn crumb_menu(p: usize, path: &str, x: f32, y: f32) {
    let dirs: Vec<(String, String)> = fsops::list_dir(path).unwrap_or_default().into_iter().filter(|e| e.is_dir && !e.hidden).map(|e| (e.name, e.path)).collect();
    let mut dirs = dirs;
    dirs.sort_by(|a, b| crate::fmt::natural_cmp(&a.0, &b.0));
    remember(p, vec![], "crumb", path, x, y);
    let v: Vec<MenuEntry> = dirs.into_iter().take(40).map(|(n, pth)| menu_entry(&format!("crumb:{pth}"), n, "folder")).collect();
    if !v.is_empty() {
        show_menu(v, x, y);
    }
}

pub fn simple_menu(kind: &str, p: usize, x: f32, y: f32) {
    remember(p, vec![], "bar", "", x, y);
    let v = match kind {
        "new" => new_entries(),
        "sort" => { let mut v = sort_entries(p); v.push(sep()); v.extend(group_entries(p)); v }
        "view" => view_entries(p),
        "filter" => filter_entries(p),
        "tools" => tools_entries(),
        "columns" => {
            let s = ctx().st.borrow();
            ["modified", "created", "type", "size"].iter().map(|c| checked(menu_entry(&format!("col:{c}"), s.tr.t(&format!("col.{c}")), ""), s.s.col_on(c))).collect()
        }
        _ => return,
    };
    show_menu(v, x, y);
}

/* ------------------------------------------------------------ dispatch */

pub fn menu_action(id: &str) {
    if let Some(s) = id.strip_prefix("sub:") {
        let (p, paths, (x, y)) = {
            let ex = ctx().extra.borrow();
            (ex.menu_pane, ex.menu_paths.clone(), ex.menu_pos)
        };
        let v = match s {
            "with" => with_entries(),
            "new" => new_entries(),
            "view" => view_entries(p),
            "sort" => sort_entries(p),
            "group" => group_entries(p),
            "tools" => tools_entries(),
            "tags" => tag_entries(&paths),
            "random" => random_entries(),
            "compress" => vec![item("zip", "cmd.zip", "archive"), item("rar", "cmd.rar", "archive")],
            _ => return,
        };
        let mut v = v;
        if !v.is_empty() && !v[0].title {
            // keep sub menus recognisable
        }
        v.insert(0, menu_entry("sub:back", format!("<  {}", tr("common.close")), ""));
        show_menu(v, x, y);
        return;
    }
    if id == "sub:back" {
        return;
    }
    let (kind, path, paths, p) = {
        let ex = ctx().extra.borrow();
        (ex.menu_kind.clone(), ex.menu_path.clone(), ex.menu_paths.clone(), ex.menu_pane)
    };
    ctx().extra.borrow_mut().menu_paths.clear();
    ctx().extra.borrow_mut().menu_kind.clear();
    if let Some(rest) = id.strip_prefix("hist:") {
        if let Ok(i) = rest.parse::<usize>() { jump_history(p, kind == "hist-back", i); }
        return;
    }
    if let Some(pth) = id.strip_prefix("crumb:") {
        navigate(p, pth.to_string(), true);
        return;
    }
    match id {
        "open-path" => navigate(p, path.clone(), true),
        "open-tab" => {
            let target = if kind == "folder" || kind == "other" || kind.starts_with("quick") { path.clone() } else { String::new() };
            new_tab(p, Some(target));
        }
        "open-window" => open_window(Some(&path)),
        "props-drive" => dialogs::show_drive_props(&path),
        "tab-dup" => { let i = paths.first().and_then(|s| s.parse().ok()).unwrap_or(0); let tp = ctx().st.borrow().panes[p].tabs.get(i).and_then(|t| t.path.clone()); new_tab(p, tp); }
        "tab-close" => { if let Some(i) = paths.first().and_then(|s| s.parse().ok()) { close_tab(p, i); } }
        "tab-left" => { if let Some(i) = paths.first().and_then(|s| s.parse::<usize>().ok()) { if i > 0 { move_tab(p, i, i - 1); } } }
        "tab-right" => { if let Some(i) = paths.first().and_then(|s| s.parse::<usize>().ok()) { move_tab(p, i, i + 1); } }
        "pin-toggle" => toggle_pin(&path),
        "quick-up" | "quick-down" | "quick-remove" => quick_edit(&kind, id, &path),
        "paste-into" => {
            let clip = ctx().st.borrow().clip.clone();
            if let Some((src, cut)) = clip { run_paste(src, path.clone(), cut); }
        }
        "usage-here" => dialogs::open_usage(Some(path.clone())),
        "dupes-here" => dialogs::open_dupes(),
        "extract-here" => extract(p, path.clone(), false),
        "extract-to" => extract(p, path.clone(), true),
        "zip" => compress(p, "zip"),
        "rar" => compress(p, "rar"),
        "tag-clear" => clear_tags(&paths),
        "wallpaper" => match fsops::set_wallpaper(&path) { Ok(()) => toast("success", &tr("msg.wallpaper")), Err(e) => toast_err(&e) },
        "style" => dialogs::open_style(&path),
        "preview" => dialogs::open_preview(p),
        "copy-other" => copy_to_other(p, false),
        "move-other" => copy_to_other(p, true),
        "props" => {
            let list = if kind == "bg" { vec![] } else if paths.is_empty() { vec![path.clone()] } else { paths.clone() };
            dialogs::show_props(p, list)
        }
        _ => {
            if let Some(t) = id.strip_prefix("tag:") { toggle_tag(&paths, t); }
            else if let Some(t) = id.strip_prefix("with:") {
                let target = if kind == "bg" || paths.is_empty() { current_dir(p).unwrap_or(path.clone()) } else { paths[0].clone() };
                if let Err(e) = fsops::open_with(t, &target) { toast_err(&e); }
            }
            else if let Some(pat) = id.strip_prefix("random:") { dialogs::random_rename(p, pat); }
            else if let Some(cid) = id.strip_prefix("custom:") { run_custom(cid, p, &kind, &paths); }
            else { run_command(id); }
        }
    }
}

fn quick_edit(kind: &str, id: &str, path: &str) {
    let key = kind.strip_prefix("quick:").unwrap_or("").to_string();
    {
        let c = ctx();
        let mut st = c.st.borrow_mut();
        let keys: Vec<String> = quick_items(&st).into_iter().map(|q| q.0).collect();
        match id {
            "quick-remove" => {
                if let Some(pid) = key.strip_prefix("p:") { st.s.unpinned.push(pid.to_string()); }
                else { st.s.pinned.retain(|p| pk(p) != pk(path)); }
            }
            _ => {
                let mut order = keys.clone();
                if let Some(i) = order.iter().position(|k| *k == key) {
                    let j = if id == "quick-up" { i.saturating_sub(1) } else { (i + 1).min(order.len() - 1) };
                    order.swap(i, j);
                }
                st.s.quick_order = order;
            }
        }
    }
    mark_dirty();
    sync_chrome();
}

fn run_custom(id: &str, p: usize, kind: &str, paths: &[String]) {
    let cmd = ctx().st.borrow().s.custom_menu.iter().find(|c| c.id == id).cloned();
    let Some(cmd) = cmd else { return };
    let targets: Vec<String> = if kind == "bg" || paths.is_empty() { current_dir(p).into_iter().collect() } else { paths.to_vec() };
    for t in targets {
        let dir = if std::path::Path::new(&t).is_dir() { t.clone() } else { parent_of(&t).unwrap_or_default() };
        let line = cmd.args.replace("{path}", &t).replace("{dir}", &dir).replace("{name}", &base_name(&t));
        let mut args = Vec::new();
        let (mut cur, mut inq) = (String::new(), false);
        for ch in line.chars() {
            match ch {
                '"' => inq = !inq,
                ' ' if !inq => { if !cur.is_empty() { args.push(std::mem::take(&mut cur)); } }
                _ => cur.push(ch),
            }
        }
        if !cur.is_empty() { args.push(cur); }
        if let Err(e) = fsops::run_custom(&cmd.program, &args) { toast_err(&e); }
    }
}

pub fn open_window(path: Option<&str>) {
    if let Ok(exe) = std::env::current_exe() {
        let mut c = std::process::Command::new(exe);
        if let Some(p) = path { if !p.is_empty() { c.arg(p); } }
        let _ = c.spawn();
    }
}

fn set_layout(p: usize, view: Option<String>, sort: Option<(String, bool)>, group: Option<String>) {
    {
        let c = ctx();
        let mut st = c.st.borrow_mut();
        let path = st.panes[p].path.clone().filter(|x| !is_virtual(x));
        let remember = st.s.remember_layouts;
        match (remember, path) {
            (true, Some(path)) => {
                let l: &mut Layout = st.s.layouts.entry(pk(&path)).or_default();
                if let Some(v) = view { l.view = Some(v); }
                if let Some((k, a)) = sort { l.sort_key = Some(k); l.sort_asc = Some(a); }
                if let Some(g) = group { l.group_by = Some(g); }
            }
            _ => {
                if let Some(v) = view { st.s.view = v; }
                if let Some((k, a)) = sort { st.s.sort_key = k; st.s.sort_asc = a; }
                if let Some(g) = group { st.s.group_by = g; }
            }
        }
    }
    mark_dirty();
    rebuild(p);
}
pub fn set_view(p: usize, v: &str) { set_layout(p, Some(v.to_string()), None, None); }
pub fn set_group(p: usize, g: &str) { set_layout(p, None, None, Some(g.to_string())); }
pub fn sort_click(p: usize, key: &str) {
    let lay = ctx().st.borrow().layout(p);
    let asc = if lay.sort_key == key { !lay.sort_asc } else { true };
    set_layout(p, None, Some((key.to_string(), asc)), None);
}
pub fn set_sort(p: usize, key: &str, asc: bool) { set_layout(p, None, Some((key.to_string(), asc)), None); }

/// Every named action in the app. Works on the active pane.
pub fn run_command(id: &str) {
    let p = ctx().st.borrow().active;
    if let Some(v) = id.strip_prefix("view:") { return set_view(p, v); }
    if let Some(v) = id.strip_prefix("group:") { return set_group(p, v); }
    if let Some(k) = id.strip_prefix("sort:") {
        let asc = ctx().st.borrow().layout(p).sort_asc;
        return set_sort(p, k, asc);
    }
    if let Some(d) = id.strip_prefix("sortdir:") {
        let k = ctx().st.borrow().layout(p).sort_key;
        return set_sort(p, &k, d == "asc");
    }
    if let Some(k) = id.strip_prefix("kind:") { return set_kind(p, k.to_string()); }
    if let Some(c) = id.strip_prefix("col:") {
        let cur = ctx().st.borrow().s.col_on(c);
        return dialogs::apply_setting(&format!("col:{c}"), if cur { "0" } else { "1" });
    }
    if let Some(n) = id.strip_prefix("new:") { return new_item(p, n); }
    if let Some(k) = id.strip_prefix("sys:") {
        if let Err(e) = fsops::run_system(k) { toast_err(&e); }
        return;
    }
    if let Some(t) = id.strip_prefix("with:") {
        let target = current_dir(p).unwrap_or_default();
        if let Err(e) = fsops::open_with(t, &target) { toast_err(&e); }
        return;
    }
    if let Some(c) = id.strip_prefix("cmd:") { return run_command(c); }
    let toggle = |key: &str, cur: bool| dialogs::apply_setting(key, if cur { "0" } else { "1" });
    match id {
        "open" => open_selection(p),
        "cut" => copy_to_clip(p, true),
        "copy" => copy_to_clip(p, false),
        "paste" => paste_clip(p),
        "rename" => rename_selection(p),
        "delete" => delete_selection(p, false),
        "delete-perm" => delete_selection(p, true),
        "undo" => undo_last(),
        "props" => dialogs::show_props(p, selected_paths(p)),
        "copy-path" => copy_paths(p),
        "refresh" => refresh(p, vec![]),
        "select-all" => select_all(p),
        "select-none" => clear_selection(p),
        "invert" => invert_selection(p),
        "up" => go_up(p),
        "back" => go_back(p),
        "forward" => go_forward(p),
        "new-tab" => new_tab(p, None),
        "close-tab" => { let a = ctx().st.borrow().panes[p].active; close_tab(p, a) }
        "new-window" => open_window(current_dir(p).as_deref()),
        "new-folder" => new_item(p, "folder"),
        "new-text" => new_item(p, "text"),
        "palette" => { ui().global::<State>().set_modal("palette".into()); }
        "settings" => dialogs::open_settings(),
        "dual" => { let cur = ctx().st.borrow().s.dual_pane; toggle("dualPane", cur) }
        "details-pane" => { let cur = ctx().st.borrow().s.show_details; toggle("showDetails", cur) }
        "nav-pane" => { let cur = ctx().st.borrow().s.show_nav; toggle("showNav", cur) }
        "hidden" => { let cur = ctx().st.borrow().s.show_hidden; toggle("showHidden", cur) }
        "ext" => { let cur = ctx().st.borrow().s.show_ext; toggle("showExt", cur) }
        "checks" => { let cur = ctx().st.borrow().s.show_checks; toggle("showChecks", cur) }
        "fullscreen" => crate::toggle_fullscreen(),
        "adv-search" => dialogs::open_search_dialog(),
        "dupes" => dialogs::open_dupes(),
        "usage" => dialogs::open_usage(None),
        "terminal" => { if let Err(e) = fsops::open_with("terminal", &current_dir(p).unwrap_or_default()) { toast_err(&e); } }
        "reveal" => { if let Some(f) = selected_paths(p).first() { let _ = fsops::reveal_item(f); } }
        "preview" => dialogs::open_preview(p),
        "clean-temp" => clean_temp(),
        "tag-filter" => {}
        _ => {}
    }
}

pub fn run_cmd_with_arg(cmd: &str) {
    // commands of the form "name|arg" coming from pages (recent files, tag chips)
    let p = ctx().st.borrow().active;
    let (name, arg) = cmd.split_once('|').unwrap_or((cmd, ""));
    match name {
        "recent-open" => open_path(p, arg, false),
        "recent-folder" => navigate(p, parent_of(arg).unwrap_or_default(), true),
        "recent-remove" => { ctx().st.borrow_mut().s.recent.retain(|(x, _)| pk(x) != pk(arg)); mark_dirty(); sync_chrome(); }
        "recent-clear" => { ctx().st.borrow_mut().s.recent.clear(); mark_dirty(); sync_chrome(); }
        "tag-filter" => {
            // jump to the first folder in view and filter by the tag
            let cur = ctx().st.borrow().panes[p].path.clone();
            if cur.as_deref().map(is_virtual).unwrap_or(true) {
                if let Some(h) = ctx().st.borrow().places.iter().find(|x| x.0 == "home").map(|x| x.1.clone()) {
                    navigate_opts(p, h, NavOpts::default());
                    let arg2 = arg.to_string();
                    slint::Timer::single_shot(std::time::Duration::from_millis(300), move || set_kind(p, format!("tag-{arg2}")));
                    return;
                }
            }
            set_kind(p, format!("tag-{arg}"));
        }
        _ => run_command(cmd),
    }
}

fn clean_temp() {
    ask_clean();
}
fn ask_clean() {
    dialogs::ask(&tr("sys.cleanTemp"), &tr("sys.cleanAsk"), "trash", "warning", vec![("cancel", tr("common.cancel"), "x", "text"), ("ok", tr("sys.cleanGo"), "trash", "danger")], None, Box::new(|id, _| {
        if id == "ok" {
            spawn(fsops::clean_temp, |(bytes, n, _failed)| toast("success", &trv("sys.cleanDone", &[("size", crate::fmt::fmt_size(bytes, true)), ("n", n.to_string())])));
        }
    }));
}

#[allow(dead_code)]
fn _c(_: Color) {}
