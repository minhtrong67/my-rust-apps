use crate::icons::{self, Icon};
use std::{ffi::c_void, path::PathBuf, io, os::windows::process::CommandExt, process::Command};
use winreg::{enums::*, RegKey};

const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
const PLACES: [(&str, &str, &str); 7] = [
    ("*", "Tệp", "Files"),
    ("AllFilesystemObjects", "Tệp & thư mục", "Files & folders"),
    ("Directory", "Thư mục", "Folders"),
    (r"Directory\Background", "Nền thư mục", "Folder background"),
    ("DesktopBackground", "Desktop", "Desktop"),
    ("Folder", "Mọi thư mục", "All folders"),
    ("Drive", "Ổ đĩa", "Drives"),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Verb, Handler, New }

#[derive(Clone)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    pub place: (&'static str, &'static str),
    pub enabled: bool,
    pub icon: Option<Icon>,
    pub admin: bool, // nằm trong HKLM
    path: String,    // Verb/New: đường dẫn khóa; Handler: CLSID
}

fn root(admin: bool) -> RegKey {
    RegKey::predef(if admin { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER })
}
fn text(k: &RegKey, name: &str) -> String { k.get_value(name).unwrap_or_default() }
fn hkcr(path: &str, value: &str) -> String {
    RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(path).map(|k| text(&k, value)).unwrap_or_default()
}
fn server(clsid: &str) -> Option<PathBuf> {
    ["InprocServer32", "LocalServer32"].iter()
        .find_map(|s| icons::exe_of(&hkcr(&format!(r"CLSID\{clsid}\{s}"), "")))
}
fn blocked(clsid: &str) -> bool {
    [false, true].iter().any(|&a| {
        root(a).open_subkey(BLOCKED).map_or(false, |k| k.get_raw_value(clsid).is_ok())
    })
}

const FILE_TYPES: (&str, &str) = ("Theo loại tệp", "File types");
// lệnh mở mặc định: tắt đi sẽ hỏng việc mở tệp
const DEFAULT_VERBS: [&str; 10] = ["open", "opennew", "opennewwindow", "opennewprocess", "explore", "print", "printto", "runas", "runasuser", "edit"];

fn targets(classes: &RegKey) -> Vec<(String, &'static str, &'static str)> {
    let mut out: Vec<_> = PLACES.iter().map(|p| (p.0.to_string(), p.1, p.2)).collect();
    let mut types: std::collections::BTreeSet<String> = ["exefile", "lnkfile", "LibraryFolder", r"LibraryFolder\background",
        r"SystemFileAssociations\image", r"SystemFileAssociations\video", r"SystemFileAssociations\audio", r"SystemFileAssociations\text"]
        .map(String::from).into();
    for ext in classes.enum_keys().flatten().filter(|e| e.starts_with('.')) {
        types.insert(format!(r"SystemFileAssociations\{ext}"));
        let id = hkcr(&ext, "");
        if !id.is_empty() { types.insert(id); }
    }
    out.extend(types.into_iter().map(|t| (t, FILE_TYPES.0, FILE_TYPES.1)));
    out
}

/// Ứng dụng dạng gói (menu mới của Windows 11) khai báo trong AppxManifest.xml.
fn packaged(out: &mut Vec<Item>) {
    const REPO: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let Ok(repo) = root(false).open_subkey(REPO) else { return };
    let mut seen = std::collections::HashSet::new();
    for package in repo.enum_keys().flatten() {
        if package.starts_with("Microsoft") || package.to_lowercase().starts_with("windows") { continue }
        let Ok(k) = repo.open_subkey(&package) else { continue };
        let dir = PathBuf::from(text(&k, "PackageRootFolder"));
        let Ok(xml) = std::fs::read_to_string(dir.join("AppxManifest.xml")) else { continue };
        if !xml.contains("fileExplorerContextMenus") { continue }
        let mut name = icons::indirect(&text(&k, "DisplayName"));
        if name.is_empty() { name = package.split('_').next().unwrap_or_default().to_string() }
        let icon = xml.split_once("<Logo>").and_then(|x| x.1.split_once("</Logo>")).and_then(|x| icons::from_image(&dir.join(x.0)));
        for verb in xml.split(":Verb ").skip(1) {
            let tag = verb.split('>').next().unwrap_or_default();
            let Some(id) = tag.split_once("Clsid=\"").and_then(|x| x.1.split('"').next()) else { continue };
            let id = format!("{{{}}}", id.trim_matches(['{', '}']).to_uppercase());
            if !seen.insert(id.clone()) { continue }
            out.push(Item {
                kind: Kind::Handler, name: name.clone(), place: ("Menu Windows 11", "Windows 11 menu"),
                admin: false, enabled: !blocked(&id), icon: icon.clone(), path: id,
            });
        }
    }
}

pub fn scan() -> Vec<Item> {
    let mut out = Vec::new();
    for admin in [false, true] {
        let Ok(classes) = root(admin).open_subkey(r"Software\Classes") else { continue };
        let full = |p: &str| format!(r"Software\Classes\{p}");
        let targets = targets(&classes);
        for (place, vi, en) in targets.iter().map(|t| (t.0.as_str(), t.1, t.2)) {
            if let Ok(shell) = classes.open_subkey(format!(r"{place}\shell")) {
                for verb in shell.enum_keys().flatten() {
                    let Ok(k) = shell.open_subkey(&verb) else { continue };
                    if vi == FILE_TYPES.0 && DEFAULT_VERBS.contains(&verb.to_lowercase().as_str()) { continue }
                    if k.get_raw_value("ProgrammaticAccessOnly").is_ok() { continue }
                    let mut name = icons::indirect(&text(&k, "MUIVerb"));
                    if name.is_empty() { name = icons::indirect(&text(&k, "")) }
                    if name.is_empty() { name = verb.clone() }
                    let sub = k.open_subkey("command").ok();
                    let cmd = sub.as_ref().map(|c| text(c, "")).unwrap_or_default();
                    let delegate = sub.as_ref().map(|c| text(c, "DelegateExecute")).unwrap_or_default();
                    let exe = icons::exe_of(&cmd)
                        .or_else(|| server(&delegate))
                        .or_else(|| server(&text(&k, "ExplorerCommandHandler")));
                    let cascade = k.get_raw_value("SubCommands").is_ok()
                        || k.get_raw_value("ExtendedSubCommandsKey").is_ok()
                        || k.open_subkey("shell").is_ok();
                    let spec = text(&k, "Icon");
                    // bỏ mục của Windows: chương trình nằm trong thư mục hệ thống
                    let keep = match &exe {
                        Some(e) => !icons::is_system(e),
                        None => cascade || icons::exe_of(&spec).map_or(false, |p| !icons::is_system(&p)),
                    };
                    if !keep { continue }
                    out.push(Item {
                        kind: Kind::Verb, name: name.replace('&', ""), place: (vi, en), admin,
                        enabled: k.get_raw_value("LegacyDisable").is_err(),
                        icon: icons::from_spec(&spec).or_else(|| exe.and_then(|e| icons::for_file(&e))),
                        path: full(&format!(r"{place}\shell\{verb}")),
                    });
                }
            }
            if let Ok(hs) = classes.open_subkey(format!(r"{place}\shellex\ContextMenuHandlers")) {
                for name in hs.enum_keys().flatten() {
                    let Ok(k) = hs.open_subkey(&name) else { continue };
                    let mut id = text(&k, "");
                    if !id.starts_with('{') { id = name.clone() }
                    if !id.starts_with('{') { continue }
                    let Some(dll) = server(&id).filter(|d| !icons::is_system(d)) else { continue };
                    out.push(Item {
                        kind: Kind::Handler, name: name.clone(), place: (vi, en), admin,
                        enabled: !blocked(&id), icon: icons::for_file(&dll), path: id,
                    });
                }
            }
        }
        for ext in classes.enum_keys().flatten().filter(|e| e.starts_with('.')) {
            let Ok(k) = classes.open_subkey(&ext) else { continue };
            let mut parents = vec![ext.clone()];
            parents.extend(k.enum_keys().flatten().map(|s| format!(r"{ext}\{s}")));
            for parent in parents {
                for (sub, enabled) in [("ShellNew", true), ("ShellNew.disabled", false)] {
                    // khóa ShellNew nằm ngay dưới .ext hoặc dưới .ext\ProgID
                    let path = format!(r"{parent}\{sub}");
                    if classes.open_subkey(&path).is_err() { continue }
                    let progid = match parent.split_once('\\') {
                        Some((_, id)) => id.to_string(),
                        None => hkcr(&ext, ""),
                    };
                    if progid.is_empty() { continue }
                    let spec = hkcr(&format!(r"{progid}\DefaultIcon"), "");
                    let exe = icons::exe_of(&hkcr(&format!(r"{progid}\shell\open\command"), ""));
                    let Some(target) = exe.or_else(|| icons::exe_of(&spec)) else { continue };
                    if icons::is_system(&target) { continue }
                    let mut name = hkcr(&progid, "");
                    if name.is_empty() { name = format!("{ext} file") }
                    out.push(Item {
                        kind: Kind::New, name, place: ("Menu New", "New menu"), enabled, admin,
                        icon: icons::from_spec(&spec).or_else(|| icons::for_file(&target)),
                        path: full(&path),
                    });
                }
            }
        }
    }
    packaged(&mut out);
    out.sort_by_key(|i| i.name.to_lowercase());
    out
}

pub fn set_enabled(item: &Item, on: bool) -> io::Result<()> {
    match item.kind {
        Kind::Verb => {
            let k = root(item.admin).open_subkey_with_flags(&item.path, KEY_SET_VALUE)?;
            if on { k.delete_value("LegacyDisable")? } else { k.set_value("LegacyDisable", &"")? }
        }
        Kind::Handler if on => {
            for admin in [false, true] {
                let exists = root(admin).open_subkey(BLOCKED).map_or(false, |k| k.get_raw_value(&item.path).is_ok());
                if exists {
                    root(admin).open_subkey_with_flags(BLOCKED, KEY_SET_VALUE)?.delete_value(&item.path)?;
                }
            }
        }
        Kind::Handler => root(false).create_subkey(BLOCKED)?.0.set_value(&item.path, &item.name)?,
        Kind::New => {
            let (parent, old) = item.path.rsplit_once('\\').ok_or(io::ErrorKind::InvalidInput)?;
            let new = if on { "ShellNew" } else { "ShellNew.disabled" };
            root(item.admin).open_subkey_with_flags(parent, KEY_ALL_ACCESS)?.rename_subkey(old, new)?;
        }
    }
    notify();
    Ok(())
}

#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(event: i32, flags: u32, a: *const c_void, b: *const c_void);
}
fn notify() {
    unsafe { SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) }
}

fn hidden(exe: &str) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(0x0800_0000);
    c
}
pub fn restart_explorer() {
    std::thread::spawn(|| {
        let _ = hidden("taskkill").args(["/f", "/im", "explorer.exe"]).status();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let running = hidden("tasklist").args(["/fi", "imagename eq explorer.exe"]).output()
            .map_or(false, |o| String::from_utf8_lossy(&o.stdout).contains("explorer.exe"));
        if !running { let _ = Command::new("explorer").spawn(); }
    });
}
pub fn run_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.display().to_string().replace('\'', "''");
    hidden("powershell")
        .args(["-NoProfile", "-Command", &format!("Start-Process -FilePath '{exe}' -Verb RunAs")])
        .status().map_or(false, |s| s.success())
}

const APP: &str = r"Software\gnort67\ContextMenuManager";
pub fn load(name: &str) -> u32 {
    root(false).open_subkey(APP).and_then(|k| k.get_value(name)).unwrap_or(0)
}
pub fn save(name: &str, value: u32) {
    if let Ok((k, _)) = root(false).create_subkey(APP) { let _ = k.set_value(name, &value); }
}

#[link(name = "kernel32")]
extern "system" { fn GetUserDefaultUILanguage() -> u16; }
pub fn system_is_vietnamese() -> bool { unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x2a } }
