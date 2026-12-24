use std::{fs, path::PathBuf};

#[derive(Clone, Copy)]
pub struct Prefs { pub restore: bool, pub autosave: bool, pub fmt: bool, pub dark: Option<bool> }

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("fluent-data").join("prefs.json"))
}
pub fn load_prefs() -> (Prefs, Vec<PathBuf>) {
    let v: serde_json::Value = file().and_then(|f| fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let p = Prefs {
        restore: v["restore"].as_bool().unwrap_or(true),
        autosave: v["autosave"].as_bool().unwrap_or(false),
        fmt: v["fmt"].as_bool().unwrap_or(false),
        dark: v["dark"].as_bool(),
    };
    let files = v["files"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(PathBuf::from)).collect();
    (p, files)
}
pub fn save_prefs(p: Prefs, files: &[PathBuf]) {
    let Some(f) = file() else { return };
    let v = serde_json::json!({"restore": p.restore, "autosave": p.autosave, "fmt": p.fmt, "dark": p.dark,
        "files": files.iter().map(|x| x.to_string_lossy()).collect::<Vec<_>>()});
    if let Some(dir) = f.parent() { let _ = fs::create_dir_all(dir); }
    let _ = fs::write(f, v.to_string());
}

fn cells(line: &str) -> Vec<String> {
    let s = line.trim().replace("\\|", "\u{1}");
    let s = s.strip_prefix('|').unwrap_or(&s);
    s.strip_suffix('|').unwrap_or(s).split('|').map(|c| c.trim().replace('\u{1}', "\\|")).collect()
}
fn flush(table: &mut Vec<String>, out: &mut Vec<String>) {
    if !(table.len() > 1 && table[1].chars().all(|c| "|-: \t".contains(c))) { return out.append(table); }
    let rows: Vec<Vec<String>> = table.drain(..).map(|l| cells(&l)).collect();
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width: Vec<usize> = (0..n).map(|c| rows.iter().enumerate().filter(|(i, _)| *i != 1)
        .filter_map(|(_, r)| r.get(c)).map(|v| v.chars().count()).fold(3, usize::max)).collect();
    for (i, r) in rows.iter().enumerate() {
        let line: Vec<String> = width.iter().enumerate().map(|(c, &w)| {
            let v = r.get(c).map_or("", String::as_str);
            if i != 1 { return format!("{v:<w$}"); }
            let (a, b) = (if v.starts_with(':') { ":" } else { "" }, if v.ends_with(':') { ":" } else { "" });
            format!("{a}{}{b}", "-".repeat(w - a.len() - b.len()))
        }).collect();
        out.push(format!("| {} |", line.join(" | ")));
    }
}
pub fn markdown(text: &str) -> String {
    let (mut out, mut table, mut fence) = (Vec::<String>::new(), Vec::<String>::new(), String::new());
    for raw in text.lines() {
        let t = raw.trim_start();
        let mark: String = t.chars().take_while(|&c| c == '`' || c == '~').collect();
        if !fence.is_empty() {
            out.push(raw.into());
            if mark.starts_with(&fence) { fence.clear(); }
            continue;
        }
        if t.starts_with('|') && raw.len() - t.len() < 4 { table.push(t.into()); continue; }
        flush(&mut table, &mut out);
        if mark.len() >= 3 { fence = mark; out.push(raw.into()); continue; }
        let mut line = raw.trim_end().to_string();
        let n = line.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&n) && line[n..].starts_with([' ', '\t']) {
            line = format!("{} {}", &line[..n], line[n..].trim_start());
        } else if let Some(rest) = line.strip_prefix("* ").or_else(|| line.strip_prefix("+ ")).filter(|r| !r.starts_with(['*', '+', ' '])) {
            line = format!("- {rest}");
        }
        if raw.ends_with("  ") && !line.is_empty() { line.push_str("  "); }
        if !line.is_empty() || out.last().is_some_and(|l| !l.is_empty()) { out.push(line); }
    }
    flush(&mut table, &mut out);
    format!("{}\n", out.join("\n").trim_end_matches('\n'))
}
