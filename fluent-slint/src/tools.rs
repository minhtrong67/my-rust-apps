//! Background tools: recursive search, duplicate finder, folder sizes, file watcher.
use crate::fsops::{make_entry, Entry, CANCEL};
use regex::RegexBuilder;
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs,
    hash::Hasher,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

pub static SEARCH_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default, Clone)]
pub struct SearchOpts {
    pub id: u64,
    pub regex: bool,
    pub exts: Vec<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub after: Option<i64>,
    pub before: Option<i64>,
}

/// Recursive name search; a newer search (higher id) cancels the older one.
pub fn search_dir(root: &str, query: &str, limit: usize, o: &SearchOpts) -> Result<Vec<Entry>, String> {
    SEARCH_SEQ.store(o.id, Ordering::SeqCst);
    let re = if o.regex && !query.is_empty() { Some(RegexBuilder::new(query).case_insensitive(true).build().map_err(|_| "bad-regex".to_string())?) } else { None };
    let needle = query.to_lowercase();
    let file_filters = !o.exts.is_empty() || o.min_size.is_some() || o.max_size.is_some();
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::from(root)];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for item in rd.flatten() {
            visited += 1;
            if visited % 512 == 0 && SEARCH_SEQ.load(Ordering::Relaxed) != o.id {
                return Err("cancelled".into());
            }
            if visited > 400_000 || out.len() >= limit {
                return Ok(out);
            }
            let Ok(md) = item.metadata() else { continue };
            let p = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            let hit = match &re {
                Some(r) => r.is_match(&name),
                None => needle.is_empty() || name.to_lowercase().contains(&needle),
            };
            if hit {
                let mf = fs::metadata(&p).unwrap_or_else(|_| md.clone());
                let is_dir = mf.is_dir();
                let mut ok = !(is_dir && file_filters);
                if ok && !is_dir {
                    if !o.exts.is_empty() {
                        let ext = Path::new(&name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        ok = o.exts.iter().any(|e| *e == ext);
                    }
                    let len = mf.len();
                    ok = ok && o.min_size.map_or(true, |m| len >= m) && o.max_size.map_or(true, |m| len <= m);
                }
                if ok && (o.after.is_some() || o.before.is_some()) {
                    let m = mf.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                    ok = o.after.map_or(true, |a| m >= a) && o.before.map_or(true, |b| m <= b);
                }
                if ok {
                    out.push(make_entry(&p, &mf));
                }
            }
            if md.is_dir() && !md.file_type().is_symlink() {
                stack.push(p);
            }
        }
    }
    Ok(out)
}

/* ------------------------------------------------------------ duplicates */

pub struct DupGroup {
    pub size: u64,
    pub paths: Vec<String>,
}

fn hash_file(p: &Path, limit: Option<u64>) -> Option<u64> {
    let mut f = fs::File::open(p).ok()?;
    let mut h = DefaultHasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut left = limit.unwrap_or(u64::MAX);
    while left > 0 {
        if CANCEL.load(Ordering::Relaxed) {
            return None;
        }
        let want = buf.len().min(left.min(usize::MAX as u64) as usize);
        let n = f.read(&mut buf[..want]).ok()?;
        if n == 0 {
            break;
        }
        h.write(&buf[..n]);
        left -= n as u64;
    }
    Some(h.finish())
}

/// same size -> same first 64 KB -> same full hash
pub fn find_duplicates(root: &str, min_size: u64, progress: &mut dyn FnMut(&str, u64, u64)) -> Result<Vec<DupGroup>, String> {
    CANCEL.store(false, Ordering::SeqCst);
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut stack = vec![PathBuf::from(root)];
    let mut seen = 0u64;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for item in rd.flatten() {
            if CANCEL.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let Ok(ft) = item.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(item.path());
            } else if let Ok(md) = item.metadata() {
                if md.len() >= min_size.max(1) {
                    by_size.entry(md.len()).or_default().push(item.path());
                    seen += 1;
                    if seen % 400 == 0 {
                        progress("scan", seen, 0);
                    }
                }
            }
        }
    }
    let cands: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    let total: u64 = cands.iter().map(|(_, v)| v.len() as u64).sum();
    let (mut done, mut groups) = (0u64, Vec::new());
    for (size, files) in cands {
        let mut partial: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        for p in files {
            if CANCEL.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            done += 1;
            if done % 8 == 0 {
                progress("hash", done, total);
            }
            if let Some(h) = hash_file(&p, Some(64 * 1024)) {
                partial.entry(h).or_default().push(p);
            }
        }
        for (_, same) in partial.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut full: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for p in same {
                let h = if size <= 64 * 1024 { Some(0) } else { hash_file(&p, None) };
                if let Some(h) = h {
                    full.entry(h).or_default().push(p);
                }
            }
            for (_, g) in full.into_iter().filter(|(_, v)| v.len() > 1) {
                let mut paths: Vec<String> = g.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                paths.sort();
                groups.push(DupGroup { size, paths });
            }
        }
    }
    if CANCEL.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    groups.sort_by(|a, b| (b.size * b.paths.len() as u64).cmp(&(a.size * a.paths.len() as u64)));
    Ok(groups)
}

/* ------------------------------------------------------------ sizes */

pub struct SizeItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

fn plain_size(p: &Path) -> u64 {
    let Ok(md) = fs::symlink_metadata(p) else { return 0 };
    if md.file_type().is_symlink() {
        return 0;
    }
    if md.is_dir() {
        fs::read_dir(p).map(|rd| rd.flatten().map(|e| plain_size(&e.path())).sum()).unwrap_or(0)
    } else {
        md.len()
    }
}

/// Size of every child of `path` (folders measured recursively, 6 threads).
pub fn folder_sizes(path: &str) -> Result<Vec<SizeItem>, String> {
    let rd = fs::read_dir(path).map_err(|e| e.to_string())?;
    let items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(p) = items.get(i) else { break };
                let is_dir = fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false);
                let it = SizeItem { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: p.to_string_lossy().into_owned(), is_dir, size: plain_size(p) };
                if let Ok(mut r) = results.lock() {
                    r.push(it);
                }
            });
        }
    });
    let mut out = results.into_inner().unwrap_or_default();
    out.sort_by(|a, b| b.size.cmp(&a.size));
    Ok(out)
}

static SIZE_TOKEN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

fn walk_size(root: &Path, slot: usize, token: u64, deadline: Instant) -> (u64, bool) {
    let (mut total, mut n) = (0u64, 0u32);
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            n += 1;
            if n % 256 == 0 && (SIZE_TOKEN[slot].load(Ordering::Relaxed) != token || Instant::now() > deadline) {
                return (total, true);
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    (total, false)
}

/// Measures folders for the Size column; `emit(path, size, partial)` is called as each finishes.
/// A newer token cancels the older run.
pub fn dir_sizes(paths: Vec<String>, slot: usize, token: u64, emit: Arc<dyn Fn(String, u64, bool) + Send + Sync>) {
    SIZE_TOKEN[slot].store(token, Ordering::Relaxed);
    std::thread::spawn(move || {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| loop {
                    if SIZE_TOKEN[slot].load(Ordering::Relaxed) != token {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(p) = paths.get(i) else { break };
                    let (size, partial) = walk_size(Path::new(p), slot, token, Instant::now() + Duration::from_secs(8));
                    if SIZE_TOKEN[slot].load(Ordering::Relaxed) == token {
                        emit(p.clone(), size, partial);
                    }
                });
            }
        });
    });
}

/* ------------------------------------------------------------ watcher */

pub struct Watch {
    _w: notify::RecommendedWatcher,
    alive: Arc<AtomicBool>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
    }
}

/// Watches one folder (non recursive); `on_change` is called (debounced, 250 ms) from a helper thread.
pub fn watch_dir(path: &str, on_change: Arc<dyn Fn() + Send + Sync>) -> Option<Watch> {
    use notify::{RecursiveMode, Watcher};
    if path.is_empty() || !Path::new(path).is_dir() {
        return None;
    }
    let dirty = Arc::new(AtomicBool::new(false));
    let alive = Arc::new(AtomicBool::new(true));
    let flag = dirty.clone();
    let mut w = notify::recommended_watcher(move |r: notify::Result<notify::Event>| {
        if r.is_ok() {
            flag.store(true, Ordering::Relaxed);
        }
    })
    .ok()?;
    w.watch(Path::new(path), RecursiveMode::NonRecursive).ok()?;
    let a2 = alive.clone();
    std::thread::spawn(move || {
        while a2.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            if dirty.swap(false, Ordering::Relaxed) {
                on_change();
            }
        }
    });
    Some(Watch { _w: w, alive })
}
