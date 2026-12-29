use std::{os::windows::process::CommandExt, process::Command, ptr::{null, null_mut}, sync::atomic::{AtomicU32, Ordering::SeqCst}, thread};
use eframe::egui::{self, ColorImage};
use std::sync::mpsc::{channel, Receiver, Sender};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use std::sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}};
use windows_sys::Win32::{Foundation::{GetLastError, ERROR_ALREADY_EXISTS}, System::Threading::CreateMutexW, Globalization::GetUserDefaultUILanguage, System::Registry::*};
use windows_sys::Win32::{System::{ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess}, UI::HiDpi::GetDpiForWindow, Foundation::{HWND, POINT, RECT, SYSTEMTIME}, Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::{SystemInformation::GetLocalTime, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}};

use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

/// Yêu cầu từ khay hệ thống: 1 = tìm kiếm, 2 = cài đặt
pub static REQUEST: AtomicU32 = AtomicU32::new(0);

pub const TITLE: &str = "SparkLauncher";
static TID: AtomicU32 = AtomicU32::new(0);

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

pub fn run(file: &str, args: &str, admin: bool) {
    let (f, a, verb) = (wide(file), wide(args), wide(if admin { "runas" } else { "open" }));
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), f.as_ptr(), a.as_ptr(), null(), SW_SHOWNORMAL); }
}

pub fn quiet(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).creation_flags(0x0800_0000).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

pub fn now() -> SYSTEMTIME { unsafe { let mut t = std::mem::zeroed(); GetLocalTime(&mut t); t } }

// Vị trí cửa sổ tìm kiếm trước khi nó được dời tới khay
static SAVED: Mutex<Option<(i32, i32)>> = Mutex::new(None);

fn window() -> HWND { unsafe { FindWindowW(null(), wide(TITLE).as_ptr()) } }

pub fn show_at_cursor(w: i32, h: i32) {
    unsafe {
        let hwnd = window();
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        save_position();
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let (w, h) = (w * dpi / 96, h * dpi / 96);
        // Như menu gốc của Windows: góc dưới trái nằm ngay tại con trỏ
        let area = work_area(p);
        let x = if p.x + w > area.right { p.x - w } else { p.x };
        SetWindowPos(hwnd, HWND_TOPMOST, x, p.y.min(area.bottom) - h, w, h, SWP_SHOWWINDOW);
        SetForegroundWindow(hwnd);
    }
}

pub fn set_visible(show: bool) {
    unsafe {
        let h = window();
        if h.is_null() { return; }
        // Tắt hiệu ứng ẩn/hiện, bo góc, bỏ viền
        for (attr, value) in [(3u32, 1u32), (33, 2), (34, 0xFFFF_FFFE)] {
            DwmSetWindowAttribute(h, attr, (&value as *const u32).cast(), 4);
        }
        if show {
            // Chỉ dời về chỗ cũ ngay trước khi hiện, không dời lúc đang ẩn đi
            restore();
            cloak(false);
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        } else {
            ShowWindow(h, SW_HIDE);
            store_position();
            K32EmptyWorkingSet(GetCurrentProcess());
        }
    }
}

/// Che cửa sổ ở mức DWM: eframe tự bật hiện sau khung đầu nhưng vẫn không nhìn thấy
pub fn cloak(on: bool) {
    let value = on as u32;
    unsafe { DwmSetWindowAttribute(window(), 13, (&value as *const u32).cast(), 4); }
}

pub static WIDTH: AtomicU32 = AtomicU32::new(620);

fn position() -> (i32, i32) {
    unsafe { let mut r: RECT = std::mem::zeroed(); GetWindowRect(window(), &mut r); (r.left, r.top) }
}
/// Ghi vị trí ô tìm kiếm trước khi cửa sổ được dời đi (cài đặt, menu khay)
pub fn save_position() {
    let now = position();
    SAVED.lock().unwrap().get_or_insert(now);
}
pub fn restore() {
    let saved = SAVED.lock().unwrap().take();
    if CENTERED.load(Relaxed) { center(WIDTH.load(Relaxed) as i32, 420); }
    else if let Some((x, y)) = saved {
        unsafe { SetWindowPos(window(), HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE); }
    }
}
fn store_position() {
    if CENTERED.load(Relaxed) { return; }
    // Đang ở khay hoặc cài đặt thì lưu chỗ của ô tìm kiếm, không phải chỗ hiện tại
    let saved = *SAVED.lock().unwrap();
    let (x, y) = saved.unwrap_or_else(position);
    let _ = std::fs::write(crate::settings::dir().join("position.txt"), format!("{x} {y}"));
}
/// Khôi phục vị trí đã kéo tới ở lần chạy trước
pub fn load_position() {
    if CENTERED.load(Relaxed) { return; }
    let text = std::fs::read_to_string(crate::settings::dir().join("position.txt")).unwrap_or_default();
    let n: Vec<i32> = text.split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let [x, y] = n[..] else { return };
    unsafe {
        // Bỏ qua nếu màn hình đó không còn
        if MonitorFromPoint(POINT { x: x + 40, y: y + 20 }, MONITOR_DEFAULTTONULL).is_null() { return; }
        SetWindowPos(window(), HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

unsafe fn work_area(p: POINT) -> RECT {
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
    m.rcWork
}

/// false nếu Spark đang chạy sẵn: hiện cửa sổ cũ rồi thoát
pub fn single_instance() -> bool {
    unsafe {
        CreateMutexW(null(), 0, wide("Local\\SparkLauncherSingleton").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS { return true; }
        set_visible(true);
        false
    }
}

/// Kết thúc luồng khay để icon biến mất ngay
pub fn shutdown() {
    unsafe { PostThreadMessageW(TID.load(SeqCst), WM_QUIT, 0, 0); }
    thread::sleep(std::time::Duration::from_millis(150));
}

unsafe fn register(choice: usize) {
    let (m, k) = [(MOD_ALT, VK_SPACE), (MOD_CONTROL, VK_SPACE), (MOD_ALT | MOD_SHIFT, VK_SPACE)][choice.min(2)];
    UnregisterHotKey(null_mut(), 1);
    if RegisterHotKey(null_mut(), 1, m | MOD_NOREPEAT, k as u32) == 0 && RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_NOREPEAT, VK_SPACE as u32) == 0 {
        RegisterHotKey(null_mut(), 1, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE as u32);
    }
}

pub fn set_hotkey(choice: u32) {
    unsafe { PostThreadMessageW(TID.load(SeqCst), WM_APP, choice as usize, 0); }
}

pub fn hotkey(ctx: egui::Context, choice: u32) {
    thread::spawn(move || unsafe {
        TID.store(GetCurrentThreadId(), SeqCst);
        register(choice as usize);
        let c = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, .. } = e else { return };
            if button == MouseButton::Right { REQUEST.store(3, SeqCst); show_at_cursor(230, 204); }
            else { REQUEST.store(1, SeqCst); set_visible(true); }
            c.request_repaint();
        }));
        let _tray = Icon::from_rgba(include_bytes!("../assets/logo32.rgba").to_vec(), 32, 32).ok()
            .and_then(|icon| TrayIconBuilder::new().with_tooltip("Spark").with_icon(icon).build().ok());
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_APP { register(msg.wParam); }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if msg.message != WM_HOTKEY { continue; }
            let title = wide(TITLE);
            let h = FindWindowW(null(), title.as_ptr());
            let show = h.is_null() || IsWindowVisible(h) == 0;
            if show { REQUEST.store(1, SeqCst); }
            set_visible(show);
            ctx.request_repaint();
        }
    });
}

/// Tải icon trên luồng riêng: SHGetFileInfo có thể mất hàng trăm ms
pub fn icon_worker(ctx: egui::Context) -> (Sender<String>, Receiver<(String, Option<ColorImage>)>) {
    let (ask, asked) = channel::<String>();
    let (answer, answers) = channel();
    thread::spawn(move || {
        unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32); }
        for path in asked {
            let image = icon(&path);
            if answer.send((path, image)).is_err() { break; }
            ctx.request_repaint();
        }
    });
    (ask, answers)
}

/// Đúng theo registry, kể cả khi bộ cài đã bật giúp
pub fn startup_enabled() -> bool {
    let (key, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Run"), wide("Spark"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn icon(path: &str) -> Option<ColorImage> {
    unsafe {
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let p = wide(path);
        SHGetFileInfoW(p.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if info.hIcon.is_null() { return None; }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: 32, biHeight: -32, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut image = None;
        if !bmp.is_null() {
            let old = SelectObject(dc, bmp);
            DrawIconEx(dc, 0, 0, info.hIcon, 32, 32, 0, null_mut(), DI_NORMAL);
            let mut px = std::slice::from_raw_parts(bits as *const u8, 4096).to_vec();
            let opaque = px.chunks(4).all(|c| c[3] == 0);
            for c in px.chunks_mut(4) {
                c.swap(0, 2);
                if opaque && c[..3] != [0, 0, 0] { c[3] = 255; }
            }
            image = Some(ColorImage::from_rgba_premultiplied([32, 32], &px));
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        DestroyIcon(info.hIcon);
        image
    }
}

pub static CENTERED: AtomicBool = AtomicBool::new(true);

fn registry(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&mut value as *mut u32).cast(), &mut size) };
    (status == 0).then_some(value)
}
pub fn system_light() -> bool { registry(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(1) }
pub fn system_accent() -> u32 {
    // Registry lưu dạng ABGR
    registry(r"Software\Microsoft\Windows\DWM", "AccentColor").map_or(0x2596be, |v| v.swap_bytes() >> 8)
}
pub fn system_vietnamese() -> bool { unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x2a } }

/// Đặt cửa sổ (kích thước logic w×h) vào giữa màn hình có con trỏ
pub fn center(w: i32, h: i32) {
    unsafe {
        let hwnd = window();
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let r = work_area(p);
        SetWindowPos(hwnd, HWND_TOPMOST, (r.left + r.right - w * dpi / 96) / 2, (r.top + r.bottom - h * dpi / 96) / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
