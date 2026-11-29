//! File system operations: listing, copy/move with progress, trash, rename, archives, properties.
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    pub hidden: bool,
    pub readonly: bool,
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub name: String,
    pub path: String,
    pub total: u64,
    pub free: u64,
    pub fs: String,
}

pub struct Props {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub files: u64,
    pub folders: u64,
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub readonly: bool,
    pub hidden: bool,
}

pub fn quiet(mut c: Command) -> Command {
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    c
}

fn ms(t: std::io::Result<SystemTime>) -> Option<i64> {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64)
}

#[cfg(windows)]
fn is_hidden(_n: &str, md: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & 0x2 != 0
}
#[cfg(not(windows))]
fn is_hidden(n: &str, _md: &fs::Metadata) -> bool {
    n.starts_with('.')
}

pub fn make_entry(path: &Path, md: &fs::Metadata) -> Entry {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
    let is_dir = md.is_dir();
    Entry {
        hidden: is_hidden(&name, md),
        readonly: md.permissions().readonly(),
        is_dir,
        size: if is_dir { 0 } else { md.len() },
        modified: ms(md.modified()),
        created: ms(md.created()),
        path: path.to_string_lossy().into_owned(),
        name,
    }
}

pub fn list_dir(path: &str) -> Result<Vec<Entry>, String> {
    let rd = fs::read_dir(path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rd.flatten() {
        let p = item.path();
        // follow links / junctions so they show up as folders
        let md = match fs::metadata(&p).or_else(|_| item.metadata()) {
            Ok(m) => m,
            Err(_) => continue,
        };
        out.push(make_entry(&p, &md));
    }
    Ok(out)
}

pub fn places() -> Vec<(&'static str, String)> {
    let c: Vec<(&str, Option<PathBuf>)> = vec![
        ("home", dirs::home_dir()),
        ("desktop", dirs::desktop_dir()),
        ("documents", dirs::document_dir()),
        ("downloads", dirs::download_dir()),
        ("pictures", dirs::picture_dir()),
        ("music", dirs::audio_dir()),
        ("videos", dirs::video_dir()),
    ];
    c.into_iter().filter_map(|(id, p)| p.filter(|p| p.exists()).map(|p| (id, p.to_string_lossy().into_owned()))).collect()
}

pub fn drives() -> Vec<Drive> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut out: Vec<Drive> = Vec::new();
    for d in disks.list() {
        let path = d.mount_point().to_string_lossy().into_owned();
        if d.total_space() == 0 || out.iter().any(|x| x.path == path) {
            continue;
        }
        out.push(Drive { name: d.name().to_string_lossy().into_owned(), path, total: d.total_space(), free: d.available_space(), fs: d.file_system().to_string_lossy().into_owned() });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

pub fn free_space_of(path: &str) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let p = Path::new(path);
    disks.list().iter().filter(|d| p.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len()).map(|d| d.available_space())
}

pub fn split_name(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

pub fn free_name(dir: &Path, name: &str, is_dir: bool, copy_style: bool) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_name(name, is_dir);
    let mut i = 1u32;
    loop {
        let cand = if copy_style {
            if i == 1 { format!("{stem} - Copy{ext}") } else { format!("{stem} - Copy ({i}){ext}") }
        } else {
            format!("{stem} ({}){ext}", i + 1)
        };
        let p = dir.join(cand);
        if !p.exists() {
            return p;
        }
        i += 1;
    }
}

pub fn tree_size(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(md) if md.file_type().is_symlink() => 0,
        Ok(md) if md.is_dir() => fs::read_dir(p).map(|rd| rd.flatten().map(|e| tree_size(&e.path())).sum()).unwrap_or(0),
        Ok(md) => md.len(),
        Err(_) => 0,
    }
}

pub fn create_item(dir: &str, name: &str, is_dir: bool) -> Result<String, String> {
    let target = free_name(Path::new(dir), name, is_dir, false);
    if is_dir {
        fs::create_dir(&target).map_err(|e| e.to_string())?;
    } else {
        fs::File::create(&target).map_err(|e| e.to_string())?;
    }
    Ok(target.to_string_lossy().into_owned())
}

pub fn rename_item(path: &str, new_name: &str) -> Result<String, String> {
    let name = new_name.trim();
    if name.is_empty() || name.chars().any(|c| "\\/:*?\"<>|".contains(c)) || name == "." || name == ".." {
        return Err("invalid-name".into());
    }
    let src = PathBuf::from(path);
    let parent = src.parent().ok_or("invalid-path")?;
    let target = parent.join(name);
    let same_ci = src.file_name().map(|n| n.to_string_lossy().to_lowercase() == name.to_lowercase()).unwrap_or(false);
    if target.exists() && !same_ci {
        return Err("exists".into());
    }
    fs::rename(&src, &target).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().into_owned())
}

pub fn delete_items(paths: &[String], permanent: bool) -> Result<(), String> {
    if permanent {
        for p in paths {
            let path = Path::new(p);
            let r = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
            r.map_err(|e| e.to_string())?;
        }
        Ok(())
    } else {
        trash::delete_all(paths).map_err(|e| e.to_string())
    }
}

pub fn check_conflicts(sources: &[String], dest: &str) -> Vec<String> {
    let dest_dir = PathBuf::from(dest);
    sources
        .iter()
        .filter_map(|s| {
            let src = PathBuf::from(s);
            let name = src.file_name()?.to_owned();
            if src.parent() == Some(dest_dir.as_path()) {
                return None;
            }
            dest_dir.join(&name).exists().then(|| name.to_string_lossy().into_owned())
        })
        .collect()
}

struct Tracker<'a> {
    done: u64,
    total: u64,
    name: String,
    last: Instant,
    cb: &'a mut dyn FnMut(u64, u64, &str),
}
impl Tracker<'_> {
    fn emit(&mut self, force: bool) {
        if force || self.last.elapsed() >= Duration::from_millis(80) {
            self.last = Instant::now();
            (self.cb)(self.done, self.total, &self.name);
        }
    }
    fn cancelled(&self) -> bool {
        CANCEL.load(Ordering::Relaxed)
    }
}
fn interrupted() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled")
}

fn copy_tracked(src: &Path, dst: &Path, tr: &mut Tracker) -> std::io::Result<()> {
    if tr.cancelled() {
        return Err(interrupted());
    }
    if src.is_dir() {
        fs::create_dir(dst)?;
        for item in fs::read_dir(src)? {
            let item = item?;
            copy_tracked(&item.path(), &dst.join(item.file_name()), tr)?;
        }
        return Ok(());
    }
    tr.name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let md = fs::metadata(src)?;
    if md.len() < 8 * 1024 * 1024 {
        fs::copy(src, dst)?;
        tr.done += md.len();
        tr.emit(false);
        return Ok(());
    }
    let mut r = fs::File::open(src)?;
    let mut w = fs::File::create(dst)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if tr.cancelled() {
            drop(w);
            let _ = fs::remove_file(dst);
            return Err(interrupted());
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        tr.done += n as u64;
        tr.emit(false);
    }
    if let Ok(m) = md.modified() {
        let _ = w.set_times(fs::FileTimes::new().set_modified(m));
    }
    let _ = fs::set_permissions(dst, md.permissions());
    Ok(())
}

fn finish_copy(res: std::io::Result<()>, target: &Path) -> Result<(), String> {
    match res {
        Ok(()) => Ok(()),
        Err(e) => {
            if CANCEL.load(Ordering::Relaxed) {
                let _ = if target.is_dir() { fs::remove_dir_all(target) } else { fs::remove_file(target) };
                Err("cancelled".into())
            } else {
                Err(e.to_string())
            }
        }
    }
}

/// Copy (`mv = false`) or move into `dest`. policy: rename | replace | skip. Returns the new paths (same order as `sources`, "" when skipped).
pub fn paste_items(sources: &[String], dest: &str, mv: bool, policy: &str, progress: &mut dyn FnMut(u64, u64, &str)) -> Result<Vec<String>, String> {
    CANCEL.store(false, Ordering::SeqCst);
    let mut tr = Tracker { done: 0, total: 0, name: String::new(), last: Instant::now(), cb: progress };
    if !mv {
        tr.total = sources.iter().map(|s| tree_size(Path::new(s))).sum();
    }
    let dest_dir = PathBuf::from(dest);
    let mut created = Vec::new();
    for s in sources {
        let src = PathBuf::from(s);
        let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            created.push(String::new());
            continue;
        };
        let is_dir = src.is_dir();
        if is_dir && dest_dir.starts_with(&src) {
            return Err("into-itself".into());
        }
        let same_parent = src.parent() == Some(dest_dir.as_path());
        if mv && same_parent {
            created.push(s.clone());
            continue;
        }
        let direct = dest_dir.join(&name);
        let target = if !same_parent && direct.exists() {
            match policy {
                "skip" => {
                    created.push(String::new());
                    continue;
                }
                "replace" => {
                    if src.starts_with(&direct) {
                        return Err("into-itself".into());
                    }
                    let r = if direct.is_dir() { fs::remove_dir_all(&direct) } else { fs::remove_file(&direct) };
                    r.map_err(|e| e.to_string())?;
                    direct
                }
                _ => free_name(&dest_dir, &name, is_dir, false),
            }
        } else {
            free_name(&dest_dir, &name, is_dir, same_parent)
        };
        if mv {
            if fs::rename(&src, &target).is_err() {
                tr.total += tree_size(&src);
                let res = copy_tracked(&src, &target, &mut tr);
                finish_copy(res, &target)?;
                let _ = if is_dir { fs::remove_dir_all(&src) } else { fs::remove_file(&src) };
            }
        } else {
            let res = copy_tracked(&src, &target, &mut tr);
            finish_copy(res, &target)?;
        }
        created.push(target.to_string_lossy().into_owned());
    }
    tr.emit(true);
    Ok(created)
}

fn dir_stats(p: &Path, files: &mut u64, folders: &mut u64, size: &mut u64) {
    if let Ok(rd) = fs::read_dir(p) {
        for item in rd.flatten() {
            if let Ok(md) = item.metadata() {
                if md.is_dir() {
                    *folders += 1;
                    dir_stats(&item.path(), files, folders, size);
                } else {
                    *files += 1;
                    *size += md.len();
                }
            }
        }
    }
}

pub fn item_properties(path: &str) -> Result<Props, String> {
    let p = Path::new(path);
    let md = fs::metadata(p).map_err(|e| e.to_string())?;
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
    let (mut files, mut folders, mut size) = (0, 0, 0);
    if md.is_dir() {
        dir_stats(p, &mut files, &mut folders, &mut size);
    } else {
        size = md.len();
    }
    Ok(Props { hidden: is_hidden(&name, &md), readonly: md.permissions().readonly(), is_dir: md.is_dir(), created: ms(md.created()), modified: ms(md.modified()), accessed: ms(md.accessed()), name, path: path.to_string(), size, files, folders })
}

pub fn preview_text(path: &str, max: usize) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; max];
    let n = f.read(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(n);
    if buf.contains(&0) {
        return Err("binary".into());
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/* ------------------------------------------------------------ external tools */

fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().filter_map(|k| std::env::var_os(k)).map(PathBuf::from).collect()
}
pub fn on_path(name: &str) -> bool {
    let finder = if cfg!(windows) { "where" } else { "which" };
    quiet(Command::new(finder)).arg(name).output().map(|o| o.status.success()).unwrap_or(false)
}
pub fn find_winrar() -> Option<PathBuf> {
    for b in program_files() {
        let p = b.join("WinRAR").join("WinRAR.exe");
        if p.exists() {
            return Some(p);
        }
    }
    on_path("WinRAR").then(|| PathBuf::from("WinRAR"))
}
pub fn find_7z() -> Option<PathBuf> {
    for b in program_files() {
        let p = b.join("7-Zip").join("7z.exe");
        if p.exists() {
            return Some(p);
        }
    }
    on_path("7z").then(|| PathBuf::from("7z"))
}
fn run_ok(mut c: Command, ok: &[i32]) -> bool {
    c.status().map(|s| s.code().map(|c| ok.contains(&c)).unwrap_or(false)).unwrap_or(false)
}

pub fn open_item(path: &str) -> Result<(), String> {
    open::that(path).map_err(|e| e.to_string())
}

pub fn open_with(tool: &str, path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    let dir = if p.is_dir() { p.clone() } else { p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| p.clone()) };
    let dir_s = dir.to_string_lossy().into_owned();
    match tool {
        "terminal" => {
            if quiet(Command::new("wt")).args(["-d", &dir_s]).spawn().is_ok() {
                return Ok(());
            }
            #[cfg(windows)]
            {
                return quiet(Command::new("cmd")).args(["/C", "start", "", "/D", &dir_s, "cmd.exe"]).spawn().map(|_| ()).map_err(|e| e.to_string());
            }
            #[cfg(not(windows))]
            {
                Command::new("x-terminal-emulator").current_dir(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
            }
        }
        "powershell" => quiet(Command::new("cmd")).args(["/C", "start", "", "/D", &dir_s, "powershell.exe"]).spawn().map(|_| ()).map_err(|e| e.to_string()),
        "code" => {
            let mut c = quiet(Command::new(if cfg!(windows) { "cmd" } else { "code" }));
            if cfg!(windows) {
                c.args(["/C", "code", path]);
            } else {
                c.arg(path);
            }
            if run_ok(c, &[0]) { Ok(()) } else { Err("not-found".into()) }
        }
        "notepad" => Command::new("notepad.exe").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string()),
        "winrar" => match find_winrar() {
            Some(w) => Command::new(w).arg(path).spawn().map(|_| ()).map_err(|e| e.to_string()),
            None => Err("no-winrar".into()),
        },
        _ => Err("unknown-tool".into()),
    }
}

pub fn reveal_item(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer").raw_arg(format!("/select,\"{}\"", path)).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let parent = Path::new(path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        open::that(parent).map_err(|e| e.to_string())
    }
}

/* ------------------------------------------------------------ archives */

fn extract_zip_native(path: &str, out: &Path) -> Result<(), String> {
    let f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        if CANCEL.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let mut file = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = file.enclosed_name() else { continue };
        let target = out.join(rel);
        if file.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = target.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut w = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut w).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn extract_archive(path: &str, dest: &str, to_folder: bool) -> Result<String, String> {
    let src = PathBuf::from(path);
    let mut stem = src.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "extracted".into());
    if stem.to_lowercase().ends_with(".tar") {
        stem.truncate(stem.len() - 4);
    }
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut out_dir = PathBuf::from(dest);
    if to_folder {
        out_dir = free_name(&out_dir, &stem, true, false);
    }
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_s = out_dir.to_string_lossy().into_owned();
    let mut ok = false;
    if ext == "zip" {
        ok = extract_zip_native(path, &out_dir).is_ok();
    }
    if !ok {
        if let Some(w) = find_winrar() {
            let dest_arg = format!("{}{}", out_s.trim_end_matches(['\\', '/']), std::path::MAIN_SEPARATOR);
            let mut c = Command::new(w);
            c.args(["x", "-ibck", "-y", "-o+"]).arg(path).arg(&dest_arg);
            ok = run_ok(c, &[0, 1]);
        }
    }
    if !ok {
        if let Some(z) = find_7z() {
            let mut c = quiet(Command::new(z));
            c.args(["x", "-y"]).arg(format!("-o{}", out_s)).arg(path);
            ok = run_ok(c, &[0, 1]);
        }
    }
    if !ok {
        let mut c = quiet(Command::new("tar"));
        c.arg("-xf").arg(path).arg("-C").arg(&out_s);
        ok = run_ok(c, &[0]);
    }
    if ok {
        Ok(out_s)
    } else {
        if to_folder {
            let _ = fs::remove_dir(&out_dir);
        }
        Err("no-extractor".into())
    }
}

fn zip_add(zw: &mut zip::ZipWriter<fs::File>, base: &Path, p: &Path, opt: zip::write::SimpleFileOptions) -> Result<(), String> {
    let rel = p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/");
    if p.is_dir() {
        zw.add_directory(format!("{rel}/"), opt).map_err(|e| e.to_string())?;
        for e in fs::read_dir(p).map_err(|e| e.to_string())?.flatten() {
            zip_add(zw, base, &e.path(), opt)?;
        }
    } else {
        zw.start_file(rel, opt).map_err(|e| e.to_string())?;
        let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, zw).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn compress_items(paths: &[String], dest_dir: &str, name: &str, kind: &str) -> Result<String, String> {
    if paths.is_empty() {
        return Err("empty".into());
    }
    let out = free_name(Path::new(dest_dir), &format!("{name}.{kind}"), false, false);
    let out_s = out.to_string_lossy().into_owned();
    if kind == "zip" {
        let f = fs::File::create(&out).map_err(|e| e.to_string())?;
        let mut zw = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for p in paths {
            let pp = Path::new(p);
            let base = pp.parent().unwrap_or(pp);
            if zip_add(&mut zw, base, pp, opt).is_err() {
                drop(zw);
                let _ = fs::remove_file(&out);
                return Err("compress-failed".into());
            }
        }
        zw.finish().map_err(|_| "compress-failed".to_string())?;
        return Ok(out_s);
    }
    match find_winrar() {
        Some(w) => {
            let mut c = Command::new(w);
            c.args(["a", "-ibck", "-ep1", "-y"]).arg(&out_s);
            for p in paths {
                c.arg(p);
            }
            if run_ok(c, &[0, 1]) { Ok(out_s) } else { Err("compress-failed".into()) }
        }
        None => Err("no-winrar".into()),
    }
}

/* ------------------------------------------------------------ misc system */

pub fn set_wallpaper(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER};
        use windows::core::HSTRING;
        let w = HSTRING::from(path);
        unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.map_err(|_| "wallpaper-failed".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("unsupported".into())
    }
}

#[cfg(windows)]
pub fn shell_open(file: &str, params: &str) -> Result<(), String> {
    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let verb = HSTRING::from("open");
    let f = HSTRING::from(file);
    let p = HSTRING::from(params);
    let r = unsafe {
        if params.is_empty() {
            ShellExecuteW(None, &verb, &f, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
        } else {
            ShellExecuteW(None, &verb, &f, &p, PCWSTR::null(), SW_SHOWNORMAL)
        }
    };
    if (r.0 as isize) > 32 { Ok(()) } else { Err(format!("could not start {file}")) }
}

pub fn run_custom(program: &str, args: &[String]) -> Result<(), String> {
    if program.trim().is_empty() {
        return Err("empty-program".into());
    }
    #[cfg(windows)]
    {
        let q: Vec<String> = args.iter().map(|a| if a.contains(' ') || a.is_empty() { format!("\"{}\"", a.replace('"', "")) } else { a.clone() }).collect();
        shell_open(program.trim(), &q.join(" "))
    }
    #[cfg(not(windows))]
    {
        Command::new(program.trim()).args(args).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

pub fn run_system(kind: &str) -> Result<(), String> {
    let (prog, args): (&str, &str) = match kind {
        "control" => ("control.exe", ""),
        "settings" => ("ms-settings:", ""),
        "taskmgr" => ("taskmgr.exe", ""),
        "devmgmt" => ("devmgmt.msc", ""),
        "diskmgmt" => ("diskmgmt.msc", ""),
        "services" => ("services.msc", ""),
        "eventvwr" => ("eventvwr.msc", ""),
        "cleanmgr" => ("cleanmgr.exe", ""),
        "sysinfo" => ("msinfo32.exe", ""),
        "envvars" => ("rundll32.exe", "sysdm.cpl,EditEnvironmentVariables"),
        "network" => ("ncpa.cpl", ""),
        "programs" => ("appwiz.cpl", ""),
        "regedit" => ("regedit.exe", ""),
        _ => return Err("unknown-tool".into()),
    };
    #[cfg(windows)]
    {
        shell_open(prog, args)
    }
    #[cfg(not(windows))]
    {
        let _ = (prog, args);
        Err("windows-only".into())
    }
}

pub fn clean_temp() -> (u64, u32, u32) {
    fn walk(dir: &Path, cutoff: SystemTime, r: &mut (u64, u32, u32), depth: u32) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let old = e.metadata().ok().and_then(|m| m.modified().ok()).map(|t| t < cutoff).unwrap_or(false);
            if ft.is_dir() {
                if depth < 8 {
                    walk(&p, cutoff, r, depth + 1);
                    if old {
                        let _ = fs::remove_dir(&p);
                    }
                }
            } else if old {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(&p).is_ok() {
                    r.0 += len;
                    r.1 += 1;
                } else {
                    r.2 += 1;
                }
            }
        }
    }
    let cutoff = SystemTime::now() - Duration::from_secs(24 * 3600);
    let mut r = (0, 0, 0);
    walk(&std::env::temp_dir(), cutoff, &mut r, 0);
    r
}

/// The Windows accent colour as #RRGGBB (registry), None elsewhere.
pub fn accent_color() -> Option<String> {
    #[cfg(windows)]
    {
        let out = quiet(Command::new("reg")).args(["query", r"HKCU\Software\Microsoft\Windows\DWM", "/v", "AccentColor"]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let hex = text.split_whitespace().find(|w| w.starts_with("0x"))?;
        let v = u32::from_str_radix(&hex[2..], 16).ok()?;
        return Some(format!("#{:02X}{:02X}{:02X}", v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff));
    }
    #[allow(unreachable_code)]
    None
}

pub fn system_dark() -> bool {
    #[cfg(windows)]
    {
        if let Ok(out) = quiet(Command::new("reg")).args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"]).output() {
            let t = String::from_utf8_lossy(&out.stdout).into_owned();
            return t.contains("0x0");
        }
    }
    true
}

/// Restores items that were moved to the Recycle Bin (matched by original path).
pub fn restore_trashed(paths: &[String]) -> Result<usize, String> {
    #[cfg(windows)]
    {
        let wanted: Vec<String> = paths.iter().map(|p| p.replace('/', "\\").to_lowercase()).collect();
        let items = trash::os_limited::list().map_err(|e| e.to_string())?;
        let mut picked = Vec::new();
        for w in &wanted {
            let mut best: Option<trash::TrashItem> = None;
            for it in items.iter() {
                let orig = it.original_path().to_string_lossy().replace('/', "\\").to_lowercase();
                if orig == *w && best.as_ref().map_or(true, |b| it.time_deleted > b.time_deleted) {
                    best = Some(it.clone());
                }
            }
            if let Some(b) = best {
                picked.push(b);
            }
        }
        let n = picked.len();
        if n == 0 {
            return Err("not-found".into());
        }
        trash::os_limited::restore_all(picked).map_err(|e| e.to_string())?;
        Ok(n)
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Err("windows-only".into())
    }
}
