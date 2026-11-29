//! Modal dialogs: confirm/prompt, properties, batch rename, advanced search, palette, quick look,
//! folder designer, duplicate finder, disk usage and the settings handler.
use crate::{
    app::*,
    fmt, fsops,
    model::*,
    settings::{pk, CustomCmd, FolderStyle, RStyle, SavedSearch},
    thumbs, tools, Backend, ColInfo, DlgButton, DupRow, MenuToggle, NamedValue, PaletteItem, PropRow, RenamePreviewRow, State, SwatchItem, UsageRow,
};
use rand::{seq::SliceRandom, Rng};
use slint::{ComponentHandle, SharedString};
use std::collections::HashSet;

pub fn set_modal(name: &str) {
    ui().global::<State>().set_modal(ss(name));
}
pub fn close_modal() {
    set_modal("");
    {
        let c = ctx();
        c.extra.borrow_mut().dialog_cb = None;
        c.extra.borrow_mut().lb_items.clear();
    }
    crate::tools::SEARCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let u = ui();
    u.global::<State>().set_typing(false);
    u.global::<State>().set_focus_tick(u.global::<State>().get_focus_tick() + 1);
}

/* ------------------------------------------------------------ confirm / prompt */

pub fn ask(title: &str, msg: &str, icon: &str, tone: &str, buttons: Vec<(&str, String, &str, &str)>, prompt: Option<(String, String)>, cb: Box<dyn FnOnce(String, String)>) {
    let u = ui();
    let s = u.global::<State>();
    s.set_dlg_title(ss(title));
    s.set_dlg_msg(ss(msg));
    s.set_dlg_icon(ss(icon));
    s.set_dlg_tone(ss(tone));
    s.set_dlg_prompt(prompt.is_some());
    let (label, value) = prompt.unwrap_or_default();
    s.set_dlg_label(ss(label));
    s.set_dlg_value(ss(value));
    s.set_dlg_buttons(model(buttons.into_iter().map(|(id, l, i, t)| DlgButton { id: ss(id), label: ss(l), icon: ss(i), tone: ss(t) }).collect()));
    ctx().extra.borrow_mut().dialog_cb = Some(cb);
    s.set_modal(ss("confirm"));
}
pub fn dialog_result(id: &str, value: &str) {
    let cb = ctx().extra.borrow_mut().dialog_cb.take();
    close_modal();
    if let Some(cb) = cb {
        cb(id.to_string(), value.to_string());
    }
}
pub fn info(title: &str, msg: &str, icon: &str) {
    ask(title, msg, icon, "info", vec![("ok", tr("common.ok"), "check", "primary")], None, Box::new(|_, _| {}));
}

/* ------------------------------------------------------------ properties */

pub fn show_props(p: usize, paths: Vec<String>) {
    let paths = if paths.is_empty() { current_dir(p).into_iter().collect() } else { paths };
    if paths.is_empty() {
        return;
    }
    let u = ui();
    let s = u.global::<State>();
    s.set_props_drive(false);
    s.set_props_title(ss(tr("props.title")));
    s.set_props_icon(ss("info"));
    s.set_props_rows(model(vec![PropRow { label: ss(tr("props.size")), value: ss(tr("props.calculating")) }]));
    s.set_modal(ss("props"));
    spawn(
        move || {
            if paths.len() == 1 {
                (fsops::item_properties(&paths[0]).ok(), paths.len(), 0u64)
            } else {
                let total: u64 = paths.iter().map(|p| fsops::tree_size(std::path::Path::new(p))).sum();
                (None, paths.len(), total)
            }
        },
        |(pr, n, total)| {
            let (lang_s, rows, title, icon);
            {
                let c = ctx();
                let st = c.st.borrow();
                let t = &st.tr;
                lang_s = st.s.clone();
                if let Some(pr) = pr {
                    let cat = cat_of(&pr.name, pr.is_dir);
                    title = pr.name.clone();
                    icon = icon_of_cat(cat).to_string();
                    let mut r = vec![
                        PropRow { label: ss(t.t("props.type")), value: ss(type_label(&fsops::Entry { name: pr.name.clone(), path: pr.path.clone(), is_dir: pr.is_dir, size: pr.size, modified: None, created: None, hidden: false, readonly: false }, t)) },
                        PropRow { label: ss(t.t("props.location")), value: ss(parent_of(&pr.path).unwrap_or_default()) },
                        PropRow { label: ss(t.t("props.size")), value: ss(format!("{} ({} {})", fmt::fmt_size(pr.size, true), pr.size, t.t("props.bytes"))) },
                    ];
                    if pr.is_dir {
                        r.push(PropRow { label: ss(t.t("props.contains")), value: ss(t.tv("props.containsVal", &[("files", pr.files.to_string()), ("folders", pr.folders.to_string())])) });
                    }
                    r.push(PropRow { label: ss(t.t("props.created")), value: ss(fmt::fmt_date(pr.created, &lang_s)) });
                    r.push(PropRow { label: ss(t.t("props.modified")), value: ss(fmt::fmt_date(pr.modified, &lang_s)) });
                    r.push(PropRow { label: ss(t.t("props.accessed")), value: ss(fmt::fmt_date(pr.accessed, &lang_s)) });
                    let mut a = Vec::new();
                    if pr.readonly { a.push(t.t("props.readonly")); }
                    if pr.hidden { a.push(t.t("props.hidden")); }
                    r.push(PropRow { label: ss(t.t("props.attributes")), value: ss(a.join(", ")) });
                    rows = r;
                } else {
                    title = t.tv("props.multi", &[("n", n.to_string())]);
                    icon = "copy".into();
                    rows = vec![PropRow { label: ss(t.t("props.size")), value: ss(fmt::fmt_size(total, true)) }];
                }
            }
            let s = ui().global::<State>();
            s.set_props_title(ss(title));
            s.set_props_icon(ss(icon));
            s.set_props_rows(model(rows));
        },
    );
}

pub fn show_drive_props(path: &str) {
    let c = ctx();
    let d = c.st.borrow().drives.iter().find(|d| d.path.eq_ignore_ascii_case(path)).cloned();
    let Some(d) = d else { return show_props(0, vec![path.to_string()]) };
    let st = c.st.borrow();
    let t = &st.tr;
    let used = d.total.saturating_sub(d.free);
    let rows = vec![
        PropRow { label: ss(t.t("props.path")), value: ss(&d.path) },
        PropRow { label: ss(t.t("props.fs")), value: ss(&d.fs) },
        PropRow { label: ss(t.t("props.used")), value: ss(fmt::fmt_size(used, true)) },
        PropRow { label: ss(t.t("props.free")), value: ss(fmt::fmt_size(d.free, true)) },
        PropRow { label: ss(t.t("props.capacity")), value: ss(fmt::fmt_size(d.total, true)) },
    ];
    let s = ui().global::<State>();
    s.set_props_title(ss(if d.name.is_empty() { t.t("drive.local") } else { d.name.clone() }));
    s.set_props_icon(ss("hard-drive"));
    s.set_props_rows(model(rows));
    s.set_props_drive(true);
    s.set_props_used(if d.total > 0 { used as f32 / d.total as f32 } else { 0.0 });
    s.set_modal(ss("props"));
}

/* ------------------------------------------------------------ batch rename */

pub fn open_batch_rename(_p: usize, paths: Vec<String>) {
    let n = paths.len();
    ctx().extra.borrow_mut().rn_targets = paths;
    let s = ui().global::<State>();
    s.set_rn_count(n as i32);
    s.set_rn_preview(model(vec![]));
    s.set_modal(ss("rename"));
}

pub struct RnSpec {
    pub mode: String,
    pub pattern: String,
    pub find: String,
    pub repl: String,
    pub match_case: bool,
    pub case: String,
    pub regex: bool,
    pub start: i64,
    pub step: i64,
    pub pad: usize,
}

fn apply_case(s: &str, mode: &str) -> String {
    match mode {
        "lower" => s.to_lowercase(),
        "upper" => s.to_uppercase(),
        "title" => s.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default() }).collect::<Vec<_>>().join(" "),
        _ => s.to_string(),
    }
}

pub fn compute_rename(paths: &[String], sp: &RnSpec, modified: &dyn Fn(&str) -> Option<i64>) -> Vec<(String, String)> {
    let re = if sp.mode == "replace" && sp.regex && !sp.find.is_empty() {
        regex::RegexBuilder::new(&sp.find).case_insensitive(!sp.match_case).build().ok()
    } else {
        None
    };
    paths.iter().enumerate().map(|(i, path)| {
        let name = base_name(path);
        let is_dir = std::path::Path::new(path).is_dir();
        let (stem, ext) = fsops::split_name(&name, is_dir);
        let n = sp.start + sp.step * i as i64;
        let ns = format!("{:0w$}", n, w = sp.pad.max(1));
        let new_stem = if sp.mode == "pattern" {
            let date = modified(path).map(|m| fmt::format_pattern(m, "yyyy-MM-dd", "en")).unwrap_or_default();
            sp.pattern.replace("{name}", &stem).replace("{n}", &ns).replace("{date}", &date).replace("{ext}", ext.trim_start_matches('.'))
        } else if sp.find.is_empty() {
            stem.clone()
        } else if let Some(r) = &re {
            r.replace_all(&stem, sp.repl.as_str()).into_owned()
        } else if sp.match_case {
            stem.replace(&sp.find, &sp.repl)
        } else {
            let l = stem.to_lowercase();
            let f = sp.find.to_lowercase();
            let mut out = String::new();
            let mut last = 0;
            let mut hay = l.as_str();
            let mut off = 0;
            while let Some(i) = hay.find(&f) {
                out.push_str(&stem[last..off + i]);
                out.push_str(&sp.repl);
                last = off + i + f.len();
                off = last;
                hay = &l[off..];
            }
            out.push_str(&stem[last..]);
            out
        };
        (name, format!("{}{}", apply_case(&new_stem, &sp.case), ext))
    }).collect()
}

fn spec(a: (String, String, String, String, bool, String, bool, String, String, String)) -> RnSpec {
    RnSpec { mode: a.0, pattern: a.1, find: a.2, repl: a.3, match_case: a.4, case: a.5, regex: a.6, start: a.7.trim().parse().unwrap_or(1), step: a.8.trim().parse().unwrap_or(1), pad: a.9.trim().parse().unwrap_or(1) }
}

pub fn rename_preview(a: (String, String, String, String, bool, String, bool, String, String, String)) {
    let sp = spec(a);
    let targets = ctx().extra.borrow().rn_targets.clone();
    let res = compute_rename(&targets, &sp, &|p| std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64));
    let mut seen = HashSet::new();
    let mut problems = 0;
    let rows: Vec<RenamePreviewRow> = res.iter().map(|(f, t)| {
        let bad = t.is_empty() || t.chars().any(|c| "\\/:*?\"<>|".contains(c)) || !seen.insert(t.to_lowercase());
        if bad { problems += 1; }
        RenamePreviewRow { from: ss(f), to: ss(t), bad }
    }).collect();
    let s = ui().global::<State>();
    s.set_rn_count(rows.len() as i32);
    s.set_rn_problems(problems);
    s.set_rn_preview(model(rows));
}

pub fn rename_apply(a: (String, String, String, String, bool, String, bool, String, String, String)) {
    let sp = spec(a);
    let targets = ctx().extra.borrow().rn_targets.clone();
    let res = compute_rename(&targets, &sp, &|p| std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64));
    let pairs: Vec<(String, String)> = targets.iter().zip(res.iter()).filter(|(p, (f, t))| f != t && !p.is_empty()).map(|(p, (_, t))| (p.clone(), t.clone())).collect();
    close_modal();
    let p = ctx().st.borrow().active;
    spawn(
        move || -> Result<Vec<(String, String)>, String> {
            // two-phase rename so that swaps / shifts never collide
            let mut tmp = Vec::new();
            for (i, (path, _)) in pairs.iter().enumerate() {
                let t = fsops::rename_item(path, &format!("~ff_tmp_{i}_{}", rand::thread_rng().gen::<u32>()))?;
                tmp.push(t);
            }
            let mut done = Vec::new();
            for ((from, name), t) in pairs.iter().zip(tmp.iter()) {
                let np = fsops::rename_item(t, name)?;
                done.push((from.clone(), np));
            }
            Ok(done)
        },
        move |r| match r {
            Ok(done) => {
                let news: Vec<String> = done.iter().map(|d| d.1.clone()).collect();
                ctx().st.borrow_mut().undo.push(UndoOp::RenameMany(done));
                refresh(p, news);
                sync_chrome();
            }
            Err(e) => {
                toast_err(&e);
                refresh(p, vec![]);
            }
        },
    );
}

/* random rename */
pub fn random_name(pattern: &str, orig_stem: &str, n: usize) -> String {
    let mut rng = rand::thread_rng();
    let words = ["amber", "river", "pixel", "maple", "cobalt", "echo", "nova", "delta", "lunar", "ember", "coral", "atlas", "frost", "zephyr"];
    let re = regex::Regex::new(r"\{(l|u|d|a|A|n):?(\d*)\}|\{(guid|date|time|ts|name|word)\}").unwrap();
    re.replace_all(pattern, |c: &regex::Captures| {
        if let Some(k) = c.get(1) {
            let len: usize = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(8);
            let pick = |set: &str| -> String { (0..len).map(|_| set.chars().nth(rng.gen_range(0..set.len())).unwrap()).collect() };
            match k.as_str() {
                "l" => pick("abcdefghijklmnopqrstuvwxyz"),
                "u" => pick("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
                "d" => pick("0123456789"),
                "a" => pick("abcdefghijklmnopqrstuvwxyz0123456789"),
                "A" => pick("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"),
                _ => format!("{:0w$}", n + 1, w = len.max(1)),
            }
        } else {
            match c.get(3).map(|m| m.as_str()).unwrap_or("") {
                "guid" => format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", rng.gen::<u32>(), rng.gen::<u16>(), rng.gen::<u16>(), rng.gen::<u16>(), rng.gen::<u64>() & 0xffff_ffff_ffff),
                "date" => fmt::format_pattern(fmt::now_ms(), "yyyyMMdd", "en"),
                "time" => fmt::format_pattern(fmt::now_ms(), "HHmmss", "en"),
                "ts" => fmt::now_ms().to_string(),
                "name" => orig_stem.to_string(),
                _ => words.choose(&mut rng).unwrap().to_string(),
            }
        }
    }).into_owned()
}

pub fn random_rename(p: usize, pattern: &str) {
    let sel = selected_paths(p);
    if sel.is_empty() {
        return;
    }
    let mut pairs = Vec::new();
    for (i, path) in sel.iter().enumerate() {
        let name = base_name(path);
        let is_dir = std::path::Path::new(path).is_dir();
        let (stem, ext) = fsops::split_name(&name, is_dir);
        pairs.push((path.clone(), format!("{}{}", random_name(pattern, &stem, i), ext)));
    }
    spawn(
        move || -> Result<Vec<(String, String)>, String> {
            let mut done = Vec::new();
            for (path, nn) in pairs {
                let np = fsops::rename_item(&path, &nn)?;
                done.push((path, np));
            }
            Ok(done)
        },
        move |r| match r {
            Ok(done) => {
                let news: Vec<String> = done.iter().map(|d| d.1.clone()).collect();
                let n = done.len();
                ctx().st.borrow_mut().undo.push(UndoOp::RenameMany(done));
                toast("success", &trv("msg.randomDone", &[("n", n.to_string())]));
                refresh(p, news);
                sync_chrome();
            }
            Err(e) => toast_err(&e),
        },
    );
}

/* ------------------------------------------------------------ search */

fn parse_size(s: &str, unit: &str) -> Option<u64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    let m = match unit { "GB" => 1024f64 * 1024.0 * 1024.0, "MB" => 1024.0 * 1024.0, _ => 1024.0 };
    Some((v * m) as u64)
}
fn parse_date(s: &str, end: bool) -> Option<i64> {
    use chrono::{NaiveDate, TimeZone};
    let d = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()?;
    let t = if end { d.and_hms_opt(23, 59, 59)? } else { d.and_hms_opt(0, 0, 0)? };
    chrono::Local.from_local_datetime(&t).single().map(|x| x.timestamp_millis())
}

pub fn open_search_dialog() {
    let c = ctx();
    let (dir, hist, saved) = {
        let st = c.st.borrow();
        (st.panes[st.active].path.clone().filter(|p| !is_virtual(p)), st.s.search_history.clone(), st.s.saved_searches.clone())
    };
    let Some(dir) = dir else { return };
    let s = ui().global::<State>();
    s.set_search_scope(ss(trv("search.scope", &[("folder", base_name(&dir))])));
    s.set_search_history(model(hist.into_iter().map(ss).collect()));
    s.set_saved_searches(model(saved.iter().map(|x| crate::SavedSearchRow { name: ss(&x.name), summary: ss(summary_of(x)) }).collect()));
    s.set_modal(ss("search"));
}
fn summary_of(x: &SavedSearch) -> String {
    let mut v = vec![x.q.clone()];
    if x.kind != "all" && !x.kind.is_empty() { v.push(x.kind.clone()); }
    v.retain(|s| !s.is_empty());
    v.join(" · ")
}

pub fn run_search(q: String, regex: bool, kind: String, min: (String, String), max: (String, String), after: String, before: String) {
    let p = ctx().st.borrow().active;
    let Some(dir) = current_dir(p) else { return };
    if !q.trim().is_empty() {
        let mut st = ctx().st.borrow_mut();
        st.s.search_history.retain(|h| h != &q);
        st.s.search_history.insert(0, q.clone());
        st.s.search_history.truncate(10);
    }
    let opts = tools::SearchOpts {
        id: fmt::now_ms() as u64,
        regex,
        exts: kind_exts(&kind),
        min_size: parse_size(&min.0, &min.1),
        max_size: parse_size(&max.0, &max.1),
        after: parse_date(&after, false),
        before: parse_date(&before, true),
    };
    close_modal();
    start_search(p, dir, q, opts);
}

pub fn start_search(p: usize, dir: String, q: String, opts: tools::SearchOpts) {
    let token = {
        let mut st = ctx().st.borrow_mut();
        st.panes[p].token += 1;
        st.panes[p].loading = true;
        st.panes[p].token
    };
    sync_pane(p);
    let q2 = q.clone();
    spawn(move || tools::search_dir(&dir, &q2, 5000, &opts), move |res| {
        let c = ctx();
        if c.st.borrow().panes[p].token != token {
            return;
        }
        match res {
            Ok(entries) => {
                {
                    let mut guard = c.st.borrow_mut();
                    let st = &mut *guard;
                    let pane = &mut st.panes[p];
                    pane.loading = false;
                    pane.entries = entries;
                    pane.search = Some(q);
                    pane.selected.clear();
                    pane.filter.clear();
                    rebuild_view(pane, &st.s, &st.tr);
                }
                reset_models(p);
                sync_pane(p);
            }
            Err(e) => {
                c.st.borrow_mut().panes[p].loading = false;
                sync_pane(p);
                if !e.contains("cancelled") {
                    toast_err(&e);
                }
            }
        }
    });
}
pub fn deep_search(p: usize, q: String) {
    if q.trim().is_empty() {
        return;
    }
    let Some(dir) = current_dir(p) else { return };
    start_search(p, dir, q.clone(), tools::SearchOpts { id: fmt::now_ms() as u64, ..Default::default() });
}

pub fn search_save(a: (String, bool, String, String, String, String, String)) {
    let (q, regex, kind, min, max, after, before) = a;
    if q.trim().is_empty() {
        return;
    }
    {
        let mut st = ctx().st.borrow_mut();
        st.s.saved_searches.retain(|s| s.name != q);
        st.s.saved_searches.push(SavedSearch { name: q.clone(), q, regex, kind, min, max, after, before });
    }
    mark_dirty();
    open_search_dialog();
}
pub fn search_use_saved(i: usize) {
    let s = ctx().st.borrow().s.saved_searches.get(i).cloned();
    if let Some(s) = s {
        let split = |v: &str| { let mut it = v.splitn(2, '|'); (it.next().unwrap_or("").to_string(), it.next().unwrap_or("MB").to_string()) };
        run_search(s.q, s.regex, s.kind, split(&s.min), split(&s.max), s.after, s.before);
    }
}
pub fn search_delete_saved(i: usize) {
    {
        let mut st = ctx().st.borrow_mut();
        if i < st.s.saved_searches.len() {
            st.s.saved_searches.remove(i);
        }
    }
    mark_dirty();
    open_search_dialog();
}

/* ------------------------------------------------------------ palette */

struct Cmd(&'static str, &'static str, &'static str);
const COMMANDS: &[Cmd] = &[
    Cmd("new-tab", "tab.new", "plus"),
    Cmd("new-window", "cmd.newWindow", "external"),
    Cmd("settings", "toolbar.settings", "settings"),
    Cmd("dual", "view.dual", "columns"),
    Cmd("details-pane", "view.detailsPane", "panel-right"),
    Cmd("nav-pane", "view.nav", "panel-left"),
    Cmd("hidden", "view.hidden", "eye"),
    Cmd("ext", "view.ext", "file"),
    Cmd("fullscreen", "view.fullscreen", "grid"),
    Cmd("adv-search", "cmd.advSearch", "search"),
    Cmd("dupes", "cmd.dupes", "layers"),
    Cmd("usage", "cmd.usage", "pie"),
    Cmd("new-folder", "name.newFolder", "folder"),
    Cmd("new-text", "name.newText", "file-text"),
    Cmd("select-all", "cmd.selectAll", "check"),
    Cmd("refresh", "common.reset", "refresh"),
    Cmd("terminal", "cmd.openTerminal", "terminal"),
    Cmd("clean-temp", "sys.cleanTemp", "trash"),
    Cmd("sys:taskmgr", "sys.taskmgr", "wrench"),
    Cmd("sys:control", "sys.control", "wrench"),
    Cmd("sys:settings", "sys.settings", "settings"),
    Cmd("sys:diskmgmt", "sys.diskmgmt", "hard-drive"),
    Cmd("sys:devmgmt", "sys.devmgmt", "wrench"),
    Cmd("sys:services", "sys.services", "wrench"),
    Cmd("sys:cleanmgr", "sys.cleanmgr", "trash"),
    Cmd("sys:envvars", "sys.envvars", "wrench"),
];

pub fn palette_query(q: &str) {
    let c = ctx();
    let st = c.st.borrow();
    let ql = q.trim().to_lowercase();
    let mut items: Vec<PaletteItem> = Vec::new();
    if !q.trim().is_empty() && (q.contains('\\') || q.contains('/') || q.chars().nth(1) == Some(':')) {
        items.push(PaletteItem { id: ss(format!("go:{}", q.trim())), icon: ss("arrow-right"), label: ss(format!("{} {}", tr_in(&st, "cmd.open"), q.trim())), sub: ss("") });
    }
    let mut extra: Vec<PaletteItem> = Vec::new();
    let mut push = |id: String, icon: &str, label: String, sub: String| {
        if ql.is_empty() || label.to_lowercase().contains(&ql) || sub.to_lowercase().contains(&ql) {
            extra.push(PaletteItem { id: ss(id), icon: ss(icon), label: ss(label), sub: ss(sub) });
        }
    };
    for c in COMMANDS {
        push(format!("cmd:{}", c.0), c.2, st.tr.t(c.1), String::new());
    }
    for (id, p) in &st.places {
        push(format!("go:{p}"), place_icon(id), st.tr.t(&format!("place.{id}")), p.clone());
    }
    for d in &st.drives {
        push(format!("go:{}", d.path), "hard-drive", d.path.clone(), d.name.clone());
    }
    for p in &st.s.pinned {
        push(format!("go:{p}"), "folder", base_name(p), p.clone());
    }
    let mut fr: Vec<_> = st.s.frequent.iter().collect();
    fr.sort_by(|a, b| b.1.cmp(a.1));
    for (p, _) in fr.into_iter().take(12) {
        push(format!("go:{p}"), "folder", base_name(p), p.clone());
    }
    for (p, _) in &st.s.recent {
        push(format!("file:{p}"), icon_of_cat(cat_of(&base_name(p), false)), base_name(p), p.clone());
    }
    items.append(&mut extra);
    if !ql.is_empty() {
        let pane = &st.panes[st.active];
        for e in pane.entries.iter().filter(|e| e.name.to_lowercase().contains(&ql)).take(15) {
            let (k, icon) = if e.is_dir { ("go", "folder") } else { ("file", icon_of_cat(cat_of(&e.name, false))) };
            items.push(PaletteItem { id: ss(format!("{k}:{}", e.path)), icon: ss(icon), label: ss(&e.name), sub: ss(parent_of(&e.path).unwrap_or_default()) });
        }
    }
    items.truncate(40);
    drop(st);
    ui().global::<State>().set_palette_items(model(items));
}
fn tr_in(st: &AppState, k: &str) -> String {
    st.tr.t(k)
}
pub fn palette_run(id: &str) {
    close_modal();
    let p = ctx().st.borrow().active;
    if let Some(cmd) = id.strip_prefix("cmd:") {
        crate::menus::run_command(cmd);
    } else if let Some(path) = id.strip_prefix("go:") {
        navigate(p, path.to_string(), true);
    } else if let Some(path) = id.strip_prefix("file:") {
        open_path(p, path, false);
    }
}

/* ------------------------------------------------------------ quick look */

pub fn open_preview(p: usize) {
    let (items, idx) = {
        let st = ctx().st.borrow();
        let pane = &st.panes[p];
        let files: Vec<String> = pane.order.iter().filter_map(|&i| pane.entries.get(i as usize)).filter(|e| !e.is_dir).map(|e| e.path.clone()).collect();
        let cur = pane.focus.clone().or_else(|| pane.selected.iter().next().cloned());
        let idx = cur.and_then(|c| files.iter().position(|f| *f == c)).unwrap_or(0);
        (files, idx)
    };
    if items.is_empty() {
        return;
    }
    {
        let mut ex = ctx().extra.borrow_mut();
        ex.lb_items = items;
        ex.lb_idx = idx;
    }
    set_modal("lightbox");
    load_lightbox();
}
pub fn lb_step(d: i32) {
    {
        let mut ex = ctx().extra.borrow_mut();
        let n = ex.lb_items.len() as i32;
        if n == 0 {
            return;
        }
        ex.lb_idx = (ex.lb_idx as i32 + d).rem_euclid(n) as usize;
    }
    load_lightbox();
}
pub fn lb_current() -> Option<String> {
    let ex = ctx().extra.borrow();
    ex.lb_items.get(ex.lb_idx).cloned()
}
fn load_lightbox() {
    let Some(path) = lb_current() else { return };
    let (pos, n) = {
        let ex = ctx().extra.borrow();
        (ex.lb_idx + 1, ex.lb_items.len())
    };
    let s = ui().global::<State>();
    let name = base_name(&path);
    let size = std::fs::metadata(&path).map(|m| fmt::fmt_size(m.len(), true)).unwrap_or_default();
    s.set_lb_title(ss(&name));
    s.set_lb_pos(ss(format!("{pos} / {n}")));
    s.set_lb_info(ss(size));
    s.set_lb_text(ss(""));
    let cat = cat_of_ext(&ext_of(&name));
    match cat {
        Some("image") if ext_of(&name) != "svg" => {
            s.set_lb_kind(ss("image"));
            let p2 = path.clone();
            spawn(move || thumbs::load_full(&p2), move |buf| {
                if lb_current().as_deref() != Some(path.as_str()) {
                    return;
                }
                let s = ui().global::<State>();
                match buf {
                    Some(b) => s.set_lb_image(slint::Image::from_rgba8(b)),
                    None => s.set_lb_kind(ss("none")),
                }
            });
        }
        Some("text") | Some("code") | Some("doc") if cat != Some("doc") => match fsops::preview_text(&path, 200_000) {
            Ok(t) => {
                s.set_lb_kind(ss("text"));
                s.set_lb_text(ss(t));
            }
            Err(_) => s.set_lb_kind(ss("none")),
        },
        _ => s.set_lb_kind(ss("none")),
    }
}

/* ------------------------------------------------------------ folder designer */

const PRESETS: &[(&str, &str, &str)] = &[
    ("FFE9A6", "FFC83D", "Sun"), ("FFD0D0", "F25C54", "Red"), ("FFD9B0", "F7863C", "Orange"), ("D6F5C4", "58C16A", "Green"),
    ("C4F0F0", "26B5C9", "Teal"), ("C7DEFF", "3A82F7", "Blue"), ("E0CCFF", "8B5CF6", "Purple"), ("FFD0EC", "E8479B", "Pink"),
    ("E6E6E6", "8A94A6", "Grey"),
];
const GLYPHS: &[&str] = &["", "star", "home", "image", "music", "video", "file-text", "archive", "code", "download", "briefcase", "pin", "tag", "settings", "globe", "terminal", "palette", "eye", "layers", "pie", "wrench", "app", "sheet", "slides", "clock", "sun", "moon", "monitor"];

pub fn open_style(path: &str) {
    let existing = ctx().st.borrow().folder_style(path).cloned();
    let style = existing.unwrap_or(FolderStyle { c1: "#FFE9A6".into(), c2: "#FFC83D".into(), glyph: String::new() });
    ctx().extra.borrow_mut().style_path = Some(path.to_string());
    ctx().extra.borrow_mut().style = style;
    let s = ui().global::<State>();
    s.set_fs_name(ss(base_name(path)));
    s.set_fs_glyphs(model(GLYPHS.iter().map(|g| NamedValue { id: ss(g), label: ss(g) }).collect()));
    s.set_fs_presets(model(PRESETS.iter().map(|(a, b, n)| { let _ = a; SwatchItem { hex: parse_color(b).unwrap(), name: ss(n) } }).collect()));
    sync_style_ui();
    s.set_modal(ss("style"));
}
fn sync_style_ui() {
    let st = ctx().extra.borrow().style.clone();
    let s = ui().global::<State>();
    s.set_fs_c1(ss(&st.c1));
    s.set_fs_c2(ss(&st.c2));
    s.set_fs_glyph(ss(&st.glyph));
    s.set_fs_c1_color(parse_color(&st.c1).unwrap_or(slint::Color::from_rgb_u8(255, 233, 166)));
    s.set_fs_c2_color(parse_color(&st.c2).unwrap_or(slint::Color::from_rgb_u8(255, 200, 61)));
}
pub fn style_set(field: &str, value: &str) {
    {
        let mut ex = ctx().extra.borrow_mut();
        match field {
            "c1" => ex.style.c1 = value.to_string(),
            "c2" => ex.style.c2 = value.to_string(),
            "glyph" => ex.style.glyph = value.to_string(),
            "preset" => {
                if let Some((a, b, _)) = value.parse::<usize>().ok().and_then(|i| PRESETS.get(i)) {
                    ex.style.c1 = format!("#{a}");
                    ex.style.c2 = format!("#{b}");
                }
            }
            _ => {}
        }
    }
    let s = ui().global::<State>();
    let st = ctx().extra.borrow().style.clone();
    s.set_fs_c1_color(parse_color(&st.c1).unwrap_or(slint::Color::from_rgb_u8(255, 233, 166)));
    s.set_fs_c2_color(parse_color(&st.c2).unwrap_or(slint::Color::from_rgb_u8(255, 200, 61)));
    s.set_fs_glyph(ss(&st.glyph));
    if field == "preset" {
        s.set_fs_c1(ss(&st.c1));
        s.set_fs_c2(ss(&st.c2));
    }
}
pub fn style_apply() {
    let (path, style) = {
        let ex = ctx().extra.borrow();
        (ex.style_path.clone(), ex.style.clone())
    };
    if let Some(path) = path {
        ctx().st.borrow_mut().s.folder_styles.insert(pk(&path), style);
        mark_dirty();
    }
    close_modal();
    reset_models(0);
    reset_models(1);
}
pub fn style_reset() {
    let path = ctx().extra.borrow().style_path.clone();
    if let Some(path) = path {
        ctx().st.borrow_mut().s.folder_styles.remove(&pk(&path));
        mark_dirty();
    }
    close_modal();
    reset_models(0);
    reset_models(1);
}

/* ------------------------------------------------------------ duplicates */

pub fn open_dupes() {
    let s = ui().global::<State>();
    ctx().extra.borrow_mut().dup_groups.clear();
    s.set_dup_rows(model(vec![]));
    s.set_dup_status(ss(""));
    s.set_modal(ss("dupes"));
}
fn sync_dupes() {
    let ex = ctx().extra.borrow();
    let mut rows = Vec::new();
    for (size, files) in &ex.dup_groups {
        rows.push(DupRow { header: true, text: ss(trv("dupes.group", &[("n", files.len().to_string()), ("size", fmt::fmt_size(*size, true))])), sub: ss(""), path: ss(""), checked: false });
        for (p, checked) in files {
            rows.push(DupRow { header: false, text: ss(p), sub: ss(fmt::fmt_size(*size, true)), path: ss(p), checked: *checked });
        }
    }
    let freeable: u64 = ex.dup_groups.iter().map(|(s, f)| s * (f.len() as u64 - 1)).sum();
    let groups = ex.dup_groups.len();
    drop(ex);
    let s = ui().global::<State>();
    s.set_dup_rows(model(rows));
    if groups > 0 {
        s.set_dup_status(ss(trv("dupes.summary", &[("groups", groups.to_string()), ("size", fmt::fmt_size(freeable, true))])));
    }
}
pub fn dupes_scan(min_kb: &str) {
    let p = ctx().st.borrow().active;
    let Some(dir) = current_dir(p) else { return };
    let min = min_kb.trim().parse::<u64>().unwrap_or(1) * 1024;
    let s = ui().global::<State>();
    s.set_dup_busy(true);
    s.set_dup_status(ss(trv("dupes.scanning", &[("n", "0".into())])));
    spawn(
        move || {
            tools::find_duplicates(&dir, min, &mut |phase, done, total| {
                let phase = phase.to_string();
                let _ = slint::invoke_from_event_loop(move || {
                    let t = if phase == "scan" { trv("dupes.scanning", &[("n", done.to_string())]) } else { trv("dupes.hashing", &[("done", done.to_string()), ("total", total.to_string())]) };
                    ui().global::<State>().set_dup_status(ss(t));
                });
            })
        },
        |res| {
            let s = ui().global::<State>();
            s.set_dup_busy(false);
            match res {
                Ok(groups) => {
                    ctx().extra.borrow_mut().dup_groups = groups.into_iter().map(|g| (g.size, g.paths.into_iter().enumerate().map(|(i, p)| (p, i > 0)).collect())).collect();
                    if ctx().extra.borrow().dup_groups.is_empty() {
                        s.set_dup_status(ss(tr("dupes.none")));
                    }
                    sync_dupes();
                }
                Err(e) => s.set_dup_status(ss(err_text(&e))),
            }
        },
    );
}
fn dup_at(row: usize) -> Option<(usize, usize)> {
    let ex = ctx().extra.borrow();
    let mut r = 0;
    for (gi, (_, files)) in ex.dup_groups.iter().enumerate() {
        r += 1;
        for fi in 0..files.len() {
            if r == row {
                return Some((gi, fi));
            }
            r += 1;
        }
    }
    None
}
pub fn dupes_toggle(row: usize) {
    if let Some((g, f)) = dup_at(row) {
        {
            let mut ex = ctx().extra.borrow_mut();
            let item = &mut ex.dup_groups[g].1[f];
            item.1 = !item.1;
        }
        sync_dupes();
    }
}
pub fn dupes_reveal(row: usize) {
    if let Some((g, f)) = dup_at(row) {
        let p = ctx().extra.borrow().dup_groups[g].1[f].0.clone();
        let _ = fsops::reveal_item(&p);
    }
}
pub fn dupes_delete() {
    let (paths, size): (Vec<String>, u64) = {
        let ex = ctx().extra.borrow();
        let mut v = Vec::new();
        let mut size = 0;
        for (s, files) in &ex.dup_groups {
            let keep_one = files.iter().all(|f| f.1);
            for (i, (p, c)) in files.iter().enumerate() {
                if *c && !(keep_one && i == 0) {
                    v.push(p.clone());
                    size += s;
                }
            }
        }
        (v, size)
    };
    if paths.is_empty() {
        return;
    }
    let msg = trv("dupes.deleteMsg", &[("n", paths.len().to_string()), ("size", fmt::fmt_size(size, true))]);
    ask(&tr("dupes.deleteTitle"), &msg, "trash", "danger", vec![("cancel", tr("common.cancel"), "x", "text"), ("ok", tr("cmd.delete"), "trash", "danger")], None, Box::new(move |id, _| {
        if id != "ok" {
            return;
        }
        let paths2 = paths.clone();
        spawn(move || fsops::delete_items(&paths2, false), move |r| {
            match r {
                Ok(()) => {
                    let gone: HashSet<String> = paths.into_iter().collect();
                    {
                        let mut ex = ctx().extra.borrow_mut();
                        for g in ex.dup_groups.iter_mut() {
                            g.1.retain(|f| !gone.contains(&f.0));
                        }
                        ex.dup_groups.retain(|g| g.1.len() > 1);
                    }
                    toast("success", &tr("msg.deleted"));
                    refresh_all();
                }
                Err(e) => toast_err(&e),
            }
            set_modal("dupes");
            sync_dupes();
        });
    }));
}

/* ------------------------------------------------------------ usage map */

pub fn open_usage(path: Option<String>) {
    let p = ctx().st.borrow().active;
    let Some(dir) = path.or_else(|| current_dir(p)) else { return };
    {
        let mut ex = ctx().extra.borrow_mut();
        if ex.usage_stack.last() != Some(&dir) {
            ex.usage_stack.push(dir.clone());
        }
    }
    let s = ui().global::<State>();
    s.set_usage_title(ss(&dir));
    s.set_usage_busy(true);
    s.set_usage_rows(model(vec![]));
    s.set_modal(ss("usage"));
    spawn(move || tools::folder_sizes(&dir), |res| {
        let s = ui().global::<State>();
        s.set_usage_busy(false);
        let dark = ctx().st.borrow().dark;
        if let Ok(items) = res {
            let total: u64 = items.iter().map(|i| i.size).sum();
            s.set_usage_total(ss(fmt::fmt_size(total, true)));
            let rows = items.into_iter().take(200).map(|i| UsageRow {
                pct: if total > 0 { i.size as f32 / total as f32 } else { 0.0 },
                color: cat_color(cat_of(&i.name, i.is_dir), dark),
                name: ss(&i.name),
                size: ss(fmt::fmt_size(i.size, true)),
                path: ss(&i.path),
                is_dir: i.is_dir,
            }).collect();
            s.set_usage_rows(model(rows));
        }
    });
}
pub fn usage_up() {
    let cur = {
        let mut ex = ctx().extra.borrow_mut();
        ex.usage_stack.pop();
        ex.usage_stack.pop()
    };
    if let Some(d) = cur {
        open_usage(Some(d));
    } else {
        let last = ctx().extra.borrow().usage_stack.last().cloned();
        let _ = last;
    }
}

/* ------------------------------------------------------------ settings */

pub fn sync_settings() {
    let c = ctx();
    let u = ui();
    let s = u.global::<State>();
    let st = c.st.borrow();
    let cfg = &st.s;
    let t = &st.tr;
    s.set_s_theme(ss(&cfg.theme));
    s.set_s_lang(ss(&cfg.lang));
    s.set_s_seed(ss(&cfg.seed));
    s.set_s_custom_hex(ss(if cfg.seed == "auto" { "#0078D4" } else { cfg.seed.as_str() }));
    s.set_s_font(ss(&cfg.font));
    s.set_s_ui_font(cfg.ui_font as i32);
    s.set_s_list_font(cfg.list_font as i32);
    s.set_s_density(ss(&cfg.density));
    s.set_s_start_tab(ss(&cfg.start_tab));
    s.set_s_start_path(ss(&cfg.start_path));
    s.set_s_restore_tabs(cfg.restore_tabs);
    s.set_s_tray(cfg.tray);
    s.set_s_global_shortcut(cfg.global_shortcut);
    s.set_s_window_mode(ss(&cfg.window_mode));
    s.set_s_confirm_delete(cfg.confirm_delete);
    s.set_s_view(ss(&cfg.view));
    s.set_s_show_ext(cfg.show_ext);
    s.set_s_show_hidden(cfg.show_hidden);
    s.set_s_remember_layouts(cfg.remember_layouts);
    s.set_s_folder_sizes(cfg.folder_sizes);
    s.set_s_auto_expand_tree(cfg.auto_expand_tree);
    s.set_s_auto_fit_cols(cfg.auto_fit_cols);
    s.set_s_date_fmt(ss(&cfg.date_fmt));
    s.set_s_date_custom(ss(&cfg.date_custom));
    s.set_s_time_fmt(ss(&cfg.time_fmt));
    s.set_s_seconds(cfg.show_seconds);
    s.set_show_checks(cfg.show_checks);
    s.set_thumbs(cfg.thumbnails);
    s.set_sidebar_w(cfg.sidebar_w);
    s.set_col_modified(cfg.col_on("modified"));
    s.set_col_created(cfg.col_on("created"));
    s.set_col_type(cfg.col_on("type"));
    s.set_col_size(cfg.col_on("size"));
    for (k, setter) in [("modified", 0), ("created", 1), ("type", 2), ("size", 3)] {
        let w = cfg.col_w.get(k).copied().unwrap_or(150.0);
        match setter { 0 => s.set_col_modified_w(w), 1 => s.set_col_created_w(w), 2 => s.set_col_type_w(w), _ => s.set_col_size_w(w) }
    }
    s.set_s_date_sample(ss(fmt::fmt_date(Some(fmt::now_ms()), cfg)));
    let fonts = ["system", "Segoe UI", "Segoe UI Variable", "Arial", "Calibri", "Consolas", "Cascadia Code", "Tahoma", "Verdana", "Times New Roman"];
    s.set_fonts(model(fonts.iter().map(|f| NamedValue { id: ss(f), label: ss(if *f == "system" { t.t("settings.fontSystem") } else { f.to_string() }) }).collect()));
    s.set_start_options(model(vec![
        NamedValue { id: ss("home"), label: ss(t.t("place.home")) },
        NamedValue { id: ss("thispc"), label: ss(t.t("place.thispc")) },
        NamedValue { id: ss("downloads"), label: ss(t.t("place.downloads")) },
        NamedValue { id: ss("custom"), label: ss(t.t("start.custom")) },
    ]));
    let sample = |pat: &str| fmt::format_pattern(fmt::now_ms(), pat, &cfg.lang);
    s.set_date_formats(model(vec![
        NamedValue { id: ss("auto"), label: ss(t.t("date.auto")) },
        NamedValue { id: ss("dd/MM/yyyy"), label: ss(sample("dd/MM/yyyy")) },
        NamedValue { id: ss("MM/dd/yyyy"), label: ss(sample("MM/dd/yyyy")) },
        NamedValue { id: ss("yyyy-MM-dd"), label: ss(sample("yyyy-MM-dd")) },
        NamedValue { id: ss("d MMM yyyy"), label: ss(sample("d MMM yyyy")) },
        NamedValue { id: ss("custom"), label: ss(t.t("date.custom")) },
    ]));
    let pal: Vec<SwatchItem> = ["0078D4", "0063B1", "8E8CD8", "6B69D6", "8764B8", "744DA9", "B146C2", "C239B3", "E3008C", "EA005E", "E74856", "D13438", "F7630C", "FF8C00", "FFB900", "498205", "107C10", "00B294", "038387", "00B7C3", "7A7574", "515C6B"].iter().map(|h| SwatchItem { hex: parse_color(h).unwrap(), name: ss(h) }).collect();
    s.set_palette(model(pal));
    s.set_column_list(model(["modified", "created", "type", "size"].iter().map(|c| ColInfo { id: ss(c), label: ss(t.t(&format!("col.{c}"))), on: cfg.col_on(c) }).collect()));
    let groups = [("file", "menu.file"), ("folder", "menu.folder"), ("bg", "menu.bg")];
    let mut toggles = Vec::new();
    for (g, gk) in groups {
        for (id, lk) in crate::menus::TOGGLEABLE.iter().filter(|x| x.0 == g).map(|x| (x.1, x.2)) {
            toggles.push(MenuToggle { id: ss(id), label: ss(t.t(lk)), on: cfg.menu_on(id, true), group: ss(t.t(gk)) });
        }
    }
    s.set_menu_toggles(model(toggles));
    s.set_custom_cmds(model(cfg.custom_menu.iter().map(|c| crate::CustomCmd { id: ss(&c.id), label: ss(&c.label), program: ss(&c.program), args: ss(&c.args), scope: ss(&c.scope) }).collect()));
    s.set_random_styles(model(cfg.random_styles.iter().map(|r| NamedValue { id: ss(&r.pattern), label: ss(&r.label) }).collect()));
    s.set_s_cache_text(ss(format!("{} thumbnails in memory", st.thumbs.len())));
}

pub fn open_settings() {
    sync_settings();
    set_modal("settings");
}

pub fn apply_setting(key: &str, val: &str) {
    let on = val == "1";
    let c = ctx();
    let mut view_changed = false;
    let mut theme_changed = false;
    let mut chrome = false;
    {
        let mut guard = c.st.borrow_mut();
        let st = &mut *guard;
        let s = &mut st.s;
        match key {
            "theme" => { s.theme = val.into(); theme_changed = true; }
            "seed" => { if val == "auto" || parse_color(val).is_some() { s.seed = val.to_string(); theme_changed = true; } }
            "font" => { s.font = val.into(); theme_changed = true; }
            "uiFont" => { s.ui_font = val.parse().unwrap_or(14u32).clamp(11, 20); theme_changed = true; }
            "listFont" => { s.list_font = val.parse().unwrap_or(14u32).clamp(11, 22); theme_changed = true; }
            "density" => { s.density = val.into(); theme_changed = true; }
            "colorIcons" => { s.color_icons = on; chrome = true; }
            "lang" => { s.lang = val.into(); st.tr.lang = val.to_string(); }
            "startTab" => s.start_tab = val.into(),
            "startPath" => s.start_path = val.into(),
            "restoreTabs" => s.restore_tabs = on,
            "dualPane" => { s.dual_pane = on; chrome = true; }
            "tray" => { s.tray = on; }
            "globalShortcut" => { s.global_shortcut = on; }
            "confirmDelete" => s.confirm_delete = on,
            "windowMode" => s.window_mode = val.into(),
            "view" => { s.view = val.into(); view_changed = true; }
            "showExt" => { s.show_ext = on; view_changed = true; }
            "showHidden" => { s.show_hidden = on; view_changed = true; }
            "showChecks" => { s.show_checks = on; chrome = true; }
            "showNav" => { s.show_nav = on; chrome = true; }
            "showDetails" => { s.show_details = on; chrome = true; }
            "rememberLayouts" => { s.remember_layouts = on; view_changed = true; }
            "autoFitCols" => s.auto_fit_cols = on,
            "thumbnails" => { s.thumbnails = on; view_changed = true; }
            "folderSizes" => { s.folder_sizes = on; view_changed = true; }
            "dateFmt" => { s.date_fmt = val.into(); view_changed = true; }
            "dateCustom" => { s.date_custom = val.into(); view_changed = true; }
            "timeFmt" => { s.time_fmt = val.into(); view_changed = true; }
            "seconds" => { s.show_seconds = on; view_changed = true; }
            "sidebarW" => { s.sidebar_w = val.parse::<f32>().unwrap_or(240.0).clamp(180.0, 420.0); chrome = true; }
            "restoreQuick" => { s.unpinned.clear(); s.quick_order.clear(); chrome = true; }
            "winSize" => {
                if let Some((w, h)) = val.split_once('x') {
                    s.win_w = w.parse().unwrap_or(s.win_w);
                    s.win_h = h.parse().unwrap_or(s.win_h);
                }
            }
            k if k.starts_with("col:") => {
                let id = &k[4..];
                s.cols.retain(|c| c != id);
                if on {
                    s.cols.push(id.to_string());
                }
                let order = ["modified", "created", "type", "size"];
                s.cols.sort_by_key(|c| order.iter().position(|o| o == c).unwrap_or(9));
                chrome = true;
            }
            k if k.starts_with("menu:") => { s.menu.insert(k[5..].to_string(), on); }
            _ => {}
        }
    }
    if key == "winSize" {
        mark_dirty();
        return;
    }
    mark_dirty();
    if key == "lang" {
        crate::refresh_language();
    }
    if theme_changed || key == "lang" {
        crate::apply_theme();
    }
    if key == "tray" || key == "globalShortcut" {
        crate::update_tray();
    }
    if key == "dualPane" && on && c.st.borrow().panes[1].path.is_none() {
        navigate(1, HOME.to_string(), false);
    }
    if view_changed {
        for p in 0..2 {
            rebuild(p);
        }
    }
    if chrome || key == "lang" {
        sync_chrome();
        update_details();
    }
    sync_settings();
    if key.starts_with("col:") || key == "showChecks" || key == "sidebarW" {
        // plain property refresh handled by sync_settings
    }
}

pub fn custom_add(label: &str, program: &str, args: &str, scope: &str) {
    if label.trim().is_empty() || program.trim().is_empty() {
        return;
    }
    ctx().st.borrow_mut().s.custom_menu.push(CustomCmd { id: format!("c{}", fmt::now_ms()), label: label.into(), program: program.into(), args: args.into(), scope: scope.into() });
    mark_dirty();
    sync_settings();
}
pub fn custom_remove(id: &str) {
    ctx().st.borrow_mut().s.custom_menu.retain(|c| c.id != id);
    mark_dirty();
    sync_settings();
}
pub fn random_add(label: &str, pattern: &str) {
    if label.trim().is_empty() || pattern.trim().is_empty() {
        return;
    }
    ctx().st.borrow_mut().s.random_styles.push(RStyle { id: format!("r{}", fmt::now_ms()), label: label.into(), pattern: pattern.into() });
    mark_dirty();
    sync_settings();
}
pub fn random_remove(pattern: &str) {
    ctx().st.borrow_mut().s.random_styles.retain(|r| r.pattern != pattern);
    mark_dirty();
    sync_settings();
}
pub fn menu_reset() {
    ctx().st.borrow_mut().s.menu.clear();
    mark_dirty();
    sync_settings();
}
pub fn reset_settings() {
    ask(&tr("settings.resetBtn"), &tr("settings.d.reset"), "alert", "danger", vec![("cancel", tr("common.cancel"), "x", "text"), ("ok", tr("settings.resetBtn"), "undo", "danger")], None, Box::new(|id, _| {
        if id != "ok" {
            return;
        }
        {
            let mut st = ctx().st.borrow_mut();
            let keep_lang = st.s.lang.clone();
            st.s = crate::settings::Settings::default();
            st.s.lang = keep_lang;
        }
        mark_dirty();
        crate::apply_theme();
        for p in 0..2 {
            rebuild(p);
        }
        sync_chrome();
        sync_settings();
        toast("success", &tr("msg.resetDone"));
    }));
}
pub fn clear_cache() {
    let n = ctx().st.borrow().thumbs.len();
    {
        let mut st = ctx().st.borrow_mut();
        st.thumbs.clear();
        st.pending.borrow_mut().clear();
    }
    reset_models(0);
    reset_models(1);
    toast("success", &trv("msg.cacheCleared", &[("size", format!("{n}"))]));
    sync_settings();
}

pub fn tag_rename(id: &str, name: &str) {
    ctx().st.borrow_mut().s.tag_names.insert(id.to_string(), name.to_string());
    mark_dirty();
    sync_chrome();
}

#[allow(dead_code)]
fn _unused(_: SharedString, _: &dyn Fn() -> Backend) {}
