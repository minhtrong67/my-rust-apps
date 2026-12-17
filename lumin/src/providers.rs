use crate::{config::Config, index::{fold, Index}};
use std::collections::VecDeque;

#[derive(Clone)]
pub enum Action { Open(String), Copy(String), Run(&'static str, &'static str, bool), Shell(bool, String) }
pub struct Hit { pub tag: &'static str, pub name: String, pub sub: String, pub act: Action }

fn hit(tag: &'static str, name: impl Into<String>, sub: impl Into<String>, act: Action) -> Hit {
    Hit { tag, name: name.into(), sub: sub.into(), act }
}
fn folded(s: &str) -> String { let mut o = String::new(); fold(s, &mut o); o }

const SYSTEM: [(&str, &str, &str, bool); 5] = [
    ("Shutdown - Tắt máy", "shutdown", "/s /t 0", true),
    ("Restart - Khởi động lại", "shutdown", "/r /t 0", true),
    ("Sign out - Đăng xuất", "shutdown", "/l", true),
    ("Sleep - Ngủ", "rundll32", "powrprof.dll,SetSuspendState 0,1,0", false),
    ("Lock - Khóa máy", "rundll32", "user32.dll,LockWorkStation", false),
];
const SETTINGS: [(&str, &str); 12] = [
    ("Display - Màn hình", "ms-settings:display"), ("Sound - Âm thanh", "ms-settings:sound"),
    ("Bluetooth", "ms-settings:bluetooth"), ("Wi-Fi", "ms-settings:network-wifi"),
    ("Apps - Ứng dụng", "ms-settings:appsfeatures"), ("Windows Update", "ms-settings:windowsupdate"),
    ("Power - Nguồn, pin", "ms-settings:powersleep"), ("Storage - Lưu trữ", "ms-settings:storagesense"),
    ("Personalization - Hình nền", "ms-settings:personalization"), ("Control Panel", "control.exe"),
    ("Device Manager", "devmgmt.msc"), ("Programs and Features", "appwiz.cpl"),
];

/// Máy tính: + - * / % ^ và ngoặc.
fn calc(s: &str) -> Option<f64> {
    fn expr(c: &[u8], i: &mut usize, level: u8) -> Option<f64> {
        let mut v = match *c.get(*i)? {
            b'-' => { *i += 1; -expr(c, i, 3)? }
            b'(' => { *i += 1; let v = expr(c, i, 1)?; if c.get(*i) != Some(&b')') { return None; } *i += 1; v }
            _ => {
                let start = *i;
                while c.get(*i).is_some_and(|b| b.is_ascii_digit() || *b == b'.') { *i += 1; }
                std::str::from_utf8(&c[start..*i]).ok()?.parse().ok()?
            }
        };
        while let Some(&op) = c.get(*i) {
            let p = match op { b'+' | b'-' => 1, b'*' | b'/' | b'%' => 2, b'^' => 3, _ => break };
            if p < level { break; }
            *i += 1;
            let r = expr(c, i, if op == b'^' { p } else { p + 1 })?;
            v = match op { b'+' => v + r, b'-' => v - r, b'*' => v * r, b'/' => v / r, b'%' => v % r, _ => v.powf(r) };
        }
        Some(v)
    }
    if s.len() > 100 || !s.bytes().any(|b| b"+-*/%^".contains(&b)) { return None; }
    let c: Vec<u8> = s.bytes().filter(|b| *b != b' ').collect();
    let mut i = 0;
    let v = expr(&c, &mut i, 1)?;
    (i == c.len() && v.is_finite()).then_some(v)
}

fn web(name: &str, base: &str, q: &str) -> Hit {
    let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    hit("WEB", format!("{name}: {q}"), "Mở trong trình duyệt", Action::Open(format!("{base}{enc}")))
}

fn bookmarks(q: &str, out: &mut Vec<Hit>) {
    fn walk(v: &serde_json::Value, q: &str, out: &mut Vec<Hit>) {
        if let (Some(n), Some(u)) = (v["name"].as_str(), v["url"].as_str()) {
            if folded(n).contains(q) || u.to_lowercase().contains(q) { out.push(hit("BM", n, u, Action::Open(u.into()))); }
        }
        if let Some(o) = v.as_object() { o.values().for_each(|x| walk(x, q, out)); }
        if let Some(a) = v.as_array() { a.iter().for_each(|x| walk(x, q, out)); }
    }
    let base = dirs::data_local_dir().unwrap_or_default();
    for b in ["Google\\Chrome", "Microsoft\\Edge", "BraveSoftware\\Brave-Browser"] {
        let Ok(data) = std::fs::read(base.join(b).join("User Data\\Default\\Bookmarks")) else { continue };
        if let Ok(v) = serde_json::from_slice(&data) { walk(&v, q, out); }
    }
}

fn file_hit(ix: &Index, i: u32) -> Hit {
    let (name, path, dir) = ix.get(i);
    let p = path.display().to_string();
    let low = p.to_lowercase();
    let tag = if dir { "DIR" } else if low.ends_with(".lnk") || low.ends_with(".exe") { "APP" } else { "FILE" };
    let name = if low.ends_with(".lnk") { name[..name.len() - 4].trim_end_matches(" - Shortcut").to_string() } else { name };
    hit(tag, name, p.clone(), Action::Open(p))
}

pub fn query(input: &str, ix: &Index, cfg: &Config, clips: &VecDeque<String>) -> Vec<Hit> {
    let q = input.trim();
    let mut out = Vec::new();
    if q.is_empty() { return out; }
    let (key, rest) = q.split_once(' ').unwrap_or((q, ""));
    let rest = rest.trim();
    let max = cfg.max_results;
    match key {
        ">" => out.push(hit("CMD", rest, "Chạy bằng CMD", Action::Shell(false, rest.into()))),
        "ps" => out.push(hit("PS", rest, "Chạy bằng PowerShell", Action::Shell(true, rest.into()))),
        "g" => out.push(web("Google", "https://www.google.com/search?q=", rest)),
        "bing" => out.push(web("Bing", "https://www.bing.com/search?q=", rest)),
        "yt" => out.push(web("YouTube", "https://www.youtube.com/results?search_query=", rest)),
        "bm" => bookmarks(&folded(rest), &mut out),
        "cb" => for c in clips.iter().filter(|c| folded(c).contains(&folded(rest))) {
            out.push(hit("CLIP", c.lines().next().unwrap_or(""), "Enter để chép lại", Action::Copy(c.clone())));
        },
        "?" if rest.len() >= 3 => out.extend(ix.content(rest, max).into_iter().map(|i| file_hit(ix, i))),
        _ => {
            if let Some(v) = calc(q) { out.push(hit("=", v.to_string(), "Enter để chép kết quả", Action::Copy(v.to_string()))); }
            let f = folded(q);
            for (k, t) in cfg.shortcuts.split(';').filter_map(|s| s.split_once('=')) {
                if folded(k.trim()).starts_with(&f) { out.push(hit("LINK", k.trim(), t.trim(), Action::Open(t.trim().into()))); }
            }
            if f.len() >= 2 {
                for (n, exe, args, ask) in SYSTEM {
                    if folded(n).contains(&f) { out.push(hit("SYS", n, "Lệnh hệ thống", Action::Run(exe, args, ask))); }
                }
                for (n, t) in SETTINGS {
                    if folded(n).contains(&f) { out.push(hit("SET", n, t, Action::Open(t.into()))); }
                }
            }
            out.extend(ix.search(q, max).into_iter().map(|i| file_hit(ix, i)));
            out.push(web("Google", "https://www.google.com/search?q=", q));
        }
    }
    out.truncate(max + 1);
    out
}
