#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub user: bool, // true = HKCU (bật/tắt được)
    pub publisher: String,
    pub folder: bool, // shortcut trong thư mục Startup
}

#[cfg(windows)]
mod imp {
    use super::Entry;
    use winreg::{enums::*, RegKey, RegValue};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    const FOLDER: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

    pub fn list() -> Vec<Entry> {
        let mut out = Vec::new();
        for (hive, user) in [(HKEY_CURRENT_USER, true), (HKEY_LOCAL_MACHINE, false)] {
            let root = RegKey::predef(hive);
            let Ok(run) = root.open_subkey(RUN) else { continue };
            let approved = root.open_subkey(APPROVED).ok();
            for (name, _) in run.enum_values().flatten() {
                // Byte đầu lẻ (03) = đã tắt, chẵn (02) = đang bật
                let enabled = approved
                    .as_ref()
                    .and_then(|k| k.get_raw_value(&name).ok())
                    .and_then(|v| v.bytes.first().copied())
                    .map_or(true, |b| b & 1 == 0);
                let command: String = run.get_value(&name).unwrap_or_default();
                let publisher = crate::winapi::file_info(&super::exe_of(&command), "CompanyName").unwrap_or_default();
                out.push(Entry { name, command, enabled, user, publisher, folder: false });
            }
        }
        let dir = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        let approved = RegKey::predef(HKEY_CURRENT_USER).open_subkey(FOLDER).ok();
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("desktop.ini") { continue; }
            let enabled = approved.as_ref()
                .and_then(|k| k.get_raw_value(&name).ok())
                .and_then(|v| v.bytes.first().copied())
                .map_or(true, |b| b & 1 == 0);
            let command = f.path().display().to_string();
            let publisher = crate::winapi::file_info(&super::exe_of(&command), "CompanyName").unwrap_or_default();
            out.push(Entry { name, command, enabled, user: true, publisher, folder: true });
        }
        out
    }

    pub fn set_enabled(name: &str, on: bool, folder: bool) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(if folder { FOLDER } else { APPROVED })?;
        let mut bytes = vec![0u8; 12];
        bytes[0] = if on { 2 } else { 3 };
        key.set_raw_value(name, &RegValue { bytes, vtype: REG_BINARY })
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn list() -> Vec<super::Entry> {
        Vec::new()
    }
    pub fn set_enabled(_: &str, _: bool, _: bool) -> std::io::Result<()> {
        Ok(())
    }
}

pub use imp::{list, set_enabled};

/// Tách đường dẫn exe từ lệnh khởi động
pub fn exe_of(command: &str) -> String {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default().to_string();
    }
    match c.to_ascii_lowercase().find(".exe") {
        Some(i) => c[..i + 4].to_string(),
        None => c.to_string(),
    }
}
