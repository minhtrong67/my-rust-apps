//! Thumbnails and shell icons. Decoding happens on worker threads (LIFO queue: what is visible now goes first);
//! only raw RGBA buffers cross threads, `slint::Image` objects are built on the UI thread.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
};

pub const THUMB_EXT: &[&str] = &["png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "ico", "tif", "tiff", "heic", "heif", "avif", "mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "pdf", "docx", "xlsx", "pptx"];
pub const NATIVE_ICON_EXT: &[&str] = &["lnk", "exe", "url", "msi", "scr", "cpl", "msc", "bat", "cmd"];
const DECODERS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

pub struct Job {
    pub path: String,
    pub icon: bool,
    pub size: u32,
}

pub struct Queue {
    inner: Mutex<Vec<Job>>,
    cv: Condvar,
}

impl Queue {
    pub fn push(&self, j: Job) {
        if let Ok(mut q) = self.inner.lock() {
            if q.len() > 400 {
                q.drain(0..100); // drop the oldest (scrolled away) requests
            }
            q.push(j);
        }
        self.cv.notify_one();
    }
    fn pop(&self) -> Job {
        let mut q = self.inner.lock().unwrap();
        loop {
            if let Some(j) = q.pop() {
                return j;
            }
            q = self.cv.wait(q).unwrap();
        }
    }
}

pub fn spawn_workers(n: usize, deliver: Arc<dyn Fn(String, bool, SharedPixelBuffer<Rgba8Pixel>) + Send + Sync>) -> Arc<Queue> {
    let q = Arc::new(Queue { inner: Mutex::new(Vec::new()), cv: Condvar::new() });
    for _ in 0..n {
        let (q, deliver) = (q.clone(), deliver.clone());
        std::thread::spawn(move || loop {
            let job = q.pop();
            if let Some(buf) = render(&job) {
                deliver(job.path.clone(), job.icon, buf);
            }
        });
    }
    q
}

fn to_buf(img: image::RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height())
}

fn render(j: &Job) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    #[cfg(windows)]
    {
        if let Some(img) = shell_image(&j.path, j.size as i32, j.icon) {
            let d = image::DynamicImage::ImageRgba8(img);
            let d = if d.width() > j.size || d.height() > j.size { d.thumbnail(j.size, j.size) } else { d };
            return Some(to_buf(d.to_rgba8()));
        }
        if j.icon {
            return None;
        }
    }
    if j.icon {
        return None;
    }
    let ext = std::path::Path::new(&j.path).extension()?.to_string_lossy().to_lowercase();
    if !DECODERS.contains(&ext.as_str()) {
        return None;
    }
    if std::fs::metadata(&j.path).ok()?.len() > 256 * 1024 * 1024 {
        return None;
    }
    let img = image::open(&j.path).ok()?;
    Some(to_buf(img.thumbnail(j.size, j.size).to_rgba8()))
}

/// Full-size image for the quick-look window (bounded to 2048 px).
pub fn load_full(path: &str) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 2048 || img.height() > 2048 { img.thumbnail(2048, 2048) } else { img };
    Some(to_buf(img.to_rgba8()))
}

/// Asks the Windows shell for the thumbnail (or icon) of a file, exactly like Explorer does.
#[cfg(windows)]
fn shell_image(path: &str, px: i32, icon_only: bool) -> Option<image::RgbaImage> {
    use windows::{
        core::HSTRING,
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ},
            System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
            UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY},
        },
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wide = HSTRING::from(path);
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&wide, None::<&windows::Win32::System::Com::IBindCtx>).ok()?;
        let flags = if icon_only { SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK } else { SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK };
        let hbmp = factory.GetImage(SIZE { cx: px, cy: px }, flags).ok()?;
        let mut bm = BITMAP::default();
        let got = GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut BITMAP as *mut _));
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let hdc = CreateCompatibleDC(None);
        let lines = GetDIBits(hdc, hbmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteDC(hdc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return None;
        }
        for px in buf.chunks_exact_mut(4) {
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            let un = |c: u8| if a == 0 || a == 255 { c } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            px[0] = un(r);
            px[1] = un(g);
            px[2] = un(b);
            px[3] = a;
        }
        image::RgbaImage::from_raw(w as u32, h as u32, buf)
    }
}

/// tiny LRU keyed by "path|kind"
pub struct Lru<V> {
    map: std::collections::HashMap<String, V>,
    order: VecDeque<String>,
    cap: usize,
}
impl<V> Lru<V> {
    pub fn new(cap: usize) -> Self {
        Lru { map: Default::default(), order: VecDeque::new(), cap }
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        self.map.get(k)
    }
    pub fn contains(&self, k: &str) -> bool {
        self.map.contains_key(k)
    }
    pub fn put(&mut self, k: String, v: V) {
        if self.map.insert(k.clone(), v).is_none() {
            self.order.push_back(k);
            while self.order.len() > self.cap {
                if let Some(old) = self.order.pop_front() {
                    self.map.remove(&old);
                }
            }
        }
    }
    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
}
