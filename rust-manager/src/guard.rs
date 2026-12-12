// Bảo vệ tiến trình và service quan trọng của Windows

const CRITICAL: &[&str] = &[
    "system", "system idle process", "registry", "memory compression", "secure system",
    "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe",
    "lsaiso.exe", "svchost.exe", "fontdrvhost.exe", "dwm.exe", "sihost.exe", "msmpeng.exe",
    "nissrv.exe", "securityhealthservice.exe", "wudfhost.exe", "audiodg.exe",
];

const SERVICES: &[&str] = &[
    "rpcss", "rpceptmapper", "dcomlaunch", "lsm", "samss", "plugplay", "power", "profsvc",
    "eventlog", "windefend", "mpssvc", "bfe", "winmgmt", "schedule", "usermanager",
    "systemeventsbroker", "coremessagingregistrar", "brokerinfrastructure", "gpsvc", "cryptsvc",
];

/// Tiến trình thuộc Windows: chỉ được xem
pub fn is_windows(pid: u32, name: &str, exe: &str) -> bool {
    let exe = exe.to_lowercase();
    pid <= 4 || exe.is_empty() || exe.starts_with(r"c:\windows\")
        || CRITICAL.contains(&name.to_lowercase().as_str())
}

pub fn critical_service(name: &str) -> bool {
    SERVICES.contains(&name.to_lowercase().as_str())
}
