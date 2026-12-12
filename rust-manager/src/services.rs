// Quản lý service qua sc.exe (Start/Stop cần quyền Admin)
fn sc(args: &[&str]) -> Option<std::process::Output> {
    let mut c = std::process::Command::new("sc.exe");
    c.args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // không hiện console
    c.output().ok()
}

/// Mỗi dòng: [tên, PID, mô tả, trạng thái]
pub fn list() -> Vec<Vec<String>> {
    let Some(out) = sc(&["queryex", "type=", "service", "state=", "all"]) else { return Vec::new() };
    let mut rows: Vec<Vec<String>> = Vec::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "SERVICE_NAME" => rows.push(vec![v, String::new(), String::new(), String::new()]),
            "DISPLAY_NAME" => if let Some(r) = rows.last_mut() { r[2] = v },
            "PID" => if let Some(r) = rows.last_mut() { r[1] = if v == "0" { String::new() } else { v } },
            "STATE" => if let Some(r) = rows.last_mut() {
                r[3] = v.split_whitespace().nth(1).unwrap_or("").to_string()
            },
            _ => {}
        }
    }
    rows
}

pub fn control(verb: &str, name: &str) -> bool {
    sc(&[verb, name]).is_some_and(|o| o.status.success())
}

/// Dừng, chờ tối đa ~3 giây rồi khởi động lại
pub fn restart(name: &str) -> bool {
    if !control("stop", name) { return false; }
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if sc(&["query", name]).is_some_and(|o| String::from_utf8_lossy(&o.stdout).contains("STOPPED")) { break; }
    }
    control("start", name)
}
