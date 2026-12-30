// Vẽ khử răng cưa + emoji màu (Direct2D/DirectWrite) và menu tự vẽ
use std::{cell::RefCell, ptr::{null, null_mut}, sync::atomic::{AtomicIsize, Ordering::SeqCst}};
use std::result::Result::Ok; // GdiPlus cũng có hằng tên Ok
use windows::{core::w, Win32::{Foundation::RECT as WRECT, Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::HDC as WHDC}}};
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*, GdiPlus::*}, UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*}};

type Gfx = (ID2D1DCRenderTarget, IDWriteFactory);
thread_local!(static GFX: RefCell<Option<Gfx>> = Default::default());
unsafe fn create() -> windows::core::Result<Gfx> {
    let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    // Vẽ bằng CPU để không phải nạp driver đồ hoạ (tốn nhiều RAM)
    let rt = f.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
    Ok((rt, DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?))
}
fn color(c: u32) -> D2D1_COLOR_F { let p = |s: u32| ((c >> s) & 255) as f32 / 255.0; D2D1_COLOR_F { r: p(0), g: p(8), b: p(16), a: 1.0 } }
// Ô bo góc khử răng cưa bằng GDI+, vẽ đè lên nội dung sẵn có
pub unsafe fn round(dc: HDC, r: RECT, fill: u32, border: u32, diameter: i32) {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let mut token = 0;
        let mut input: GdiplusStartupInput = std::mem::zeroed();
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
    });
    // COLORREF (BGR) sang ARGB
    let argb = |c: u32| 0xff00_0000 | ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
    let (mut g, mut path, mut brush, mut pen) = (null_mut(), null_mut(), null_mut(), null_mut());
    if GdipCreateFromHDC(dc, &mut g) != 0 { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let (x, y, w, h) = (r.left, r.top, r.right - r.left - 1, r.bottom - r.top - 1);
    let d = diameter.clamp(1, w.min(h).max(1));
    GdipCreatePath(FillModeAlternate, &mut path);
    for (ax, ay, start) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
        GdipAddPathArcI(path, ax, ay, d, d, start, 90.0);
    }
    GdipClosePathFigure(path);
    GdipCreateSolidFill(argb(fill), &mut brush);
    GdipFillPath(g, brush as _, path);
    GdipCreatePen1(argb(border), 1.0, UnitPixel, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen); GdipDeleteBrush(brush as _); GdipDeletePath(path); GdipDeleteGraphics(g);
}
// Mỗi emoji chỉ vẽ bằng Direct2D một lần, sau đó chép lại từ bộ nhớ đệm
thread_local!(static TILES: RefCell<std::collections::HashMap<(&'static str, i32), isize>> = Default::default());
unsafe fn render(e: &str, w: i32, h: i32, size: f32) -> isize {
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let mut bits = null_mut();
    let dc = CreateCompatibleDC(null_mut());
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(dc, bmp);
    GFX.with_borrow_mut(|g| {
        if g.is_none() { *g = create().ok(); }
        let Some((rt, dw)) = g else { return };
        let Ok(fmt) = dw.CreateTextFormat(w!("Segoe UI Emoji"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")) else { return };
        let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        if rt.BindDC(WHDC(dc as _), &WRECT { left: 0, top: 0, right: w, bottom: h }).is_err() { return; }
        rt.BeginDraw();
        rt.Clear(None);
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        if let Ok(brush) = rt.CreateSolidColorBrush(&color(0x808080), None) {
            let t: Vec<u16> = e.encode_utf16().collect();
            rt.DrawText(&t, &fmt, &D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 }, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
        }
        let _ = rt.EndDraw(None, None);
    });
    SelectObject(dc, old); DeleteDC(dc);
    bmp as isize
}
// Còn ô emoji chưa vẽ kịp thì cần thêm một khung hình
pub static PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Ô mới chỉ được vẽ trong hạn `until` để giao diện không bị đứng
pub unsafe fn emoji(dc: HDC, e: &'static str, r: RECT, size: i32, until: std::time::Instant) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let bmp = TILES.with_borrow_mut(|c| {
        if let Some(&b) = c.get(&(e, w)) { return Some(b); }
        if std::time::Instant::now() > until { PENDING.store(true, SeqCst); return None; }
        let b = render(e, w, h, size as f32);
        c.insert((e, w), b);
        Some(b)
    });
    let Some(bmp) = bmp else { return };
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, bmp as _);
    AlphaBlend(dc, r.left, r.top, w, h, mem, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
    SelectObject(mem, old); DeleteDC(mem);
}
pub unsafe fn release() {
    // Giữ lại Direct2D và ô đã vẽ để mở lại tab emoji không bị khựng
    TILES.with_borrow_mut(|c| if c.len() > 600 { for (_, b) in c.drain() { DeleteObject(b as _); } });
}
// Lớp phủ mờ phía sau hộp thoại
pub unsafe fn dim(dc: HDC, r: RECT) {
    let (mut g, mut brush) = (null_mut(), null_mut());
    if GdipCreateFromHDC(dc, &mut g) != 0 { return; }
    GdipCreateSolidFill(0x9900_0000, &mut brush);
    GdipFillRectangleI(g, brush as _, r.left, r.top, r.right - r.left, r.bottom - r.top);
    GdipDeleteBrush(brush as _); GdipDeleteGraphics(g);
}
pub unsafe fn buffered(h: HWND, f: impl FnOnce(HDC, RECT)) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let screen = BeginPaint(h, &mut ps);
    let mut c: RECT = std::mem::zeroed();
    GetClientRect(h, &mut c);
    let dc = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen, c.right, c.bottom);
    let old = SelectObject(dc, bmp);
    f(dc, c);
    BitBlt(screen, 0, 0, c.right, c.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old); DeleteObject(bmp); DeleteDC(dc);
    EndPaint(h, &ps);
}

#[derive(Clone, Default)]
struct Menu { items: Vec<(usize, String, String)>, hover: usize, pal: [u32; 6], scale: i32, fonts: [isize; 4] }
thread_local!(static MENU: RefCell<Menu> = RefCell::new(Menu::default()));
static PICK: AtomicIsize = AtomicIsize::new(0);
unsafe fn pick(h: HWND, id: usize) { PICK.store(id as isize, SeqCst); PostMessageW(h, WM_NULL, 0, 0); }
unsafe extern "system" fn menu_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let menu = MENU.with_borrow(Menu::clone);
    let s = |v: i32| v * menu.scale / 96;
    let at = ((l >> 16) as i16 as i32 - s(6)).div_euclid(s(32).max(1)) as usize;
    let id = menu.items.get(at).map_or(0, |x| x.0);
    match m {
        WM_PAINT => buffered(h, |dc, c| {
            let [bg, _, hi, fg, sub, _] = menu.pal;
            round(dc, c, bg, hi, 0);
            SetBkMode(dc, TRANSPARENT as _);
            for (i, (id, glyph, label)) in menu.items.iter().enumerate() {
                let r = RECT { left: s(6), top: s(6 + i as i32 * 32), right: c.right - s(6), bottom: s(36 + i as i32 * 32) };
                if i == menu.hover && *id != 0 { round(dc, r, hi, hi, s(10)); }
                let t = RECT { left: r.left + s(if *id == 0 { 10 } else { 36 }), ..r };
                crate::text(dc, menu.fonts[2], glyph, RECT { left: r.left + s(10), ..r }, menu.pal[5], DT_SINGLELINE | DT_VCENTER);
                crate::text(dc, menu.fonts[if *id == 0 { 1 } else { 0 }], label, t, if *id == 0 { sub } else { fg }, DT_SINGLELINE | DT_VCENTER);
            }
        }),
        WM_MOUSEMOVE => if at != menu.hover { MENU.with_borrow_mut(|x| x.hover = at); InvalidateRect(h, null(), 0); },
        WM_LBUTTONUP => if id != 0 { pick(h, id) },
        WM_KEYDOWN if w as u16 == VK_ESCAPE => pick(h, 0),
        WM_ACTIVATE if w & 0xffff == 0 => pick(h, 0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
// Trả về id được chọn, 0 nếu đóng. Mục có id 0 là tiêu đề
pub unsafe fn popup(owner: HWND, items: &[(usize, &str, &str)], pal: [u32; 6], scale: i32, fonts: [isize; 4]) -> usize {
    MENU.set(Menu { items: items.iter().map(|x| (x.0, x.1.to_string(), x.2.to_string())).collect(), hover: usize::MAX, pal, scale, fonts });
    let class = crate::wide("ClipXMenu");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(menu_proc); wc.lpszClassName = class.as_ptr(); wc.hCursor = LoadCursorW(null_mut(), IDC_HAND); wc.style = CS_DROPSHADOW;
    RegisterClassW(&wc);
    let (w, h) = (208 * scale / 96, (12 + 32 * items.len() as i32) * scale / 96);
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
    let y = if p.y + h > mi.rcWork.bottom { p.y - h } else { p.y };
    let m = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), null(), WS_POPUP, p.x.min(mi.rcWork.right - w), y, w, h, owner, null_mut(), null_mut(), null());
    let corner: u32 = 2;
    DwmSetWindowAttribute(m, 33 as _, &corner as *const _ as _, 4);
    PICK.store(-1, SeqCst);
    ShowWindow(m, SW_SHOW);
    SetForegroundWindow(m);
    let mut msg: MSG = std::mem::zeroed();
    while PICK.load(SeqCst) < 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    let id = PICK.load(SeqCst).max(0) as usize;
    DestroyWindow(m);
    id
}
