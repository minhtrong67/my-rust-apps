// Quản lý service qua sc.exe (Start/Stop cần quyền Admin)
fn sc(args: &[&str]) -> Option<std::process::Output> {
    let mut c = std::process::Command::new("sc.exe");
    c.args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // không hiện console
    c.output().ok()
}

pub fn list() -> Vec<Vec<String>> {
    let Some(out) = sc(&["query", "state=", "all"]) else { return Vec::new() };
    let mut rows: Vec<Vec<String>> = Vec::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "SERVICE_NAME" => rows.push(vec![v, String::new(), String::new()]),
            "DISPLAY_NAME" => if let Some(r) = rows.last_mut() { r[2] = v },
            "STATE" => if let Some(r) = rows.last_mut() {
                r[1] = v.split_whitespace().nth(1).unwrap_or("").to_string()
            },
            _ => {}
        }
    }
    rows
}

pub fn control(verb: &str, name: &str) -> String {
    match sc(&[verb, name]) {
        Some(o) if o.status.success() => format!("Đã gửi lệnh {verb} tới {name}"),
        _ => format!("Không thể {verb} {name} (chạy app bằng quyền Admin)"),
    }
}
