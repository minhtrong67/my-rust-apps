//! Lấy icon hệ thống 48px của tệp/ứng dụng.
use std::{cell::RefCell, collections::HashMap, ffi::c_void, mem, ptr};
use windows_sys::core::GUID;
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Controls::{ImageList_GetIcon, ILD_TRANSPARENT}, Shell::*, WindowsAndMessaging::*}};

thread_local!(static CACHE: RefCell<HashMap<String, slint::Image>> = Default::default());

pub fn get(path: &str) -> Option<slint::Image> {
    if path.contains("://") || path.starts_with("ms-settings:") { return None; }
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    // Tệp thường dùng chung icon theo đuôi; app và thư mục thì riêng.
    let own = ["exe", "lnk", "ico"].contains(&ext.as_str()) || std::path::Path::new(path).is_dir();
    let key = if own { path.to_string() } else { format!("*{ext}") };
    if let Some(i) = CACHE.with(|c| c.borrow().get(&key).cloned()) { return Some(i); }
    let img = unsafe { load(path)? };
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 250 { c.clear(); }
        c.insert(key, img.clone());
    });
    Some(img)
}

unsafe fn load(path: &str) -> Option<slint::Image> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut info: SHFILEINFOW = mem::zeroed();
    if SHGetFileInfoW(wide.as_ptr(), 0, &mut info, mem::size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX) == 0 { return None; }
    let iid = GUID::from_u128(0x46EB5926_582E_4017_9FDF_E8998DAA0950);
    let mut list: *mut c_void = ptr::null_mut();
    if SHGetImageList(2, &iid, &mut list) < 0 { return None; }
    let icon = ImageList_GetIcon(list as _, info.iIcon, ILD_TRANSPARENT);
    if icon.is_null() { return None; }
    let mut ii: ICONINFO = mem::zeroed();
    let mut out = None;
    if GetIconInfo(icon, &mut ii) != 0 {
        const S: u32 = 48;
        let mut bi: BITMAPINFO = mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: S as i32, biHeight: -(S as i32), biPlanes: 1, biBitCount: 32, ..mem::zeroed() };
        let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(S, S);
        let dc = GetDC(ptr::null_mut());
        let bytes = buf.make_mut_bytes();
        if GetDIBits(dc, ii.hbmColor, 0, S, bytes.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS) != 0 {
            for p in bytes.chunks_exact_mut(4) { p.swap(0, 2); }
            // Icon đời cũ không có kênh alpha.
            if bytes.chunks_exact(4).all(|p| p[3] == 0) { for p in bytes.chunks_exact_mut(4) { p[3] = 255; } }
            out = Some(slint::Image::from_rgba8(buf));
        }
        ReleaseDC(ptr::null_mut(), dc);
        DeleteObject(ii.hbmColor as _);
        DeleteObject(ii.hbmMask as _);
    }
    DestroyIcon(icon);
    out
}
