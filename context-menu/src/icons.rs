use gpui::RenderImage;
use image::{Frame, RgbaImage};
use std::{collections::HashMap, ffi::c_void, path::{Path, PathBuf}, ptr::{null, null_mut}, sync::{Arc, LazyLock, Mutex}};

pub type Icon = Arc<RenderImage>;
type H = *mut c_void;
const SIZE: i32 = 32;

#[repr(C)]
struct BitmapInfo {
    size: u32, width: i32, height: i32, planes: u16, bits: u16,
    compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32,
    colors: [u32; 1],
}
#[link(name = "user32")]
extern "system" {
    fn PrivateExtractIconsW(file: *const u16, index: i32, cx: i32, cy: i32, icon: *mut H, id: *mut u32, n: u32, flags: u32) -> u32;
    fn DrawIconEx(dc: H, x: i32, y: i32, icon: H, w: i32, h: i32, step: u32, brush: H, flags: u32) -> i32;
    fn DestroyIcon(icon: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateDIBSection(dc: H, info: *const BitmapInfo, usage: u32, bits: *mut *mut u8, section: H, offset: u32) -> H;
    fn SelectObject(dc: H, object: H) -> H;
    fn DeleteObject(object: H) -> i32;
    fn DeleteDC(dc: H) -> i32;
}
#[link(name = "shlwapi")]
extern "system" {
    fn SHLoadIndirectString(src: *const u16, out: *mut u16, len: u32, reserved: *const c_void) -> i32;
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Giải chuỗi dạng "@file.dll,-123".
pub fn indirect(s: &str) -> String {
    if !s.starts_with('@') { return s.to_string() }
    let mut buf = [0u16; 260];
    if unsafe { SHLoadIndirectString(wide(s).as_ptr(), buf.as_mut_ptr(), 260, null()) } != 0 {
        return String::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..n])
}

fn expand(s: &str) -> String {
    let mut parts = s.split('%');
    let mut out = parts.next().unwrap_or_default().to_string();
    while let Some(name) = parts.next() {
        match (std::env::var(name), parts.next()) {
            (Ok(v), Some(rest)) => { out += &v; out += rest }
            (_, rest) => {
                out.push('%');
                out += name;
                if let Some(r) = rest { out.push('%'); out += r }
            }
        }
    }
    out
}
fn windir() -> String { std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()) }

/// Lấy đường dẫn chương trình từ một dòng lệnh hoặc giá trị Icon.
pub fn exe_of(cmd: &str) -> Option<PathBuf> {
    let cmd = expand(cmd.trim());
    let (first, rest) = if let Some(s) = cmd.strip_prefix('"') {
        s.split_once('"')?
    } else {
        let low = cmd.to_ascii_lowercase();
        let end = [".exe", ".dll", ".ico"].iter()
            .filter_map(|e| low.find(e).map(|i| i + e.len()))
            .min()
            .unwrap_or_else(|| low.find([' ', ',']).unwrap_or(low.len()));
        cmd.split_at(end)
    };
    if first.is_empty() { return None }
    let low = first.to_ascii_lowercase();
    if low.ends_with("rundll32.exe") || low.ends_with("rundll32") {
        let dll = rest.trim().trim_start_matches('"');
        let end = dll.to_ascii_lowercase().find(".dll").map(|i| i + 4);
        if let Some(end) = end { return exe_of(&format!("\"{}\"", &dll[..end])) }
    }
    let path = PathBuf::from(first);
    if path.is_absolute() { return Some(path) }
    // tên trần như cmd.exe, powershell
    let mut sys = Path::new(&windir()).join("System32").join(first);
    if sys.extension().is_none() { sys.set_extension("exe"); }
    Some(if sys.exists() || low.starts_with("powershell") { sys } else { path })
}

pub fn is_system(p: &Path) -> bool {
    let p = p.to_string_lossy().to_lowercase();
    p.starts_with(&windir().to_lowercase())
        || [r"\windows defender", r"\windows photo viewer", r"\windows media player", r"\windows nt\"]
            .iter().any(|s| p.contains(s))
}

fn extract(file: &str, index: i32) -> Option<Icon> {
    unsafe {
        let mut icon: H = null_mut();
        let mut id = 0;
        let n = PrivateExtractIconsW(wide(file).as_ptr(), index, SIZE, SIZE, &mut icon, &mut id, 1, 0);
        if n == 0 || n == u32::MAX || icon.is_null() { return None }
        let info = BitmapInfo {
            size: 40, width: SIZE, height: -SIZE, planes: 1, bits: 32,
            compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0, colors: [0],
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits: *mut u8 = null_mut();
        let bmp = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
        let mut px = Vec::new();
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, null_mut(), 3);
            px = std::slice::from_raw_parts(bits, (SIZE * SIZE * 4) as usize).to_vec();
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        DestroyIcon(icon);
        let has_alpha = px.chunks(4).any(|p| p[3] != 0);
        for p in px.chunks_mut(4) {
            if !has_alpha {
                if p[..3] != [0, 0, 0] { p[3] = 255 }
            } else if p[3] != 0 {
                let a = p[3] as u32;
                for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8 }
            }
        }
        // GPUI nhận dữ liệu theo thứ tự BGRA, đúng như DIB
        let buf = RgbaImage::from_raw(SIZE as u32, SIZE as u32, px)?;
        Some(Arc::new(RenderImage::new(vec![Frame::new(buf)])))
    }
}

static CACHE: LazyLock<Mutex<HashMap<(String, i32), Option<Icon>>>> = LazyLock::new(Default::default);
fn cached(file: &str, index: i32) -> Option<Icon> {
    CACHE.lock().unwrap().entry((file.to_string(), index)).or_insert_with(|| extract(file, index)).clone()
}

/// Giá trị Icon dạng "đường_dẫn,chỉ_số".
pub fn from_spec(spec: &str) -> Option<Icon> {
    let (file, index) = match spec.rsplit_once(',') {
        Some((f, i)) => match i.trim().parse() { Ok(i) => (f, i), Err(_) => (spec, 0) },
        None => (spec, 0),
    };
    cached(&exe_of(file)?.to_string_lossy(), index)
}

/// Icon của file; DLL không có icon thì mượn của .exe cùng thư mục.
pub fn for_file(path: &Path) -> Option<Icon> {
    cached(&path.to_string_lossy(), 0).or_else(|| {
        let dir = path.parent()?;
        let folder = dir.file_name()?.to_string_lossy().to_lowercase();
        let mut exes: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("exe")))
            .collect();
        exes.sort_by_key(|p| !p.file_stem().map_or(false, |s| folder.contains(&s.to_string_lossy().to_lowercase())));
        cached(&exes.first()?.to_string_lossy(), 0)
    })
}

/// Logo PNG của ứng dụng dạng gói (tên file thường có hậu tố tỉ lệ).
pub fn from_image(path: &Path) -> Option<Icon> {
    let stem = path.with_extension("").to_string_lossy().into_owned();
    let img = [".scale-200.png", ".scale-100.png", ".png"].iter()
        .find_map(|suffix| image::open(format!("{stem}{suffix}")).ok())?;
    let mut buf = img.resize(SIZE as u32, SIZE as u32, image::imageops::FilterType::Lanczos3).to_rgba8();
    for p in buf.pixels_mut() { p.0.swap(0, 2) }
    Some(Arc::new(RenderImage::new(vec![Frame::new(buf)])))
}
