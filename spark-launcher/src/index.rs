use std::{env, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Arc, RwLock}, thread, sync::mpsc::{channel, Receiver, Sender}};
use eframe::egui;
use memchr::memmem::Finder;

const APP: u8 = 1;
const DIR: u8 = 2;
const LIMIT: usize = 800_000;
const SKIP: &[&str] = &["windows", "windows.old", "program files", "program files (x86)", "programdata", "appdata",
    "system volume information", "recovery", "perflogs", "msocache", "node_modules", "target", "dist", "build",
    "obj", "vendor", "__pycache__", "venv", "site-packages", "packages", "bower_components"];

// Tên nằm chung một chuỗi, đường dẫn thư mục chỉ lưu một lần: 12 byte mỗi mục
struct Entry { off: u32, parent: u32, len: u16, flags: u8 }
#[derive(Default)]
pub struct Store { text: String, dirs: Vec<Box<str>>, list: Vec<Entry> }
pub type Index = Arc<RwLock<Store>>;
pub struct Hit { pub name: String, pub path: String }

impl Store {
    fn name(&self, e: &Entry) -> &str { &self.text[e.off as usize..e.off as usize + e.len as usize] }
    fn merge(&mut self, o: Store) {
        if self.list.len() + o.list.len() > LIMIT { return; }
        let (t, d) = (self.text.len() as u32, self.dirs.len() as u32);
        self.text.push_str(&o.text);
        self.dirs.extend(o.dirs);
        self.list.extend(o.list.into_iter().map(|e| Entry { off: e.off + t, parent: e.parent + d, ..e }));
    }
    fn walk(&mut self, dir: &Path, app: bool, depth: u8) {
        let Ok(read) = fs::read_dir(dir) else { return };
        let parent = self.dirs.len() as u32;
        self.dirs.push(dir.to_string_lossy().into());
        for e in read.flatten() {
            if self.list.len() >= LIMIT { return; }
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = kind.is_dir();
            if !app && skip(&e, &name, is_dir) { continue; }
            if !app || (!is_dir && (name.ends_with(".lnk") || name.ends_with(".url"))) {
                let flags = if app { APP } else if is_dir { DIR } else { 0 };
                self.list.push(Entry { off: self.text.len() as u32, parent, len: name.len() as u16, flags });
                self.text.push_str(&name);
            }
            if is_dir && depth > 0 { self.walk(&e.path(), app, depth - 1); }
        }
    }
}

fn skip(e: &fs::DirEntry, name: &str, is_dir: bool) -> bool {
    name.starts_with(['.', '$']) || (is_dir && SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)))
        || e.metadata().is_ok_and(|m| m.file_attributes() & 0x6 != 0) || e.file_type().is_ok_and(|t| t.is_symlink())
}

pub fn rebuild(index: Index) {
    thread::spawn(move || {
        let mut apps = Store::default();
        for var in ["APPDATA", "ProgramData"] {
            let root = PathBuf::from(env::var_os(var).unwrap_or_default());
            apps.walk(&root.join(r"Microsoft\Windows\Start Menu\Programs"), true, 6);
        }
        *index.write().unwrap() = apps;
        for drive in [r"C:\", r"D:\"] {
            let Ok(top) = fs::read_dir(drive) else { continue };
            for e in top.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                if !is_dir || skip(&e, &name, true) { continue; }
                let mut part = Store::default();
                part.walk(&e.path(), false, 14);
                index.write().unwrap().merge(part);
            }
        }
        let mut s = index.write().unwrap();
        s.text.shrink_to_fit();
        s.list.shrink_to_fit();
        s.dirs.shrink_to_fit();
    });
}

// Ứng dụng hiện và so khớp theo tên không có đuôi .lnk/.url
fn shown<'a>(s: &'a Store, e: &Entry) -> &'a str {
    let name = s.name(e);
    if e.flags & APP != 0 { name.rsplit_once('.').map_or(name, |x| x.0) } else { name }
}

/// (từ khoá, tìm app, tìm file, chỉ thư mục, số kết quả)
pub type Query = (String, bool, bool, bool, usize);

/// Luồng tìm kiếm riêng để ô nhập không bao giờ bị khựng; chỉ chạy yêu cầu mới nhất
pub fn worker(index: Index, ctx: egui::Context) -> (Sender<(u64, Query)>, Receiver<(u64, Vec<Hit>)>) {
    let (ask, asked) = channel::<(u64, Query)>();
    let (answer, answers) = channel();
    thread::spawn(move || {
        while let Ok(mut request) = asked.recv() {
            while let Ok(newer) = asked.try_recv() { request = newer; }
            let (id, query) = request;
            let hits = search(&index.read().unwrap(), &query);
            if answer.send((id, hits)).is_err() { break; }
            ctx.request_repaint();
        }
    });
    (ask, answers)
}

fn scan(s: &Store, base: usize, part: &[Entry], query: &Query, finder: &Finder) -> Vec<(i32, u32)> {
    let (q, apps, files, dirs, _) = (query.0.as_str(), query.1, query.2, query.3, query.4);
    let mut low = String::new();
    let mut hits = Vec::new();
    for (n, e) in part.iter().enumerate() {
        let app = e.flags & APP != 0;
        if (app && (!apps || dirs)) || (!app && (!files || (dirs && e.flags & DIR == 0))) { continue; }
        let name = shown(s, e);
        low.clear();
        if name.is_ascii() { low.push_str(name); low.make_ascii_lowercase(); }
        else { low.extend(name.chars().flat_map(char::to_lowercase)); }
        let score = if let Some(i) = finder.find(low.as_bytes()) {
            if i == 0 { if low.len() == q.len() { 1000 } else { 800 } }
            else if matches!(low.as_bytes()[i - 1], b' ' | b'-' | b'_' | b'.') { 600 } else { 400 }
        } else {
            let mut chars = low.chars();
            if !app || !q.chars().all(|c| chars.any(|k| k == c)) { continue; }
            100
        };
        hits.push((score + if app { 250 } else { 0 } - low.len().min(90) as i32, (base + n) as u32));
    }
    best(&mut hits);
    hits
}

fn best(hits: &mut Vec<(i32, u32)>) {
    let order = |a: &(i32, u32), b: &(i32, u32)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
    if hits.len() > 64 { hits.select_nth_unstable_by(63, order); hits.truncate(64); }
    hits.sort_unstable_by(order);
}

fn search(s: &Store, query: &Query) -> Vec<Hit> {
    let finder = Finder::new(query.0.as_bytes());
    let cores = thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let size = s.list.len() / cores + 1;
    let mut hits: Vec<(i32, u32)> = thread::scope(|scope| {
        let jobs: Vec<_> = s.list.chunks(size).enumerate()
            .map(|(c, part)| { let finder = &finder; scope.spawn(move || scan(s, c * size, part, query, finder)) })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    best(&mut hits);
    let mut seen = std::collections::HashSet::new();
    hits.into_iter().map(|(_, n)| &s.list[n as usize])
        .filter(|e| e.flags & APP == 0 || seen.insert(shown(s, e).to_lowercase()))
        .take(query.4)
        .map(|e| Hit { name: shown(s, e).into(), path: format!("{}\\{}", s.dirs[e.parent as usize].trim_end_matches('\\'), s.name(e)) })
        .collect()
}
