//! Size / date formatting (same patterns as the web version: yyyy MM dd HH hh mm ss a ...).
use crate::settings::Settings;
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

pub fn fmt_size(n: u64, precise: bool) -> String {
    if n < 1024 {
        return format!("{} B", n);
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (n as f64, 0usize);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 1 && !precise {
        return format!("{} KB", v.ceil() as u64);
    }
    if v >= 100.0 { format!("{:.0} {}", v, units[i]) } else { format!("{:.1} {}", v, units[i]) }
}

fn local(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

pub fn format_pattern(ms: i64, pattern: &str, lang: &str) -> String {
    let Some(d) = local(ms) else { return String::new() };
    let vi = lang == "vi";
    let h12 = if d.hour() % 12 == 0 { 12 } else { d.hour() % 12 };
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let run = |c: char, i: usize| chars[i..].iter().take_while(|x| **x == c).count();
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\'' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '\'' {
                    out.push(chars[j]);
                    j += 1;
                }
                i = j + 1;
            }
            'y' | 'M' | 'd' | 'H' | 'h' | 'm' | 's' | 'a' | 'A' => {
                let n = run(c, i);
                let s = match (c, n) {
                    ('y', 4..) => format!("{}", d.year()),
                    ('y', _) => format!("{:02}", d.year() % 100),
                    ('M', 4..) => if vi { format!("Tháng {}", d.month()) } else { MONTHS_EN[d.month0() as usize].to_string() },
                    ('M', 3) => if vi { format!("Th{}", d.month()) } else { MONTHS_EN[d.month0() as usize][..3].to_string() },
                    ('M', 2) => format!("{:02}", d.month()),
                    ('M', _) => format!("{}", d.month()),
                    ('d', 2..) => format!("{:02}", d.day()),
                    ('d', _) => format!("{}", d.day()),
                    ('H', 2..) => format!("{:02}", d.hour()),
                    ('H', _) => format!("{}", d.hour()),
                    ('h', 2..) => format!("{:02}", h12),
                    ('h', _) => format!("{}", h12),
                    ('m', 2..) => format!("{:02}", d.minute()),
                    ('m', _) => format!("{}", d.minute()),
                    ('s', 2..) => format!("{:02}", d.second()),
                    ('s', _) => format!("{}", d.second()),
                    _ => if d.hour() < 12 { if vi { "SA".into() } else { "AM".into() } } else if vi { "CH".into() } else { "PM".into() },
                };
                out.push_str(&s);
                i += n;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

pub fn fmt_date(ms: Option<i64>, s: &Settings) -> String {
    let Some(ms) = ms else { return String::new() };
    let lang = s.lang.as_str();
    let sec = s.show_seconds;
    if s.date_fmt == "custom" {
        return format_pattern(ms, if s.date_custom.is_empty() { "dd/MM/yyyy HH:mm" } else { &s.date_custom }, lang);
    }
    let time = match s.time_fmt.as_str() {
        "24" => Some(if sec { "HH:mm:ss" } else { "HH:mm" }),
        "12" => Some(if sec { "hh:mm:ss a" } else { "hh:mm a" }),
        _ => None,
    };
    if s.date_fmt == "auto" {
        let date = if lang == "vi" { "dd/MM/yyyy" } else { "MM/dd/yyyy" };
        let t = time.unwrap_or(if lang == "vi" { if sec { "HH:mm:ss" } else { "HH:mm" } } else if sec { "hh:mm:ss a" } else { "hh:mm a" });
        return format_pattern(ms, &format!("{} {}", date, t), lang);
    }
    let t = time.unwrap_or(if sec { "hh:mm:ss a" } else { "hh:mm a" });
    format_pattern(ms, &format!("{} {}", s.date_fmt, t), lang)
}

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

pub fn day_start(ms: i64) -> i64 {
    local(ms).and_then(|d| d.date_naive().and_hms_opt(0, 0, 0)).and_then(|n| Local.from_local_datetime(&n).single()).map(|d| d.timestamp_millis()).unwrap_or(ms)
}

/// Natural, case-insensitive comparison ("file2" < "file10").
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Equal,
            (None, _) => return Less,
            (_, None) => return Greater,
            (Some(x), Some(y)) => {
                if x.is_ascii_digit() && y.is_ascii_digit() {
                    let mut na = String::new();
                    while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                        na.push(c);
                        ai.next();
                    }
                    let mut nb = String::new();
                    while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                        nb.push(c);
                        bi.next();
                    }
                    let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                    let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                    if o != Equal {
                        return o;
                    }
                } else {
                    let (lx, ly) = (x.to_lowercase().next().unwrap_or(x), y.to_lowercase().next().unwrap_or(y));
                    if lx != ly {
                        return lx.cmp(&ly);
                    }
                    ai.next();
                    bi.next();
                }
            }
        }
    }
}
