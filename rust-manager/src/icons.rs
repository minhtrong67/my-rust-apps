// Lấy icon thật của file .exe (có cache, nạp dần để mở app nhanh)
use slint::Image;
use std::collections::HashMap;

#[derive(Default)]
pub struct Icons(HashMap<String, Option<Image>>);

impl Icons {
    /// Trả về (icon, hoãn). Mỗi lần gọi chỉ nạp tối đa `budget` icon mới.
    pub fn get(&mut self, path: &str, budget: &mut u32) -> (Option<Image>, bool) {
        if path.is_empty() { return (None, false); }
        if let Some(v) = self.0.get(path) { return (v.clone(), false); }
        if *budget == 0 { return (None, true); }
        *budget -= 1;
        let img = load(path);
        self.0.insert(path.to_owned(), img.clone());
        (img, false)
    }
}

#[cfg(windows)]
fn load(path: &str) -> Option<Image> {
    use slint::{Rgba8Pixel, SharedPixelBuffer};
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL};
    const S: i32 = 32;
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: con trỏ hợp lệ trong suốt lời gọi; mọi handle được giải phóng bên dưới
    unsafe {
        let mut icon = null_mut();
        ExtractIconExW(wide.as_ptr(), 0, &mut icon, null_mut(), 1);
        if icon.is_null() { return None; }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = S;
        info.bmiHeader.biHeight = -S; // từ trên xuống
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            DrawIconEx(dc, 0, 0, icon, S, S, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            let src = std::slice::from_raw_parts(bits as *const u8, (S * S * 4) as usize);
            let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(S as u32, S as u32);
            let dst = buf.make_mut_bytes();
            let no_alpha = src.chunks_exact(4).all(|p| p[3] == 0);
            for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                let a = if no_alpha && s[..3] != [0, 0, 0] { 255 } else { s[3] };
                d.copy_from_slice(&[s[2], s[1], s[0], a]);
            }
            result = Some(Image::from_rgba8_premultiplied(buf));
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        DestroyIcon(icon);
        result
    }
}

#[cfg(not(windows))]
fn load(_: &str) -> Option<Image> { None }
