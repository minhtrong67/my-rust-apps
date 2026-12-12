//! Thông tin hệ thống: ngôn ngữ và màu nhấn (Material You)

#[cfg(windows)]
pub fn is_vietnamese() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\International").ok()
        .and_then(|k| k.get_value::<String, _>("LocaleName").ok())
        .is_some_and(|n| n.to_lowercase().starts_with("vi"))
}
#[cfg(not(windows))]
pub fn is_vietnamese() -> bool { std::env::var("LANG").is_ok_and(|l| l.starts_with("vi")) }

/// Màu nhấn của Windows (ABGR trong Registry)
#[cfg(windows)]
pub fn accent() -> Option<[u8; 3]> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let v: u32 = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\DWM").ok()?
        .get_value("AccentColor").ok()?;
    Some([v as u8, (v >> 8) as u8, (v >> 16) as u8])
}
#[cfg(not(windows))]
pub fn accent() -> Option<[u8; 3]> { None }

/// Từ một màu nguồn, tạo màu chính cho nền sáng và nền tối theo tông M3
pub fn tones(c: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    let s = (d / (1.0 - (max + min - 1.0).abs()).max(1e-4)).clamp(0.35, 0.85);
    let rgb = |l: f32| {
        let k = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = k * (1.0 - (h % 2.0 - 1.0).abs());
        let m = l - k / 2.0;
        let (r, g, b) = match h as u32 { 0 => (k, x, 0.0), 1 => (x, k, 0.0), 2 => (0.0, k, x), 3 => (0.0, x, k), 4 => (x, 0.0, k), _ => (k, 0.0, x) };
        [r, g, b].map(|v| ((v + m) * 255.0).round() as u8)
    };
    (rgb(0.38), rgb(0.80))
}

/// Chạy một lệnh như hộp thoại "Run new task"
pub fn run(cmd: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").raw_arg(format!("start \"\" {cmd}")).creation_flags(0x0800_0000);
        c.spawn().is_ok()
    }
    #[cfg(not(windows))]
    { std::process::Command::new("sh").args(["-c", cmd]).spawn().is_ok() }
}
