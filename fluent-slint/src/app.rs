//! Application logic: panes, navigation, selection, file operations, sidebar and home data.
use crate::{
    fmt, fsops,
    model::*,
    settings::{pk, Settings},
    thumbs, tools, AppWindow, Backend, Crumb, DlgButton, DriveCard, MenuEntry, PaneData, Place, PropRow, RecentRow, State, TabInfo, ToastItem, TreeRow,
};
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel, Weak};
use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

pub struct Extra {
    pub menu_pane: usize,
    pub menu_paths: Vec<String>,
    pub menu_kind: String, // file | folder | bg | multi | other
    pub menu_path: String,
    pub menu_pos: (f32, f32),
    pub dialog_cb: Option<Box<dyn FnOnce(String, String)>>,
    pub toasts: Vec<(i32, String, String)>,
    pub op_start: Option<std::time::Instant>,
    pub lb_items: Vec<String>,
    pub lb_idx: usize,
    pub dup_groups: Vec<(u64, Vec<(String, bool)>)>,
    pub usage_stack: Vec<String>,
    pub style_path: Option<String>,
    pub style: crate::settings::FolderStyle,
    pub rn_targets: Vec<String>,
    pub dirty: bool,
    pub details_token: u64,
}

pub struct Ctx {
    pub win: AppWindow,
    pub st: Shared,
    pub rows: [Rc<LazyRows>; 2],
    pub grids: [Rc<LazyGrid>; 2],
    pub extra: RefCell<Extra>,
}

thread_local! {
    static CTX: std::cell::Cell<Option<&'static Ctx>> = const { std::cell::Cell::new(None) };
}
/// The context lives as long as the process; leaking it gives every helper a `&'static` reference,
/// so `ctx().st.borrow()` and `ui().global::<State>()` never hold a dropped temporary.
pub fn set_ctx(c: Ctx) {
    let leaked: &'static Ctx = Box::leak(Box::new(c));
    CTX.with(|x| x.set(Some(leaked)));
}
pub fn ctx() -> &'static Ctx {
    CTX.with(|c| c.get().expect("context not initialised"))
}
pub fn ui() -> &'static AppWindow {
    &ctx().win
}
pub fn tr(k: &str) -> String {
    ctx().st.borrow().tr.t(k)
}
pub fn trv(k: &str, v: &[(&str, String)]) -> String {
    ctx().st.borrow().tr.tv(k, v)
}
pub fn mark_dirty() {
    ctx().extra.borrow_mut().dirty = true;
}
pub fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + Send + 'static) {
    std::thread::spawn(move || {
        let r = work();
        let _ = slint::invoke_from_event_loop(move || done(r));
    });
}
pub fn ss(s: impl AsRef<str>) -> SharedString {
    SharedString::from(s.as_ref())
}
pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

/* ------------------------------------------------------------ paths */

pub fn sep_of(p: &str) -> char {
    if p.contains('\\') || p.chars().nth(1) == Some(':') { '\\' } else { '/' }
}
pub fn join_path(dir: &str, name: &str) -> String {
    let s = sep_of(dir);
    if dir.ends_with(s) { format!("{dir}{name}") } else { format!("{dir}{s}{name}") }
}
pub fn base_name(p: &str) -> String {
    p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(p).to_string()
}
/// Parent folder; Some("") means This PC, None = no parent.
pub fn parent_of(p: &str) -> Option<String> {
    if p.is_empty() || p == HOME {
        return None;
    }
    let t = if p.len() > 3 { p.trim_end_matches(['\\', '/']) } else { p };
    let b = t.as_bytes();
    if (t.len() <= 3 && b.len() >= 2 && b[1] == b':') || t == "/" {
        return Some(String::new());
    }
    let i = t.rfind(['\\', '/'])?;
    if i == 0 {
        return Some("/".into());
    }
    let parent = &t[..i];
    Some(if parent.len() == 2 && parent.ends_with(':') { format!("{parent}\\") } else { parent.to_string() })
}
pub fn crumbs_of(p: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if p.is_empty() || p == HOME {
        return out;
    }
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' {
        let mut acc = format!("{}\\", &p[..2]);
        out.push((p[..2].to_string(), acc.clone()));
        for part in p[2..].split(['\\', '/']).filter(|s| !s.is_empty()) {
            acc = join_path(&acc, part);
            out.push((part.to_string(), acc.clone()));
        }
    } else {
        out.push(("/".into(), "/".into()));
        let mut acc = String::new();
        for part in p.split('/').filter(|s| !s.is_empty()) {
            acc = format!("{acc}/{part}");
            out.push((part.to_string(), acc.clone()));
        }
    }
    out
}

pub fn err_text(e: &str) -> String {
    let l = e.to_lowercase();
    let k = if l.contains("os error 5") || l.contains("access is denied") || l.contains("permission denied") { "err.denied" }
        else if l.contains("os error 32") || l.contains("being used by another process") { "err.inUse" }
        else if l.contains("os error 112") || l.contains("not enough space") || l.contains("no space left") { "err.diskFull" }
        else if l.contains("os error 2") || l.contains("os error 3") || l.contains("cannot find the") || l.contains("no such file") { "err.notFound" }
        else if l.contains("invalid-name") || l.contains("os error 123") || l.contains("os error 206") { "err.invalidName" }
        else if l.contains("exists") { "err.exists" }
        else if l.contains("into-itself") { "err.intoItself" }
        else if l.contains("cancelled") { "op.cancelled" }
        else if l.contains("wallpaper-failed") { "err.wallpaper" }
        else if l.contains("no-extractor") { "err.noExtractor" }
        else if l.contains("no-winrar") { "err.noWinrar" }
        else if l.contains("not-found") { "err.notFound" }
        else if l.contains("compress-failed") { "err.compress" }
        else if l.contains("bad-regex") { "err.regex" }
        else { return if e.is_empty() { tr("err.generic") } else { e.to_string() } };
    tr(k)
}

/* ------------------------------------------------------------ toasts */

pub fn toast(kind: &str, msg: &str) {
    let c = ctx();
    let id = {
        let mut st = c.st.borrow_mut();
        st.next_toast += 1;
        st.next_toast
    };
    {
        let mut ex = c.extra.borrow_mut();
        ex.toasts.push((id, kind.to_string(), msg.to_string()));
        if ex.toasts.len() > 4 {
            ex.toasts.remove(0);
        }
    }
    sync_toasts();
    slint::Timer::single_shot(Duration::from_millis(3600), move || {
        ctx().extra.borrow_mut().toasts.retain(|t| t.0 != id);
        sync_toasts();
    });
}
pub fn toast_err(e: &str) {
    toast("error", &err_text(e));
}
pub fn sync_toasts() {
    let c = ctx();
    let items: Vec<ToastItem> = c.extra.borrow().toasts.iter().map(|t| ToastItem { kind: ss(&t.1), msg: ss(&t.2) }).collect();
    ui().global::<State>().set_toasts(model(items));
}
pub fn dismiss_toast(i: usize) {
    {
        let c = ctx();
        let mut ex = c.extra.borrow_mut();
        if i < ex.toasts.len() {
            ex.toasts.remove(i);
        }
    }
    sync_toasts();
}

/* ------------------------------------------------------------ UI sync */

pub fn view_mode(lay: &EffLayout) -> String {
    lay.view.clone()
}

pub fn pane_data(p: usize) -> PaneData {
    let c = ctx();
    let st = c.st.borrow();
    let pane = &st.panes[p];
    let lay = st.layout(p);
    let t = &st.tr;
    let path = pane.path.clone();
    let mode = match path.as_deref() {
        None => "blank",
        Some(HOME) => "home",
        Some("") => "pc",
        _ => "dir",
    };
    let crumbs: Vec<Crumb> = path
        .as_deref()
        .map(|pp| crumbs_of(pp).into_iter().map(|(l, pth)| {
            let label = if pth.len() == 3 && pth.ends_with(":\\") {
                let name = st.drives.iter().find(|d| d.path.eq_ignore_ascii_case(&pth)).map(|d| d.name.clone()).filter(|n| !n.is_empty());
                match name { Some(n) => format!("{n} ({l})"), None => l }
            } else { l };
            Crumb { label: ss(label), path: ss(pth) }
        }).collect())
        .unwrap_or_default();
    let tabs: Vec<TabInfo> = pane.tabs.iter().enumerate().map(|(i, tb)| {
        let (title, icon) = match tb.path.as_deref() {
            None | Some(HOME) => (t.t("place.home"), "home"),
            Some("") => (t.t("place.thispc"), "monitor"),
            Some(pp) => (base_name(pp), "folder"),
        };
        let title = if i == pane.active {
            match path.as_deref() { Some(HOME) | None => t.t("place.home"), Some("") => t.t("place.thispc"), Some(pp) => base_name(pp) }
        } else { title };
        TabInfo { title: ss(title), icon: ss(icon), active: i == pane.active }
    }).collect();
    let tb = &pane.tabs[pane.active.min(pane.tabs.len() - 1)];
    let n_items = pane.order.len();
    let n_sel = pane.selected.len();
    let mut status = if pane.search.is_some() { t.tv("status.results", &[("n", n_items.to_string())]) } else if n_items == 1 { t.t("status.item") } else { t.tv("status.items", &[("n", n_items.to_string())]) };
    if n_sel > 0 {
        status.push_str("   |   ");
        status.push_str(&t.tv("status.selected", &[("n", n_sel.to_string())]));
        let total: u64 = pane.selected_entries().iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        if total > 0 {
            status.push_str(&format!("  ({})", fmt::fmt_size(total, true)));
        }
    }
    let free = match path.as_deref() {
        Some(pp) if !is_virtual(pp) => fsops::free_space_of(pp).map(|f| t.tv("status.free", &[("free", fmt::fmt_size(f, true))])).unwrap_or_default(),
        _ => String::new(),
    };
    let search_label = pane.search.as_ref().map(|q| format!("{}: {}", t.t("cmd.advSearch").split(' ').next().map(|_| t.t("search.placeholder")).unwrap_or_default(), q)).unwrap_or_default();
    let empty = if pane.search.is_some() { t.t("empty.search") } else if pane.loading { t.t("empty.loading") } else if !pane.filter.is_empty() { t.t("empty.search") } else { t.t("empty.folder") };
    let search_ph = match path.as_deref() {
        Some(pp) if !is_virtual(pp) => t.tv("search.in", &[("folder", base_name(pp))]),
        _ => t.t("search.placeholder"),
    };
    PaneData {
        mode: ss(mode),
        path: ss(path.clone().filter(|p| p != HOME).unwrap_or_default()),
        loading: pane.loading,
        can_back: !tb.back.is_empty(),
        can_fwd: !tb.fwd.is_empty(),
        can_up: path.as_deref().map(|pp| parent_of(pp).is_some() && !pp.is_empty()).unwrap_or(false),
        crumbs: model(crumbs),
        tabs: model(tabs),
        rows: ModelRc::from(c.rows[p].clone()),
        grid_rows: ModelRc::from(c.grids[p].clone()),
        view: ss(&lay.view),
        sort_key: ss(&lay.sort_key),
        sort_asc: lay.sort_asc,
        group_by: ss(&lay.group_by),
        kind_filter: ss(&pane.kind),
        filter: ss(&pane.filter),
        search_label: ss(search_label),
        status_left: ss(status),
        status_right: ss(""),
        empty_text: ss(empty),
        selected_count: n_sel as i32,
        drive_free: ss(free),
        search_placeholder: ss(search_ph),
    }
}

pub fn sync_pane(p: usize) {
    let u = ui();
    let d = pane_data(p);
    let s = u.global::<State>();
    if p == 0 { s.set_pane_a(d) } else { s.set_pane_b(d) }
}

pub fn reset_models(p: usize) {
    let c = ctx();
    c.rows[p].notify.reset();
    c.grids[p].reset();
}

/// Re-filters / re-sorts the pane and refreshes the lazy models.
pub fn rebuild(p: usize) {
    let c = ctx();
    {
        let mut guard = c.st.borrow_mut();
        let st = &mut *guard;
        rebuild_view(&mut st.panes[p], &st.s, &st.tr);
    }
    reset_models(p);
    sync_pane(p);
}

pub fn place_icon(id: &str) -> &'static str {
    match id {
        "home" => "home",
        "desktop" => "monitor",
        "documents" => "file-text",
        "downloads" => "download",
        "pictures" => "image",
        "music" => "music",
        "videos" => "video",
        _ => "folder",
    }
}
pub fn place_color(id: &str, dark: bool) -> Color {
    let (l, d) = match id {
        "home" => ((0x2F, 0x7D, 0xE1), (0x5A, 0xA6, 0xFF)),
        "desktop" => ((0x2D, 0x8C, 0xEB), (0x54, 0xB0, 0xFF)),
        "documents" => ((0x5E, 0x7C, 0xE2), (0x8F, 0xA6, 0xFF)),
        "downloads" => ((0x2E, 0xA2, 0x6A), (0x4F, 0xD0, 0x8B)),
        "pictures" => ((0xB0, 0x4F, 0xD0), (0xD5, 0x8A, 0xF0)),
        "music" => ((0xF0, 0x60, 0x4B), (0xFF, 0x8A, 0x78)),
        "videos" => ((0xD6, 0x40, 0x9F), (0xFF, 0x74, 0xC0)),
        _ => ((0x6B, 0x7A, 0x90), (0x9F, 0xB0, 0xC8)),
    };
    let (r, g, b) = if dark { d } else { l };
    Color::from_rgb_u8(r, g, b)
}

pub fn quick_items(st: &AppState) -> Vec<(String, String, Option<String>)> {
    // (key, path, place id)
    let mut base: Vec<(String, String, Option<String>)> = st.places.iter().filter(|(id, _)| id != "home" && !st.s.unpinned.contains(id)).map(|(id, p)| (format!("p:{id}"), p.clone(), Some(id.clone()))).collect();
    base.extend(st.s.pinned.iter().map(|p| (format!("d:{}", pk(p)), p.clone(), None)));
    let rank = |k: &str| st.s.quick_order.iter().position(|x| x == k).unwrap_or(1_000_000);
    let mut idx: Vec<(usize, usize)> = base.iter().enumerate().map(|(i, b)| (rank(&b.0).saturating_add(if rank(&b.0) == 1_000_000 { i } else { 0 }), i)).collect();
    idx.sort();
    idx.into_iter().map(|(_, i)| base[i].clone()).collect()
}

fn tree_rows(st: &AppState, cur: &str) -> Vec<TreeRow> {
    fn walk(st: &AppState, path: &str, depth: i32, cur: &str, out: &mut Vec<TreeRow>) {
        if !st.tree_open.contains(&pk(path)) {
            return;
        }
        if let Some(ch) = st.tree_cache.get(&pk(path)) {
            for (name, p) in ch {
                out.push(TreeRow { path: ss(p), label: ss(name), depth, expanded: st.tree_open.contains(&pk(p)), expandable: true, current: pk(p) == pk(cur), icon: ss("folder"), color: Color::from_rgb_u8(255, 200, 61) });
                walk(st, p, depth + 1, cur, out);
            }
        }
    }
    let mut out = Vec::new();
    for d in &st.drives {
        let label = if d.name.is_empty() { format!("{} ({})", st.tr.t("drive.local"), d.path.trim_end_matches(['\\', '/'])) } else { format!("{} ({})", d.name, d.path.trim_end_matches(['\\', '/'])) };
        out.push(TreeRow { path: ss(&d.path), label: ss(label), depth: 0, expanded: st.tree_open.contains(&pk(&d.path)), expandable: true, current: pk(&d.path) == pk(cur), icon: ss("hard-drive"), color: place_color("drive", st.dark) });
        walk(st, &d.path, 1, cur, &mut out);
    }
    out
}

/// Sidebar, home page data and global flags.
pub fn sync_chrome() {
    let c = ctx();
    let u = ui();
    let s = u.global::<State>();
    let st = c.st.borrow();
    let cur = st.panes[st.active].path.clone().unwrap_or_default();
    let dark = st.dark;
    let quick: Vec<Place> = quick_items(&st).into_iter().map(|(key, path, id)| match id {
        Some(id) => Place { label: ss(st.tr.t(&format!("place.{id}"))), sub: ss(&path), path: ss(&path), icon: ss(place_icon(&id)), color: place_color(&id, dark), folder: false, key: ss(key) },
        None => Place { label: ss(base_name(&path)), sub: ss(parent_of(&path).filter(|p| !p.is_empty()).unwrap_or_else(|| st.tr.t("place.thispc"))), path: ss(&path), icon: ss("folder"), color: place_color("x", dark), folder: true, key: ss(key) },
    }).collect();
    let mut home_places = Vec::new();
    if let Some((_, hp)) = st.places.iter().find(|(i, _)| i == "home") {
        home_places.push(Place { label: ss(base_name(hp)), sub: ss(hp), path: ss(hp), icon: ss("home"), color: place_color("home", dark), folder: false, key: ss("p:home") });
    }
    home_places.extend(quick.iter().map(|q| Place { sub: q.path.clone(), ..q.clone() }));
    let shown: HashSet<String> = home_places.iter().map(|p| pk(&p.path)).collect();
    let mut freq: Vec<(&String, &u32)> = st.s.frequent.iter().filter(|(p, _)| !shown.contains(&pk(p))).collect();
    freq.sort_by(|a, b| b.1.cmp(a.1));
    let frequent: Vec<Place> = freq.into_iter().take(8).map(|(p, _)| Place { label: ss(base_name(p)), sub: ss(parent_of(p).filter(|x| !x.is_empty()).unwrap_or_else(|| st.tr.t("place.thispc"))), path: ss(p), icon: ss("folder"), color: place_color("x", dark), folder: true, key: ss(format!("f:{}", pk(p))) }).collect();
    let recent: Vec<RecentRow> = st.s.recent.iter().map(|(p, t)| {
        let cat = cat_of(&base_name(p), false);
        RecentRow { name: ss(base_name(p)), path: ss(p), parent: ss(parent_of(p).unwrap_or_default()), when: ss(fmt::fmt_date(Some(*t), &st.s)), icon: ss(icon_of_cat(cat)) }
    }).collect();
    let drives: Vec<DriveCard> = st.drives.iter().map(|d| {
        let used = if d.total > 0 { (((d.total - d.free) as f64 / d.total as f64) * 100.0).round() as i32 } else { 0 };
        let label = if d.name.is_empty() { st.tr.t("drive.local") } else { d.name.clone() };
        DriveCard { label: ss(format!("{} ({})", label, d.path.trim_end_matches(['\\', '/']))), path: ss(&d.path), used_pct: used, free_text: ss(st.tr.tv("drive.free", &[("free", fmt::fmt_size(d.free, true)), ("total", fmt::fmt_size(d.total, true))])), full: used >= 90 }
    }).collect();
    let hour = chrono::Timelike::hour(&chrono::Local::now());
    let greet = st.tr.t(if hour < 5 || hour >= 18 { "home.greetEvening" } else if hour < 12 { "home.greetMorning" } else { "home.greetAfternoon" });
    let who = st.places.iter().find(|(i, _)| i == "home").map(|(_, p)| base_name(p)).unwrap_or_default();
    let free: u64 = st.drives.iter().map(|d| d.free).sum();
    let today = fmt::format_pattern(fmt::now_ms(), if st.s.lang == "vi" { "dd/MM/yyyy" } else { "MMMM d, yyyy" }, &st.s.lang);
    let tags: Vec<crate::NamedValue> = TAG_IDS.iter().filter(|id| st.s.tags.values().any(|m| m & tag_bit(id) != 0)).map(|id| crate::NamedValue { id: ss(id), label: ss(tag_label(&st, id)) }).collect();

    s.set_quick(model(quick));
    s.set_tree(model(tree_rows(&st, &cur)));
    s.set_home_places(model(home_places));
    s.set_frequent(model(frequent));
    s.set_recent(model(recent.clone()));
    s.set_drives(model(drives));
    s.set_greeting(ss(if who.is_empty() { greet } else { format!("{greet}, {who}") }));
    s.set_today(ss(today));
    s.set_home_drives_chip(ss(st.tr.tv("home.drivesFree", &[("n", st.drives.len().to_string()), ("free", fmt::fmt_size(free, true))])));
    s.set_home_recent_chip(ss(st.tr.tv("home.recentCount", &[("n", st.s.recent.len().to_string())])));
    s.set_tag_list(model(tags));
    s.set_active_pane(st.active as i32);
    s.set_dual(st.s.dual_pane);
    s.set_show_nav(st.s.show_nav);
    s.set_show_details(st.s.show_details);
    s.set_has_clip(st.clip.is_some());
    s.set_can_undo(!st.undo.is_empty());
    s.set_colorful_icons(st.s.color_icons);
    let name = match st.panes[st.active].path.as_deref() {
        Some(p) if !is_virtual(p) => format!("{} - Fluent File", base_name(p)),
        _ => "Fluent File".to_string(),
    };
    s.set_title(ss(name));
}

pub fn tag_label(st: &AppState, id: &str) -> String {
    st.s.tag_names.get(id).filter(|n| !n.trim().is_empty()).cloned().unwrap_or_else(|| st.tr.t(&format!("tag.{id}")))
}

pub fn sync_all() {
    sync_pane(0);
    sync_pane(1);
    sync_chrome();
    update_details();
}

/* ------------------------------------------------------------ navigation */

#[derive(Default, Clone)]
pub struct NavOpts {
    pub push: bool,
    pub silent: bool,
    pub select: Vec<String>,
}

pub fn navigate(p: usize, path: String, push: bool) {
    navigate_opts(p, path, NavOpts { push, silent: false, select: vec![] });
}
pub fn refresh(p: usize, select: Vec<String>) {
    let path = ctx().st.borrow().panes[p].path.clone();
    if let Some(path) = path {
        navigate_opts(p, path, NavOpts { push: false, silent: true, select });
    }
}
pub fn refresh_all() {
    let dual = ctx().st.borrow().s.dual_pane;
    refresh(0, vec![]);
    if dual {
        refresh(1, vec![]);
    }
}

pub fn navigate_opts(p: usize, path: String, o: NavOpts) {
    let c = ctx();
    let path = if path.trim().is_empty() && !path.is_empty() { String::new() } else { path.trim().trim_matches('"').to_string() };
    let token = {
        let mut st = c.st.borrow_mut();
        st.panes[p].token += 1;
        if !o.silent {
            st.panes[p].loading = true;
        }
        st.panes[p].token
    };
    if !o.silent {
        sync_pane(p);
    }
    if is_virtual(&path) {
        let drives = fsops::drives();
        c.st.borrow_mut().drives = drives;
        finish_nav(p, path, token, Ok(vec![]), o);
        return;
    }
    spawn(
        {
            let path = path.clone();
            move || fsops::list_dir(&path)
        },
        move |res| finish_nav(p, path, token, res, o),
    );
}

fn finish_nav(p: usize, path: String, token: u64, res: Result<Vec<fsops::Entry>, String>, o: NavOpts) {
    let c = ctx();
    if c.st.borrow().panes[p].token != token {
        return;
    }
    let entries = match res {
        Ok(e) => e,
        Err(e) => {
            c.st.borrow_mut().panes[p].loading = false;
            sync_pane(p);
            toast("error", &format!("{}: {}", tr("err.path"), err_text(&e)));
            // never leave a pane blank
            if c.st.borrow().panes[p].path.is_none() {
                navigate(p, String::new(), false);
            }
            return;
        }
    };
    let sig = entries.iter().fold(7u64, |h, e| h.wrapping_mul(31).wrapping_add(e.size).wrapping_add(e.modified.unwrap_or(0) as u64).wrapping_add(e.name.len() as u64)) ^ entries.len() as u64;
    let unchanged = {
        let st = c.st.borrow();
        let pane = &st.panes[p];
        o.silent && pane.path.as_deref() == Some(path.as_str()) && o.select.is_empty() && pane.search.is_none() && !is_virtual(&path) && sig == pane.sig
    };
    if unchanged {
        c.st.borrow_mut().panes[p].loading = false;
        sync_pane(p);
        return;
    }
    let changed;
    {
        let mut guard = c.st.borrow_mut();
        let st = &mut *guard;
        let pane = &mut st.panes[p];
        changed = pane.path.as_deref() != Some(path.as_str());
        if o.push && changed {
            if let Some(cur) = pane.path.clone() {
                let i = pane.active;
                pane.tabs[i].back.push(cur);
                pane.tabs[i].fwd.clear();
            }
        }
        let i = pane.active;
        pane.tabs[i].path = Some(path.clone());
        pane.loading = false;
        pane.entries = entries;
        pane.search = None;
        pane.sig = sig;
        if changed {
            pane.path = Some(path.clone());
            pane.selected.clear();
            pane.anchor = None;
            pane.focus = None;
            pane.filter.clear();
            pane.kind = "all".into();
            pane.renaming = None;
            pane.dir_sizes.clear();
        } else {
            let keep: HashSet<String> = pane.entries.iter().map(|e| e.path.clone()).collect();
            pane.selected.retain(|x| keep.contains(x));
        }
        if changed && !is_virtual(&path) {
            bump_frequent(&mut st.s, &path);
            st.s.session = st.panes[0].tabs.iter().map(|t| t.path.clone().unwrap_or_else(|| HOME.into())).collect();
        }
        let dirs: Vec<(String, String)> = st.panes[p].entries.iter().filter(|e| e.is_dir).map(|e| (e.name.clone(), e.path.clone())).collect();
        if !is_virtual(&path) {
            let mut d = dirs;
            d.sort_by(|a, b| fmt::natural_cmp(&a.0, &b.0));
            st.tree_cache.insert(pk(&path), d);
        }
        rebuild_view(&mut st.panes[p], &st.s, &st.tr);
    }
    if changed {
        start_watch(p, &path);
    }
    reset_models(p);
    if !o.select.is_empty() {
        select_paths(p, &o.select);
    } else {
        sync_pane(p);
    }
    if c.st.borrow().s.auto_expand_tree && !is_virtual(&path) {
        reveal_in_tree(&path);
    }
    sync_chrome();
    update_details();
    start_dir_sizes(p);
    mark_dirty();
}

fn bump_frequent(s: &mut Settings, path: &str) {
    if parent_of(path).as_deref() == Some("") {
        return;
    }
    *s.frequent.entry(path.to_string()).or_insert(0) += 1;
    if s.frequent.len() > 60 {
        let mut v: Vec<(String, u32)> = s.frequent.iter().map(|(k, v)| (k.clone(), *v)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        for (k, _) in v.into_iter().skip(40) {
            s.frequent.remove(&k);
        }
    }
}

fn start_watch(p: usize, path: &str) {
    let c = ctx();
    let w = if is_virtual(path) {
        None
    } else {
        tools::watch_dir(path, std::sync::Arc::new(move || {
            let _ = slint::invoke_from_event_loop(move || refresh(p, vec![]));
        }))
    };
    c.st.borrow_mut().panes[p].watch = w;
}

fn start_dir_sizes(p: usize) {
    let c = ctx();
    let (paths, token, on) = {
        let st = c.st.borrow();
        let pane = &st.panes[p];
        let dirs: Vec<String> = pane.entries.iter().filter(|e| e.is_dir && (st.s.show_hidden || !e.hidden)).take(400).map(|e| e.path.clone()).collect();
        (dirs, pane.token, st.s.folder_sizes && pane.search.is_none() && layout_of(&st.s, pane.path.as_deref()).view == "details")
    };
    if !on || paths.is_empty() {
        return;
    }
    tools::dir_sizes(paths, p, token, std::sync::Arc::new(move |path, size, _partial| {
        let _ = slint::invoke_from_event_loop(move || dir_size_ready(p, token, path, size));
    }));
}

fn dir_size_ready(p: usize, token: u64, path: String, size: u64) {
    let c = ctx();
    {
        let mut st = c.st.borrow_mut();
        if st.panes[p].token != token {
            return;
        }
        st.panes[p].dir_sizes.insert(path.clone(), size);
    }
    let (oi, sort_size) = {
        let st = c.st.borrow();
        (st.panes[p].index.get(&path).copied(), st.layout(p).sort_key == "size")
    };
    if sort_size {
        // keep the order correct while sizes stream in (cheap: only for the visible directory)
        rebuild(p);
        return;
    }
    if let Some(oi) = oi {
        notify_order(p, oi);
    }
}

pub fn notify_order(p: usize, oi: usize) {
    let c = ctx();
    let (view, disp) = {
        let st = c.st.borrow();
        (st.layout(p).view, st.panes[p].disp_of_order.get(oi).copied())
    };
    if view == "details" {
        if let Some(d) = disp {
            c.rows[p].notify.row_changed(d as usize);
        }
    } else {
        c.grids[p].cell_changed(oi);
    }
}

pub fn go_back(p: usize) {
    let c = ctx();
    let (target, from) = {
        let st = c.st.borrow();
        let pane = &st.panes[p];
        let tb = &pane.tabs[pane.active];
        (tb.back.last().cloned(), pane.path.clone())
    };
    let Some(target) = target else { return };
    {
        let mut st = c.st.borrow_mut();
        let i = st.panes[p].active;
        let tb = &mut st.panes[p].tabs[i];
        tb.back.pop();
        if let Some(f) = from {
            tb.fwd.push(f);
        }
    }
    navigate(p, target, false);
}
pub fn go_forward(p: usize) {
    let c = ctx();
    let (target, from) = {
        let st = c.st.borrow();
        let pane = &st.panes[p];
        let tb = &pane.tabs[pane.active];
        (tb.fwd.last().cloned(), pane.path.clone())
    };
    let Some(target) = target else { return };
    {
        let mut st = c.st.borrow_mut();
        let i = st.panes[p].active;
        let tb = &mut st.panes[p].tabs[i];
        tb.fwd.pop();
        if let Some(f) = from {
            tb.back.push(f);
        }
    }
    navigate(p, target, false);
}
pub fn jump_history(p: usize, back: bool, idx: usize) {
    let c = ctx();
    let target = {
        let mut st = c.st.borrow_mut();
        let from = st.panes[p].path.clone();
        let i = st.panes[p].active;
        let tb = &mut st.panes[p].tabs[i];
        let list = if back { &mut tb.back } else { &mut tb.fwd };
        if idx >= list.len() {
            return;
        }
        let target = list[idx].clone();
        let nearer: Vec<String> = list[idx + 1..].iter().rev().cloned().collect();
        list.truncate(idx);
        let other = if back { &mut tb.fwd } else { &mut tb.back };
        if let Some(f) = from {
            other.push(f);
        }
        other.extend(nearer);
        target
    };
    navigate(p, target, false);
}
pub fn go_up(p: usize) {
    let cur = ctx().st.borrow().panes[p].path.clone();
    if let Some(cur) = cur {
        if let Some(par) = parent_of(&cur) {
            if !cur.is_empty() {
                navigate_opts(p, par, NavOpts { push: true, silent: false, select: vec![cur] });
            }
        }
    }
}

/* ------------------------------------------------------------ tabs */

pub fn load_tab(p: usize, i: usize) {
    let path = {
        let mut st = ctx().st.borrow_mut();
        st.panes[p].active = i;
        st.panes[p].path = None;
        st.panes[p].tabs[i].path.clone()
    };
    navigate(p, path.unwrap_or_default(), false);
}
pub fn new_tab(p: usize, path: Option<String>) {
    let start = {
        let mut st = ctx().st.borrow_mut();
        let start = path.unwrap_or_else(|| st.panes[p].path.clone().unwrap_or_default());
        st.panes[p].tabs.push(Tab { path: Some(start), back: vec![], fwd: vec![] });
        start_of(&st, p)
    };
    let _ = start;
    let i = ctx().st.borrow().panes[p].tabs.len() - 1;
    load_tab(p, i);
}
fn start_of(st: &AppState, p: usize) -> String {
    st.panes[p].path.clone().unwrap_or_default()
}
pub fn close_tab(p: usize, i: usize) {
    let c = ctx();
    let (was_active, newi) = {
        let mut st = c.st.borrow_mut();
        let pane = &mut st.panes[p];
        if pane.tabs.len() <= 1 || i >= pane.tabs.len() {
            return;
        }
        let was = i == pane.active;
        pane.tabs.remove(i);
        if !was && i < pane.active {
            pane.active -= 1;
        }
        let ni = i.min(pane.tabs.len() - 1);
        (was, ni)
    };
    if was_active {
        load_tab(p, newi);
    } else {
        sync_pane(p);
    }
}
pub fn switch_tab(p: usize, i: usize) {
    let ok = {
        let st = ctx().st.borrow();
        i != st.panes[p].active && i < st.panes[p].tabs.len()
    };
    if ok {
        load_tab(p, i);
    }
}
pub fn move_tab(p: usize, from: usize, to: usize) {
    {
        let mut st = ctx().st.borrow_mut();
        let pane = &mut st.panes[p];
        if from == to || to >= pane.tabs.len() || from >= pane.tabs.len() {
            return;
        }
        let cur = pane.active;
        let t = pane.tabs.remove(from);
        pane.tabs.insert(to, t);
        pane.active = if cur == from { to } else if from < cur && to >= cur { cur - 1 } else if from > cur && to <= cur { cur + 1 } else { cur };
    }
    sync_pane(p);
}

/* ------------------------------------------------------------ selection */

/// maps a UI row index (list row, or grid row*256+col) to an index in `pane.order`
pub fn order_of_row(p: usize, row: i32) -> Option<usize> {
    let st = ctx().st.borrow();
    let pane = &st.panes[p];
    if st.layout(p).view == "details" {
        match pane.disp.get(row as usize)? {
            Disp::Item(oi) => Some(*oi),
            Disp::Header(_) => None,
        }
    } else {
        let (r, col) = ((row / 256) as usize, (row % 256) as usize);
        match pane.grid.get(r)? {
            GridDef::Cells { start, count } if col < *count => Some(start + col),
            _ => None,
        }
    }
}

pub fn apply_selection(p: usize, old: HashSet<String>) {
    let c = ctx();
    let changed: Vec<usize> = {
        let st = c.st.borrow();
        let pane = &st.panes[p];
        old.symmetric_difference(&pane.selected).filter_map(|path| pane.index.get(path).copied()).collect()
    };
    if changed.len() > 300 {
        reset_models(p);
    } else {
        for oi in changed {
            notify_order(p, oi);
        }
    }
    sync_pane(p);
    update_details();
}

pub fn select_order(p: usize, oi: usize, ctrl: bool, shift: bool) {
    let c = ctx();
    let old = c.st.borrow().panes[p].selected.clone();
    {
        let mut st = c.st.borrow_mut();
        let pane = &mut st.panes[p];
        let Some(path) = pane.entry_at_order(oi).map(|e| e.path.clone()) else { return };
        let anchor_oi = pane.anchor.as_ref().and_then(|a| pane.index.get(a).copied());
        if shift && anchor_oi.is_some() {
            let ai = anchor_oi.unwrap();
            let (a, b) = (ai.min(oi), ai.max(oi));
            if !ctrl {
                pane.selected.clear();
            }
            let paths: Vec<String> = (a..=b).filter_map(|k| pane.entry_at_order(k).map(|e| e.path.clone())).collect();
            pane.selected.extend(paths);
        } else if ctrl {
            if !pane.selected.remove(&path) {
                pane.selected.insert(path.clone());
            }
            pane.anchor = Some(path.clone());
        } else {
            pane.selected.clear();
            pane.selected.insert(path.clone());
            pane.anchor = Some(path.clone());
        }
        pane.focus = Some(path);
    }
    apply_selection(p, old);
}

pub fn select_paths(p: usize, paths: &[String]) {
    let c = ctx();
    let old = c.st.borrow().panes[p].selected.clone();
    {
        let mut st = c.st.borrow_mut();
        let pane = &mut st.panes[p];
        let set: HashSet<&String> = paths.iter().collect();
        pane.selected = pane.order.iter().filter_map(|&i| pane.entries.get(i as usize)).filter(|e| set.contains(&e.path)).map(|e| e.path.clone()).collect();
        let first = pane.order.iter().filter_map(|&i| pane.entries.get(i as usize)).find(|e| pane.selected.contains(&e.path)).map(|e| e.path.clone());
        pane.anchor = first.clone();
        pane.focus = first;
    }
    apply_selection(p, old);
}

pub fn clear_selection(p: usize) {
    let old = ctx().st.borrow().panes[p].selected.clone();
    if old.is_empty() {
        return;
    }
    {
        let mut st = ctx().st.borrow_mut();
        st.panes[p].selected.clear();
        st.panes[p].anchor = None;
    }
    apply_selection(p, old);
}
pub fn select_all(p: usize) {
    let old = ctx().st.borrow().panes[p].selected.clone();
    {
        let mut st = ctx().st.borrow_mut();
        let pane = &mut st.panes[p];
        pane.selected = pane.order.iter().filter_map(|&i| pane.entries.get(i as usize)).map(|e| e.path.clone()).collect();
    }
    apply_selection(p, old);
}
pub fn invert_selection(p: usize) {
    let old = ctx().st.borrow().panes[p].selected.clone();
    {
        let mut st = ctx().st.borrow_mut();
        let pane = &mut st.panes[p];
        let cur = pane.selected.clone();
        pane.selected = pane.order.iter().filter_map(|&i| pane.entries.get(i as usize)).filter(|e| !cur.contains(&e.path)).map(|e| e.path.clone()).collect();
    }
    apply_selection(p, old);
}
pub fn select_group(p: usize, disp_row: usize) {
    let (start, n) = {
        let st = ctx().st.borrow();
        match st.panes[p].disp.get(disp_row) {
            Some(Disp::Header(g)) => (st.panes[p].groups[*g].start, st.panes[p].groups[*g].count),
            _ => return,
        }
    };
    let old = ctx().st.borrow().panes[p].selected.clone();
    {
        let mut st = ctx().st.borrow_mut();
        let pane = &mut st.panes[p];
        pane.selected = (start..start + n).filter_map(|k| pane.entry_at_order(k).map(|e| e.path.clone())).collect();
    }
    apply_selection(p, old);
}

pub fn move_focus(p: usize, delta: i32, shift: bool) {
    let target = {
        let st = ctx().st.borrow();
        let pane = &st.panes[p];
        let n = pane.order.len() as i32;
        if n == 0 {
            return;
        }
        let cur = pane.focus.as_ref().and_then(|f| pane.index.get(f)).map(|&i| i as i32).unwrap_or(-1);
        if cur < 0 { if delta > 0 { 0 } else { n - 1 } } else { (cur + delta).clamp(0, n - 1) }
    };
    select_order(p, target as usize, false, shift);
}
pub fn focus_index(p: usize, i: i32, shift: bool) {
    let n = ctx().st.borrow().panes[p].order.len() as i32;
    if n > 0 {
        select_order(p, i.clamp(0, n - 1) as usize, false, shift);
    }
}

thread_local! {
    static TYPE_BUF: RefCell<(String, Option<std::time::Instant>)> = const { RefCell::new((String::new(), None)) };
}
pub fn type_ahead(p: usize, ch: &str) {
    let buf = TYPE_BUF.with(|b| {
        let mut b = b.borrow_mut();
        if b.1.map(|t| t.elapsed() > Duration::from_millis(700)).unwrap_or(true) {
            b.0.clear();
        }
        b.0.push_str(&ch.to_lowercase());
        b.1 = Some(std::time::Instant::now());
        b.0.clone()
    });
    let i = {
        let st = ctx().st.borrow();
        let pane = &st.panes[p];
        pane.order.iter().position(|&i| pane.entries[i as usize].name.to_lowercase().starts_with(&buf))
    };
    if let Some(i) = i {
        focus_index(p, i as i32, false);
    }
}

pub fn set_active(p: usize) {
    let changed = {
        let mut st = ctx().st.borrow_mut();
        let ch = st.active != p;
        st.active = p;
        ch
    };
    if changed {
        ui().global::<State>().set_active_pane(p as i32);
        sync_chrome();
        update_details();
    }
}

pub fn set_filter(p: usize, text: String) {
    {
        ctx().st.borrow_mut().panes[p].filter = text;
    }
    rebuild(p);
}
pub fn set_kind(p: usize, kind: String) {
    {
        ctx().st.borrow_mut().panes[p].kind = kind;
    }
    rebuild(p);
}
/// Returns true when there was something to clear.
pub fn clear_search(p: usize) -> bool {
    let (had_search, had_filter) = {
        let mut st = ctx().st.borrow_mut();
        let pane = &mut st.panes[p];
        let r = (pane.search.is_some(), !pane.filter.is_empty());
        pane.filter.clear();
        r
    };
    if had_search {
        refresh(p, vec![]);
    } else if had_filter {
        rebuild(p);
    }
    had_search || had_filter
}

/* ------------------------------------------------------------ opening */

pub fn add_recent(path: &str) {
    let mut st = ctx().st.borrow_mut();
    st.s.recent.retain(|(p, _)| pk(p) != pk(path));
    st.s.recent.insert(0, (path.to_string(), fmt::now_ms()));
    st.s.recent.truncate(20);
}

pub fn open_path(p: usize, path: &str, is_dir: bool) {
    if is_dir {
        navigate(p, path.to_string(), true);
        return;
    }
    match fsops::open_item(path) {
        Ok(()) => {
            add_recent(path);
            sync_chrome();
            mark_dirty();
        }
        Err(e) => toast_err(&e),
    }
}
pub fn open_row(p: usize, row: i32) {
    if let Some(oi) = order_of_row(p, row) {
        let e = ctx().st.borrow().panes[p].entry_at_order(oi).map(|e| (e.path.clone(), e.is_dir));
        if let Some((path, d)) = e {
            open_path(p, &path, d);
        }
    }
}
pub fn open_selection(p: usize) {
    let sel: Vec<(String, bool)> = ctx().st.borrow().panes[p].selected_entries().iter().map(|e| (e.path.clone(), e.is_dir)).collect();
    if sel.len() == 1 {
        open_path(p, &sel[0].0, sel[0].1);
    } else {
        for (path, d) in sel.iter().filter(|x| !x.1) {
            open_path(p, path, *d);
        }
    }
}

pub fn selected_paths(p: usize) -> Vec<String> {
    let st = ctx().st.borrow();
    st.panes[p].selected_entries().iter().map(|e| e.path.clone()).collect()
}
pub fn current_dir(p: usize) -> Option<String> {
    ctx().st.borrow().panes[p].path.clone().filter(|x| !is_virtual(x))
}

/* ------------------------------------------------------------ clipboard & file operations */

pub fn copy_to_clip(p: usize, cut: bool) {
    let paths = selected_paths(p);
    if paths.is_empty() {
        return;
    }
    let n = paths.len();
    {
        ctx().st.borrow_mut().clip = Some((paths, cut));
    }
    reset_models(0);
    reset_models(1);
    sync_chrome();
    toast("info", &trv(if cut { "msg.cutN" } else { "msg.copiedN" }, &[("n", n.to_string())]));
}

pub fn copy_text(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
    toast("success", &tr("msg.copied"));
}
pub fn copy_paths(p: usize) {
    let sel = selected_paths(p);
    let list: Vec<String> = if !sel.is_empty() { sel.iter().map(|s| format!("\"{s}\"")).collect() } else { current_dir(p).map(|d| vec![format!("\"{d}\"")]).unwrap_or_default() };
    if !list.is_empty() {
        copy_text(&list.join("\n"));
    }
}

pub fn paste_clip(p: usize) {
    let (clip, dest) = {
        let st = ctx().st.borrow();
        (st.clip.clone(), st.panes[p].path.clone())
    };
    let (Some((paths, cut)), Some(dest)) = (clip, dest) else { return };
    if is_virtual(&dest) {
        return;
    }
    run_paste(paths, dest, cut);
}
pub fn copy_to_other(p: usize, mv: bool) {
    let (dest, sel) = {
        let st = ctx().st.borrow();
        (st.panes[1 - p].path.clone(), selected_paths(p))
    };
    match dest {
        Some(d) if !is_virtual(&d) && !sel.is_empty() => run_paste(sel, d, mv),
        _ => toast("warning", &tr("msg.noTarget")),
    }
}

pub fn run_paste(sources: Vec<String>, dest: String, mv: bool) {
    let conflicts = fsops::check_conflicts(&sources, &dest);
    if conflicts.is_empty() {
        do_paste(sources, dest, mv, "rename".into());
        return;
    }
    let shown = conflicts.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + if conflicts.len() > 3 { ", …" } else { "" };
    let msg = trv("conflict.msg", &[("n", conflicts.len().to_string()), ("names", shown.clone()), ("name", shown)]);
    crate::dialogs::ask(
        &tr("conflict.title"),
        &msg,
        "alert",
        "warning",
        vec![("cancel", tr("common.cancel"), "x", "text"), ("skip", tr("conflict.skip"), "skip", "tonal"), ("rename", tr("conflict.both"), "copy", "tonal"), ("replace", tr("conflict.replace"), "refresh", "danger")],
        None,
        Box::new(move |id, _| {
            if id != "cancel" {
                do_paste(sources, dest, mv, id);
            }
        }),
    );
}

fn do_paste(sources: Vec<String>, dest: String, mv: bool, policy: String) {
    {
        let c = ctx();
        c.extra.borrow_mut().op_start = Some(std::time::Instant::now());
        let s = ui();
        let g = s.global::<State>();
        g.set_op_title(ss(tr(if mv { "op.moving" } else { "op.copying" })));
        g.set_op_name(ss(""));
        g.set_op_progress(0.0);
        g.set_op_text(ss(""));
        g.set_op_visible(false);
    }
    let (src2, dest2) = (sources.clone(), dest.clone());
    spawn(
        move || {
            fsops::paste_items(&src2, &dest2, mv, &policy, &mut |done, total, name| {
                let name = name.to_string();
                let _ = slint::invoke_from_event_loop(move || op_progress(done, total, name));
            })
        },
        move |res| {
            let c = ctx();
            c.extra.borrow_mut().op_start = None;
            ui().global::<State>().set_op_visible(false);
            match res {
                Ok(created) => {
                    let ok: Vec<String> = created.iter().filter(|c| !c.is_empty()).cloned().collect();
                    let op = if mv {
                        UndoOp::Move(sources.iter().zip(created.iter()).filter(|(f, t)| !t.is_empty() && f != t).map(|(f, t)| (f.clone(), t.clone())).collect())
                    } else {
                        UndoOp::Create(ok.clone())
                    };
                    {
                        let mut st = c.st.borrow_mut();
                        st.undo.push(op);
                        if st.undo.len() > 30 {
                            st.undo.remove(0);
                        }
                        if mv && matches!(st.clip, Some((_, true))) {
                            st.clip = None;
                        }
                    }
                    toast("success", &trv("msg.pasted", &[("n", ok.len().to_string())]));
                    let a = c.st.borrow().active;
                    let here = c.st.borrow().panes[a].path.as_deref() == Some(dest.as_str());
                    if here {
                        refresh(a, ok);
                    }
                    refresh_all();
                    reset_models(0);
                    reset_models(1);
                    sync_chrome();
                }
                Err(e) => {
                    toast(if e.contains("cancelled") { "warning" } else { "error" }, &err_text(&e));
                    refresh_all();
                }
            }
        },
    );
}

fn op_progress(done: u64, total: u64, name: String) {
    let c = ctx();
    let started = c.extra.borrow().op_start;
    let Some(t0) = started else { return };
    if t0.elapsed() < Duration::from_millis(350) {
        return;
    }
    let u = ui();
    let g = u.global::<State>();
    g.set_op_visible(true);
    g.set_op_name(ss(name));
    g.set_op_progress(if total > 0 { (done as f32 / total as f32).min(1.0) } else { 0.0 });
    g.set_op_text(ss(if total > 0 { format!("{} / {}", fmt::fmt_size(done, true), fmt::fmt_size(total, true)) } else { String::new() }));
}

pub fn drop_payload(target_pane: usize, target_dir: &str, payload: &str, ctrl: bool) {
    let mut it = payload.splitn(2, '\n');
    let src_pane: usize = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let path = it.next().unwrap_or("").to_string();
    if path.is_empty() {
        return;
    }
    let sel = {
        let st = ctx().st.borrow();
        if st.panes[src_pane.min(1)].selected.contains(&path) { st.panes[src_pane.min(1)].selected.iter().cloned().collect::<Vec<_>>() } else { vec![path] }
    };
    let dest = if target_dir.is_empty() { current_dir(target_pane) } else { Some(target_dir.to_string()) };
    let Some(dest) = dest else { return };
    // same drive -> move, different drive -> copy (like Explorer); Ctrl forces copy
    let drive = |p: &str| p.chars().take(2).collect::<String>().to_lowercase();
    let mv = !ctrl && sel.iter().all(|s| drive(s) == drive(&dest));
    run_paste(sel, dest, mv);
}

pub fn delete_selection(p: usize, permanent: bool) {
    let sel: Vec<(String, String)> = ctx().st.borrow().panes[p].selected_entries().iter().map(|e| (e.path.clone(), e.name.clone())).collect();
    if sel.is_empty() {
        return;
    }
    let confirm = permanent || ctx().st.borrow().s.confirm_delete;
    let paths: Vec<String> = sel.iter().map(|s| s.0.clone()).collect();
    let run = move || {
        let paths2 = paths.clone();
        spawn(move || fsops::delete_items(&paths2, permanent), move |res| {
            match res {
                Ok(()) => {
                    if !permanent {
                        ctx().st.borrow_mut().undo.push(UndoOp::Trash(paths));
                    }
                    clear_selection(p);
                    toast("success", &tr("msg.deleted"));
                }
                Err(e) => toast_err(&e),
            }
            refresh_all();
            sync_chrome();
        });
    };
    if !confirm {
        run();
        return;
    }
    let one = sel.len() == 1;
    let msg = if permanent {
        if one { trv("confirm.permOne", &[("name", sel[0].1.clone())]) } else { trv("confirm.permMany", &[("n", sel.len().to_string())]) }
    } else if one { trv("confirm.one", &[("name", sel[0].1.clone())]) } else { trv("confirm.many", &[("n", sel.len().to_string())]) };
    crate::dialogs::ask(
        &tr(if permanent { "confirm.permTitle" } else { "confirm.title" }),
        &msg,
        "trash",
        "danger",
        vec![("cancel", tr("common.cancel"), "x", "text"), ("ok", tr(if permanent { "cmd.deletePerm" } else { "cmd.delete" }), "trash", "danger")],
        None,
        Box::new(move |id, _| {
            if id == "ok" {
                run();
            }
        }),
    );
}

pub fn new_item(p: usize, kind: &str) {
    let Some(dir) = current_dir(p) else { return };
    let key = match kind { "folder" => "name.newFolder", "markdown" => "name.newMarkdown", "json" => "name.newJson", "html" => "name.newHtml", "csv" => "name.newCsv", _ => "name.newText" };
    match fsops::create_item(&dir, &tr(key), kind == "folder") {
        Ok(path) => {
            ctx().st.borrow_mut().undo.push(UndoOp::Create(vec![path.clone()]));
            ctx().st.borrow_mut().panes[p].filter.clear();
            navigate_opts(p, dir, NavOpts { push: false, silent: true, select: vec![path.clone()] });
            // start renaming once the folder has been re-read
            slint::Timer::single_shot(Duration::from_millis(120), move || begin_rename(p, &path));
        }
        Err(e) => toast_err(&e),
    }
}

pub fn begin_rename(p: usize, path: &str) {
    let oi = {
        let mut st = ctx().st.borrow_mut();
        st.panes[p].renaming = Some(path.to_string());
        st.panes[p].index.get(path).copied()
    };
    if let Some(oi) = oi {
        notify_order(p, oi);
    }
}
pub fn cancel_rename(p: usize) {
    let old = ctx().st.borrow_mut().panes[p].renaming.take();
    if let Some(path) = old {
        let oi = ctx().st.borrow().panes[p].index.get(&path).copied();
        if let Some(oi) = oi {
            notify_order(p, oi);
        }
    }
    ui().global::<State>().set_typing(false);
}
pub fn commit_rename(p: usize, path: &str, new_name: &str) {
    cancel_rename(p);
    let old_name = ctx().st.borrow().panes[p].entries.iter().find(|e| e.path == path).map(|e| e.name.clone());
    let Some(old_name) = old_name else { return };
    let nn = new_name.trim();
    if nn.is_empty() || nn == old_name {
        return;
    }
    match fsops::rename_item(path, nn) {
        Ok(np) => {
            ctx().st.borrow_mut().undo.push(UndoOp::Rename { from: path.to_string(), to: np.clone() });
            refresh(p, vec![np]);
            sync_chrome();
        }
        Err(e) => toast_err(&e),
    }
}
pub fn rename_selection(p: usize) {
    let sel = selected_paths(p);
    match sel.len() {
        0 => {}
        1 => begin_rename(p, &sel[0]),
        _ => crate::dialogs::open_batch_rename(p, sel),
    }
}

pub fn undo_last() {
    let op = {
        let mut st = ctx().st.borrow_mut();
        st.undo.pop()
    };
    let Some(op) = op else {
        toast("warning", &tr("msg.nothingUndo"));
        return;
    };
    spawn(
        move || -> Result<(), String> {
            match op {
                UndoOp::Rename { from, to } => { fsops::rename_item(&to, &base_name(&from))?; }
                UndoOp::RenameMany(pairs) => { for (f, t) in pairs.iter().rev() { fsops::rename_item(t, &base_name(f))?; } }
                UndoOp::Move(pairs) => {
                    for (f, t) in pairs {
                        let back = parent_of(&f).unwrap_or_default();
                        fsops::paste_items(&[t], &back, true, "rename", &mut |_, _, _| {})?;
                    }
                }
                UndoOp::Trash(paths) => { fsops::restore_trashed(&paths)?; }
                UndoOp::Create(paths) => fsops::delete_items(&paths, false)?,
            }
            Ok(())
        },
        |res| {
            match res {
                Ok(()) => toast("success", &tr("msg.undone")),
                Err(e) => toast_err(&e),
            }
            refresh_all();
            sync_chrome();
        },
    );
}

pub fn extract(p: usize, path: String, to_folder: bool) {
    let dest = parent_of(&path).unwrap_or_default();
    spawn(move || fsops::extract_archive(&path, &dest, to_folder), move |res| match res {
        Ok(out) => {
            toast("success", &tr("msg.extracted"));
            refresh(p, if to_folder { vec![out] } else { vec![] });
        }
        Err(e) => toast_err(&e),
    });
}
pub fn compress(p: usize, kind: &'static str) {
    let (sel, dir) = {
        let st = ctx().st.borrow();
        let sel: Vec<(String, String, bool)> = st.panes[p].selected_entries().iter().map(|e| (e.path.clone(), e.name.clone(), e.is_dir)).collect();
        (sel, st.panes[p].path.clone())
    };
    let Some(dir) = dir else { return };
    if sel.is_empty() {
        return;
    }
    let name = if sel.len() == 1 { if sel[0].2 { sel[0].1.clone() } else { stem_of(&sel[0].1).to_string() } } else { base_name(&dir) };
    let paths: Vec<String> = sel.into_iter().map(|s| s.0).collect();
    spawn(move || fsops::compress_items(&paths, &dir, &name, kind), move |res| match res {
        Ok(out) => {
            ctx().st.borrow_mut().undo.push(UndoOp::Create(vec![out.clone()]));
            toast("success", &tr("msg.compressed"));
            refresh(p, vec![out]);
        }
        Err(e) => toast_err(&e),
    });
}

/* ------------------------------------------------------------ tags / pins */

pub fn toggle_tag(paths: &[String], tag: &str) {
    let bit = tag_bit(tag);
    {
        let mut st = ctx().st.borrow_mut();
        let all = paths.iter().all(|p| st.s.tags.get(&pk(p)).copied().unwrap_or(0) & bit != 0);
        for p in paths {
            let k = pk(p);
            let cur = st.s.tags.get(&k).copied().unwrap_or(0);
            let next = if all { cur & !bit } else { cur | bit };
            if next == 0 { st.s.tags.remove(&k); } else { st.s.tags.insert(k, next); }
        }
    }
    after_tag_change();
}
pub fn clear_tags(paths: &[String]) {
    {
        let mut st = ctx().st.borrow_mut();
        for p in paths {
            st.s.tags.remove(&pk(p));
        }
    }
    after_tag_change();
}
fn after_tag_change() {
    mark_dirty();
    let kinds: Vec<String> = (0..2).map(|p| ctx().st.borrow().panes[p].kind.clone()).collect();
    for p in 0..2 {
        if kinds[p].starts_with("tag") {
            rebuild(p);
        } else {
            reset_models(p);
        }
    }
    sync_chrome();
}
pub fn is_pinned(path: &str) -> bool {
    ctx().st.borrow().s.pinned.iter().any(|p| pk(p) == pk(path))
}
pub fn toggle_pin(path: &str) {
    {
        let mut st = ctx().st.borrow_mut();
        if let Some(i) = st.s.pinned.iter().position(|p| pk(p) == pk(path)) {
            st.s.pinned.remove(i);
        } else {
            st.s.pinned.push(path.to_string());
        }
    }
    mark_dirty();
    sync_chrome();
}

/* ------------------------------------------------------------ tree */

pub fn tree_toggle(path: &str) {
    let k = pk(path);
    let open = ctx().st.borrow().tree_open.contains(&k);
    if open {
        ctx().st.borrow_mut().tree_open.remove(&k);
        sync_chrome();
        return;
    }
    ctx().st.borrow_mut().tree_open.insert(k.clone());
    let cached = ctx().st.borrow().tree_cache.contains_key(&k);
    if cached {
        sync_chrome();
        return;
    }
    let path = path.to_string();
    spawn(
        {
            let path = path.clone();
            move || {
                let mut d: Vec<(String, String)> = fsops::list_dir(&path).unwrap_or_default().into_iter().filter(|e| e.is_dir && !e.hidden).map(|e| (e.name, e.path)).collect();
                d.sort_by(|a, b| fmt::natural_cmp(&a.0, &b.0));
                d
            }
        },
        move |d| {
            ctx().st.borrow_mut().tree_cache.insert(pk(&path), d);
            sync_chrome();
        },
    );
}
pub fn reveal_in_tree(path: &str) {
    let parts = crumbs_of(path);
    let mut need = Vec::new();
    {
        let mut st = ctx().st.borrow_mut();
        for (_, p) in &parts {
            st.tree_open.insert(pk(p));
            if !st.tree_cache.contains_key(&pk(p)) {
                need.push(p.clone());
            }
        }
    }
    for p in need {
        let key = pk(&p);
        spawn(
            move || {
                let mut d: Vec<(String, String)> = fsops::list_dir(&p).unwrap_or_default().into_iter().filter(|e| e.is_dir && !e.hidden).map(|e| (e.name, e.path)).collect();
                d.sort_by(|a, b| fmt::natural_cmp(&a.0, &b.0));
                d
            },
            move |d| {
                ctx().st.borrow_mut().tree_cache.insert(key, d);
                sync_chrome();
            },
        );
    }
    sync_chrome();
}

/* ------------------------------------------------------------ thumbnails */

pub fn thumb_ready(path: String, icon: bool, buf: slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let c = ctx();
    let key = format!("{}|{}", path, if icon { "i" } else { "t" });
    let img = slint::Image::from_rgba8(buf);
    {
        let mut st = c.st.borrow_mut();
        st.thumbs.put(key.clone(), img);
        st.pending.borrow_mut().remove(&key);
    }
    for p in 0..2 {
        let oi = c.st.borrow().panes[p].index.get(&path).copied();
        if let Some(oi) = oi {
            notify_order(p, oi);
        }
    }
    update_details_thumb(&path);
}

/* ------------------------------------------------------------ details pane */

fn update_details_thumb(path: &str) {
    let c = ctx();
    let sel = {
        let st = c.st.borrow();
        let p = st.active;
        let v = selected_paths_locked(&st, p);
        v.len() == 1 && v[0] == path
    };
    if sel {
        update_details();
    }
}
fn selected_paths_locked(st: &AppState, p: usize) -> Vec<String> {
    st.panes[p].selected_entries().iter().map(|e| e.path.clone()).collect()
}

pub fn update_details() {
    let c = ctx();
    if !c.st.borrow().s.show_details {
        return;
    }
    let u = ui();
    let g = u.global::<State>();
    let st = c.st.borrow();
    let p = st.active;
    let pane = &st.panes[p];
    let sel = pane.selected_entries();
    let t = &st.tr;
    let mut rows: Vec<PropRow> = Vec::new();
    let (mut title, mut sub, mut icon, mut text) = (String::new(), String::new(), "file".to_string(), String::new());
    let mut thumb = slint::Image::default();
    let mut has_thumb = false;
    if sel.len() == 1 {
        let e = sel[0];
        title = e.name.clone();
        sub = type_label(e, t);
        icon = icon_of_cat(cat_of(&e.name, e.is_dir)).to_string();
        rows.push(PropRow { label: ss(t.t("props.size")), value: ss(if e.is_dir { pane.dir_sizes.get(&e.path).map(|s| fmt::fmt_size(*s, true)).unwrap_or_default() } else { fmt::fmt_size(e.size, true) }) });
        rows.push(PropRow { label: ss(t.t("props.modified")), value: ss(fmt::fmt_date(e.modified, &st.s)) });
        rows.push(PropRow { label: ss(t.t("props.created")), value: ss(fmt::fmt_date(e.created, &st.s)) });
        rows.push(PropRow { label: ss(t.t("props.location")), value: ss(parent_of(&e.path).unwrap_or_default()) });
        if !e.is_dir {
            let key = format!("{}|t", e.path);
            if let Some(img) = st.thumbs.get(&key) {
                thumb = img.clone();
                has_thumb = true;
            }
            let ext = ext_of(&e.name);
            if matches!(cat_of_ext(&ext), Some("text") | Some("code")) && e.size < 20 * 1024 * 1024 {
                text = fsops::preview_text(&e.path, 3000).unwrap_or_default();
            }
        }
    } else if sel.len() > 1 {
        title = t.tv("props.multi", &[("n", sel.len().to_string())]);
        let total: u64 = sel.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        rows.push(PropRow { label: ss(t.t("props.size")), value: ss(fmt::fmt_size(total, true)) });
        icon = "copy".into();
    }
    g.set_d_title(ss(title));
    g.set_d_sub(ss(sub));
    g.set_d_icon(ss(icon));
    g.set_d_thumb(thumb);
    g.set_d_has_thumb(has_thumb);
    g.set_d_rows(model(rows));
    g.set_d_text(ss(text));
}

/* ------------------------------------------------------------ menu helpers shared with menus.rs */

pub fn menu_entry(id: &str, label: impl AsRef<str>, icon: &str) -> MenuEntry {
    MenuEntry { id: ss(id), label: ss(label), icon: ss(icon), enabled: true, ..Default::default() }
}

#[allow(dead_code)]
pub fn dlg_button(id: &str, label: &str, icon: &str, tone: &str) -> DlgButton {
    DlgButton { id: ss(id), label: ss(label), icon: ss(icon), tone: ss(tone) }
}
#[allow(dead_code)]
pub fn unused_backend(_: &Backend) {}

pub fn rebuild_grid_for(p: usize) {
    let c = ctx();
    {
        let mut st = c.st.borrow_mut();
        rebuild_grid(&mut st.panes[p]);
    }
    c.grids[p].reset();
}

/// Width (logical px) that fits the longest visible value of a column.
pub fn fit_width(st: &AppState, p: usize, col: &str) -> f32 {
    let pane = &st.panes[p];
    let mut longest = 0usize;
    for e in pane.entries.iter().take(2000) {
        let len = match col {
            "modified" => fmt::fmt_date(e.modified, &st.s).chars().count(),
            "created" => fmt::fmt_date(e.created, &st.s).chars().count(),
            "type" => type_label(e, &st.tr).chars().count(),
            _ => fmt::fmt_size(e.size, false).chars().count().max(7),
        };
        longest = longest.max(len);
    }
    ((longest as f32) * 8.0 + 28.0).clamp(70.0, 420.0)
}
