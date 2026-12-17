use rayon::prelude::*;
use crate::mft::{self, Node, ROOT};
use std::path::PathBuf;
use walkdir::WalkDir;

const NONE: u32 = u32::MAX;

struct Entry { parent: u32, name: u32, low: u32, len: u16, low_len: u16, dir: bool }

/// Tên tệp nằm liền trong 2 chuỗi lớn, đường dẫn dựng lại từ cha: rất ít cấp phát.
#[derive(Default)]
pub struct Index { names: String, lows: String, entries: Vec<Entry> }

/// Chữ thường + bỏ dấu tiếng Việt.
pub fn fold(s: &str, out: &mut String) {
    const MAP: [(char, &str); 7] = [
        ('a', "àáảãạăằắẳẵặâầấẩẫậ"), ('e', "èéẻẽẹêềếểễệ"), ('i', "ìíỉĩị"),
        ('o', "òóỏõọôồốổỗộơờớởỡợ"), ('u', "ùúủũụưừứửữự"), ('y', "ỳýỷỹỵ"), ('d', "đ"),
    ];
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_ascii() { out.push(c); continue; }
        out.push(MAP.iter().find(|(_, v)| v.contains(c)).map_or(c, |m| m.0));
    }
}

impl Index {
    pub fn len(&self) -> usize { self.entries.len() }

    fn push(&mut self, parent: u32, name: &str, dir: bool) -> u32 {
        let (at, low) = (self.names.len(), self.lows.len());
        self.names.push_str(name);
        fold(name, &mut self.lows);
        self.entries.push(Entry {
            parent, name: at as u32, low: low as u32,
            len: (self.names.len() - at) as u16, low_len: (self.lows.len() - low) as u16, dir,
        });
        self.entries.len() as u32 - 1
    }

    fn add_mft(&mut self, drive: char, (nodes, names): (Vec<Node>, String), excludes: &[String], hidden: bool) {
        let name_of = |n: &Node| &names[n.off as usize..][..n.len as usize];
        let mut by_frn = vec![NONE; nodes.iter().map(|n| n.frn as usize + 1).max().unwrap_or(0)];
        for (i, n) in nodes.iter().enumerate() { by_frn[n.frn as usize] = i as u32; }
        let skip: Vec<bool> = nodes.iter().map(|n| {
            (!hidden && (name_of(n).starts_with('.') || n.attrs & 2 != 0))
                || excludes.iter().any(|x| x.eq_ignore_ascii_case(name_of(n)))
        }).collect();
        let root = self.push(NONE, &format!("{drive}:"), true);
        // 0 = chưa xét, NONE = bị loại; còn lại là id + 1.
        let mut ids = vec![0u32; nodes.len()];
        let mut chain = Vec::new();
        for start in 0..nodes.len() {
            let mut cur = start;
            let mut parent = loop {
                if ids[cur] != 0 { break if ids[cur] == NONE { NONE } else { ids[cur] - 1 }; }
                if skip[cur] || chain.len() > 200 { ids[cur] = NONE; break NONE; }
                chain.push(cur);
                if nodes[cur].parent == ROOT { break root; }
                match by_frn.get(nodes[cur].parent as usize) { Some(&p) if p != NONE => cur = p as usize, _ => break NONE }
            };
            while let Some(i) = chain.pop() {
                if parent != NONE { parent = self.push(parent, name_of(&nodes[i]), nodes[i].attrs & 0x10 != 0); }
                ids[i] = if parent == NONE { NONE } else { parent + 1 };
            }
        }
    }

    pub fn build(roots: &[String], excludes: &[String], hidden: bool) -> Self {
        let mut ix = Index::default();
        for root in roots {
            let b = root.as_bytes();
            if b.len() <= 3 && b.get(1) == Some(&b':') {
                let drive = b[0] as char;
                if let Some(scan) = mft::scan(drive) {
                    ix.add_mft(drive, scan, excludes, hidden);
                    continue;
                }
            }
            let mut stack: Vec<u32> = Vec::new();
            let walk = WalkDir::new(root).into_iter().filter_entry(|e| {
                if e.depth() == 0 { return true; }
                let n = e.file_name().to_string_lossy();
                (hidden || !n.starts_with('.')) && !excludes.iter().any(|x| x.eq_ignore_ascii_case(&n))
            });
            for e in walk.filter_map(Result::ok) {
                stack.truncate(e.depth());
                let name = if e.depth() == 0 { root.trim_end_matches('\\').into() } else { e.file_name().to_string_lossy() };
                let dir = e.file_type().is_dir();
                let id = ix.push(stack.last().copied().unwrap_or(NONE), &name, dir);
                if dir { stack.push(id); }
            }
        }
        ix.names.shrink_to_fit();
        ix.lows.shrink_to_fit();
        ix.entries.shrink_to_fit();
        ix
    }

    fn name(&self, e: &Entry) -> &str { &self.names[e.name as usize..][..e.len as usize] }

    /// Trả về (tên, đường dẫn đầy đủ, là thư mục).
    pub fn get(&self, i: u32) -> (String, PathBuf, bool) {
        let e = &self.entries[i as usize];
        let mut parts = vec![self.name(e)];
        let mut p = e.parent;
        while p != NONE {
            let d = &self.entries[p as usize];
            parts.push(self.name(d));
            p = d.parent;
        }
        parts.reverse();
        let mut path = parts.join("\\");
        if path.ends_with(':') { path.push('\\'); }
        (self.name(e).to_string(), path.into(), e.dir)
    }

    /// Tìm trong nội dung tệp văn bản nhỏ, giới hạn 400 ms.
    pub fn content(&self, needle: &str, max: usize) -> Vec<u32> {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(400);
        let needle = needle.to_lowercase();
        (0..self.entries.len() as u32).into_par_iter().filter(|&i| {
            let e = &self.entries[i as usize];
            let ext = self.name(e).rsplit('.').next().unwrap_or("");
            if e.dir || !["txt","md","rs","js","ts","json","toml","csv","py","cs","html","css"].contains(&ext) { return false; }
            if std::time::Instant::now() > end { return false; }
            let p = self.get(i).1;
            p.metadata().is_ok_and(|m| m.len() < 512_000)
                && std::fs::read_to_string(p).is_ok_and(|t| t.to_lowercase().contains(&needle))
        }).take_any(max).collect()
    }

    pub fn search(&self, query: &str, max: usize) -> Vec<u32> {
        let mut q = String::new();
        fold(query.trim(), &mut q);
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() { return Vec::new(); }
        let mut hits: Vec<(i32, u32)> = self.entries.par_iter().enumerate().filter_map(|(i, e)| {
            let n = &self.lows[e.low as usize..][..e.low_len as usize];
            let mut score = 0;
            for w in &words {
                score += match n.find(w) {
                    Some(0) if n.len() == w.len() => 1000,
                    Some(0) => 800,
                    Some(_) => 600,
                    None => {
                        let mut it = n.chars();
                        if !w.chars().all(|c| it.any(|x| x == c)) { return None; }
                        200
                    }
                };
            }
            if n.ends_with(".lnk") || n.ends_with(".exe") { score += 150; }
            if e.dir { score += 20; }
            Some((score - n.len().min(150) as i32, i as u32))
        }).collect();
        let order = |a: &(i32, u32), b: &(i32, u32)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
        if hits.len() > max {
            hits.select_nth_unstable_by(max, order);
            hits.truncate(max);
        }
        hits.sort_unstable_by(order);
        hits.into_iter().map(|h| h.1).collect()
    }
}
