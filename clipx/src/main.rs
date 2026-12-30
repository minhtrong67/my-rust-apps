#![windows_subsystem = "windows"]
mod ui;
mod images;
mod views;
use std::{cell::RefCell, ptr::{null, null_mut}, sync::{Mutex, atomic::{AtomicIsize, Ordering::SeqCst}}};
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{DataExchange::*, LibraryLoader::*, Memory::*, Registry::*}, Globalization::*, System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize}, System::Diagnostics::Debug::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}};

const TEXT: u32 = 13;
const DIB: u32 = 8;
const HDROP: u32 = 15;
const ONE: u32 = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const TOGGLE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const MAX_IMG: usize = 200_000_000; // tổng dung lượng ảnh chưa ghim
static MAIN: AtomicIsize = AtomicIsize::new(0);
static DISK: Mutex<()> = Mutex::new(());
static SEQ: AtomicIsize = AtomicIsize::new(0);
static EN: AtomicIsize = AtomicIsize::new(0);
const NONE: usize = usize::MAX;
static LINE: AtomicIsize = AtomicIsize::new(0); // dòng vẽ gần nhất, để ghi log lỗi
fn log(msg: String) {
    use std::io::Write;
    let p = path().replace(".bin", "-crash.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{msg} (draw line {})", LINE.load(SeqCst)); }
}
unsafe extern "system" fn on_fault(p: *mut EXCEPTION_POINTERS) -> i32 {
    let r = &*(*p).ExceptionRecord;
    if r.ExceptionCode as u32 == 0xC000_0005 { log(format!("access violation at {:p}, exe base {:p}", r.ExceptionAddress, GetModuleHandleW(null()))); }
    0
}
const PERSONAL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
// (emoji, tên). Tìm theo tên tiếng Anh hoặc vài từ khoá tiếng Việt
type Emojis = std::rc::Rc<Vec<(&'static str, &'static str)>>;
fn emoji_list(query: &[u16]) -> Emojis {
    thread_local!(static LAST: RefCell<Option<(Vec<u16>, Emojis)>> = Default::default());
    if let Some(hit) = LAST.with_borrow(|c| c.as_ref().filter(|c| c.0 == query).map(|c| c.1.clone())) { return hit; }
    let found = Emojis::new(search_emoji(query));
    LAST.set(Some((query.to_vec(), found.clone())));
    found
}
fn search_emoji(query: &[u16]) -> Vec<(&'static str, &'static str)> {
    const VI: [(&str, &str); 20] = [("cuoi", "grin smil laugh joy"), ("khoc", "cry sob tear"), ("tim", "heart"), ("yeu", "love heart kiss"), ("gian", "angry enraged pouting"), ("buon", "sad frown pensive disappoint"),
        ("meo", "cat"), ("cho", "dog"), ("lua", "fire"), ("hoa", "flower blossom rose"), ("sao", "star"), ("tay", "hand"), ("an", "food rice bowl bread"), ("uong", "drink beverage beer coffee"), ("xe", "car bus motor bicycle"),
        ("nha", "house home"), ("tien", "money dollar"), ("ngu", "sleep"), ("so", "fear scream"), ("dung", "check thumbs up")];
    type Entry = (&'static str, &'static str, String);
    static ALL: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();
    // Segoe UI Emoji không có cờ quốc gia nên bỏ nhóm cờ
    let all = ALL.get_or_init(|| emojis::iter().filter(|e| e.group() != emojis::Group::Flags && e.unicode_version() <= emojis::UnicodeVersion::new(15, 0))
        .map(|e| (e.as_str(), e.name(), format!("{} {}", e.name(), e.shortcodes().collect::<Vec<_>>().join(" ")))).collect());
    let q = fold(&String::from_utf16_lossy(query));
    let words: Vec<&str> = VI.iter().find(|v| v.0 == q).map_or_else(|| vec![q.as_str()], |v| v.1.split(' ').collect());
    all.iter().filter(|e| words.iter().any(|w| e.2.contains(w))).map(|e| (e.0, e.1)).collect()
}
fn palette(a: &App) -> [u32; 6] {
    let (d, l) = match a.cfg[5] { 5 => (mix(a.sys, 0xffffff, 0.35), a.sys), i => views::ACCENTS[i as usize % 5] };
    if a.dark { [0x202020, 0x2b2b2b, 0x3a3a3a, 0xffffff, 0x9a9a9a, d] } else { [0xf3f3f3, 0xffffff, 0xe8e8e8, 0x1a1a1a, 0x666666, l] }
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    (0..3).fold(0, |r, i| { let p = |c: u32| ((c >> (i * 8)) & 255) as f32; r | (((p(a) + (p(b) - p(a)) * t) as u32) << (i * 8)) })
}
fn t<'a>(vi: &'a str, en: &'a str) -> &'a str { if EN.load(SeqCst) == 1 { en } else { vi } }
// Tính lại kích thước cửa sổ và font theo cài đặt
unsafe fn metrics(a: &mut App) {
    let pick = |i: usize, v: [i32; 4]| v[(a.cfg[i] as usize).min(3)];
    let (zoom, text) = (pick(11, [90, 100, 125, 150]), pick(12, [90, 100, 115, 130]));
    let mut work: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as _, 0);
    a.scale = GetDpiForSystem() as i32 * zoom / 100;
    a.w = pick(9, [360, 400, 480, 560]);
    a.h = pick(10, [480, 548, 640, 720]).min((work.bottom - work.top) * 96 / a.scale).max(400);
    if a.icon != 0 { DestroyIcon(a.icon as HICON); }
    a.icon = app_icon(a.s(24)) as isize;
    for f in a.fonts { if f != 0 { DeleteObject(f as _); } }
    let font = |size: i32, face: &str| CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) as isize;
    a.fonts = [font(a.s(15) * text / 100, "Segoe UI"), font(a.s(12) * text / 100, "Segoe UI"), font(a.s(16), "Segoe Fluent Icons"), font(a.s(24), "Segoe UI Emoji")];
}
// Áp dụng kích thước mới cho cửa sổ đang mở
unsafe fn relayout(h: HWND) {
    let (w, hh) = APP.with_borrow_mut(|a| { metrics(a); a.top = 0; a.scroll = 0.0; (a.s(a.w), a.s(a.h)) });
    let (mut r, mut work): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
    GetWindowRect(h, &mut r);
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as _, 0);
    SetWindowPos(h, HWND_TOPMOST, r.left.min(work.right - w).max(work.left), r.top.min(work.bottom - hh).max(work.top), w, hh, SWP_NOACTIVATE);
    InvalidateRect(h, null(), 0);
}
unsafe fn apply(a: &mut App) {
    a.sys = registry("Software\\Microsoft\\Windows\\DWM", "AccentColor").map_or(0xd47800, |c| c & 0xffffff);
    EN.store((a.cfg[0] == 2 || (a.cfg[0] == 0 && GetUserDefaultUILanguage() & 0x3ff != 0x2a)) as isize, SeqCst);
    a.dark = match a.cfg[1] { 1 => true, 2 => false, _ => registry(PERSONAL, "AppsUseLightTheme") != Some(1) };
}
// Icon lấy từ file .exe (icons/icon.ico), đúng kích thước cần vẽ
unsafe fn app_icon(px: i32) -> HICON {
    LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, px, px, LR_DEFAULTCOLOR) as HICON
}

#[derive(Clone)]
struct Item { kind: u32, pin: bool, data: Vec<u8>, text: String, key: String }
#[derive(Default)]
struct App { items: Vec<Item>, query: Vec<u16>, sel: usize, top: usize, prev: isize, scale: i32, fonts: [isize; 4], tab: usize, dark: bool, paused: bool, hover: usize, keys: bool, drag: bool, blink: bool, modal: bool, cfg: [u8; 13], w: i32, h: i32, sys: u32, confirm: u8, tip: u32, all: bool, icon: isize, scroll: f32, tabx: f32, glow: f32, fab: f32, slide: i32, pos: (i32, i32), hot: u8 }
thread_local!(static APP: RefCell<App> = RefCell::new(App::default()));

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
// Bỏ dấu tiếng Việt để tìm "tieng viet" ra "tiếng Việt"
fn fold(s: &str) -> String {
    const MAP: [(&str, char); 7] = [("àáảãạăằắẳẵặâầấẩẫậ", 'a'), ("èéẻẽẹêềếểễệ", 'e'), ("ìíỉĩị", 'i'), ("òóỏõọôồốổỗộơờớởỡợ", 'o'), ("ùúủũụưừứửữự", 'u'), ("ỳýỷỹỵ", 'y'), ("đ", 'd')];
    s.chars().take(5000).flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| MAP.iter().find(|m| m.0.contains(c)).map_or(c, |m| m.1)).collect()
}
fn utf16(d: &[u8]) -> Vec<u16> { d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() }
fn item(kind: u32, pin: bool, data: Vec<u8>) -> Item {
    let text = match kind {
        TEXT => { let u = utf16(&data); String::from_utf16_lossy(&u[..u.iter().position(|&c| c == 0).unwrap_or(u.len())]) }
        HDROP if data.len() > 20 => {
            let off = (u32::from_le_bytes(data[..4].try_into().unwrap()) as usize).min(data.len());
            utf16(&data[off..]).split(|&c| c == 0).filter(|n| !n.is_empty()).map(String::from_utf16_lossy).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    };
    let key = if kind == DIB { "hinh anh image".into() } else { fold(&text) };
    Item { kind, pin, data, text, key }
}
// 2 chữ, 4 ảnh, 5 tệp
fn cat(x: &Item) -> usize {
    match x.kind { DIB => 4, HDROP => 5, _ => 2 }
}
impl App {
    fn s(&self, v: i32) -> i32 { v * self.scale / 96 }
    // Mục ghim đứng trước, còn lại mới nhất trước
    fn view(&self) -> Vec<usize> {
        let q = fold(&String::from_utf16_lossy(&self.query));
        let mut v: Vec<usize> = (0..self.items.len()).filter(|&i| {
            let x = &self.items[i];
            (match self.tab { 0 => true, 1 => x.pin, t => cat(x) == t }) && x.key.contains(&q)
        }).collect();
        v.sort_by_key(|&i| !self.items[i].pin);
        v
    }
    fn rows(&self) -> usize { ((self.h - 122) / 84).max(3) as usize }
    fn cols(&self) -> usize { ((self.w - 24) / 47) as usize }
    fn cell(&self) -> i32 { (self.w - 24) / self.cols() as i32 }
    fn set_tab(&mut self, t: usize) { if (self.tab == 3) != (t == 3) { self.query.clear(); } self.all = false; self.tab = t; self.sel = 0; self.top = 0; self.hover = NONE; self.keys = false; }
    // (tổng số hàng, số hàng nhìn thấy)
    fn page(&self) -> (usize, usize) { match self.tab { 3 => ((emoji_list(&self.query).len() + self.cols() - 1) / self.cols(), ((self.h - 122) / 46) as usize), 6 => (views::SET.len(), ((self.h - 46) / 52) as usize), 7 => (0, 1), _ => (self.view().len(), self.rows()) } }
    fn clamp(&mut self) {
        let (n, r) = self.page();
        self.top = self.top.min(n.saturating_sub(r));
        if self.tab != 3 { self.sel = self.sel.min(n.saturating_sub(1)); }
    }
    fn step(&mut self, d: isize) {
        self.keys = true;
        if self.tab == 3 {
            self.sel = self.sel.saturating_add_signed(d * self.cols() as isize).min(emoji_list(&self.query).len().saturating_sub(1));
            let (row, shown) = (self.sel / self.cols(), self.page().1);
            self.top = self.top.clamp(row.saturating_sub(shown - 1), row);
            return;
        }
        self.sel = self.sel.saturating_add_signed(d); self.clamp();
        // Bỏ qua dòng tiêu đề trong cài đặt
        if self.tab == 6 && views::SET[self.sel].0 == 0 { self.sel = if d < 0 && self.sel > 0 { self.sel - 1 } else { self.sel + 1 }; }
        let rows = self.page().1;
        self.top = self.top.clamp(self.sel.saturating_sub(rows - 1), self.sel);
    }
    fn add(&mut self, kind: u32, data: Vec<u8>) {
        let data = if kind == DIB { images::store(data) } else { data };
        let mut pin = false;
        if let Some(i) = self.items.iter().position(|x| x.kind == kind && x.data == data) { pin = self.items.remove(i).pin; }
        self.items.insert(0, item(kind, pin, data));
        let (mut n, mut img) = (0, 0);
        let max = [200, 1000, 5000, usize::MAX][self.cfg[2] as usize % 4];
        self.items.retain(|x| { if x.pin { return true; } n += 1; if x.kind == DIB { img += images::size(&x.data); } n <= max && (x.kind != DIB || img <= MAX_IMG) });
    }
    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for x in &self.items {
            out.push(x.kind as u8); out.push(x.pin as u8);
            out.extend((x.data.len() as u32).to_le_bytes()); out.extend(&x.data);
        }
        out
    }
    fn save(&self) {
        let (out, n) = (self.bytes(), SEQ.fetch_add(1, SeqCst) + 1);
        std::thread::spawn(move || flush(out, n));
    }
    fn load(&mut self) {
        let b = std::fs::read(path()).unwrap_or_default();
        let mut p = 0;
        while p + 6 <= b.len() {
            let n = u32::from_le_bytes(b[p + 2..p + 6].try_into().unwrap()) as usize;
            if p + 6 + n > b.len() { break; }
            let (kind, mut data) = (b[p] as u32, b[p + 6..p + 6 + n].to_vec());
            if kind == DIB { data = images::store(data); }
            self.items.push(item(kind, b[p + 1] != 0, data));
            p += 6 + n;
        }
    }
}
// Ghi ra đĩa thật (sync) rồi mới thay file cũ, bỏ qua bản đã lỗi thời
fn flush(out: Vec<u8>, n: isize) {
    use std::io::Write;
    let _g = DISK.lock();
    if n < SEQ.load(SeqCst) { return; }
    let p = path(); let tmp = format!("{p}.tmp");
    let ok = std::fs::File::create(&tmp).and_then(|mut f| { f.write_all(&out)?; f.sync_all() }).is_ok();
    if ok { let _ = std::fs::rename(tmp, p); }
}
fn path() -> String { format!("{}\\clipx.bin", std::env::var("APPDATA").unwrap_or(".".into())) }

unsafe fn open(h: HWND) -> bool {
    for _ in 0..10 { if OpenClipboard(h) != 0 { return true; } std::thread::sleep(std::time::Duration::from_millis(5)); }
    false
}
unsafe fn read(h: HWND) -> Option<(u32, Vec<u8>)> {
    // Bỏ qua mật khẩu từ các trình quản lý mật khẩu
    let skip = RegisterClipboardFormatW(wide("ExcludeClipboardContentFromMonitorProcessing").as_ptr());
    if IsClipboardFormatAvailable(skip) != 0 || !open(h) { return None; }
    let mut r = None;
    for f in [HDROP, TEXT, DIB] {
        let m = GetClipboardData(f);
        if m.is_null() { continue; }
        let n = GlobalSize(m);
        let p = GlobalLock(m) as *const u8;
        if !p.is_null() {
            if n > 0 && n < 32_000_000 { r = Some((f, std::slice::from_raw_parts(p, n).to_vec())); }
            GlobalUnlock(m);
        }
        break;
    }
    CloseClipboard();
    r
}
unsafe fn write(h: HWND, x: &Item) -> bool {
    if !open(h) { return false; }
    let data = if x.kind == DIB { images::load(&x.data) } else { x.data.clone() };
    if data.is_empty() { CloseClipboard(); return false; }
    EmptyClipboard();
    let m = GlobalAlloc(GMEM_MOVEABLE, data.len());
    let mut ok = false;
    if !m.is_null() {
        let p = GlobalLock(m) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(m);
            ok = !SetClipboardData(x.kind, m).is_null();
        }
        if !ok { GlobalFree(m); }
    }
    CloseClipboard();
    ok
}
unsafe fn key(vk: u16, up: bool) {
    let mut i: INPUT = std::mem::zeroed();
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    SendInput(1, &i, std::mem::size_of::<INPUT>() as i32);
}
// Chiếm Win+V của Windows bằng hook bàn phím
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let k = &*(l as *const KBDLLHOOKSTRUCT);
        let down = w as u32 == WM_KEYDOWN || w as u32 == WM_SYSKEYDOWN;
        let win = GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0;
        if down && k.vkCode == 'V' as u32 && win && k.flags & LLKHF_INJECTED == 0 {
            key(0xE8, false); key(0xE8, true); // ngăn Start menu bật lên
            PostMessageW(MAIN.load(SeqCst) as HWND, TOGGLE, 0, 0);
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe fn toggle(h: HWND) {
    if IsWindowVisible(h) != 0 { ShowWindow(h, SW_HIDE); return; }
    let prev = GetForegroundWindow();
    let (w, hh) = APP.with_borrow_mut(|a| { a.prev = prev as isize; a.query.clear(); a.all = false; a.confirm = 0; a.tip = 0; a.set_tab(0); apply(a); metrics(a); (a.s(a.w), a.s(a.h)) });
    let mut c = POINT { x: 0, y: 0 };
    GetCursorPos(&mut c);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mut mi);
    let r = mi.rcWork;
    let (px, py) = if APP.with_borrow(|a| a.cfg[8] == 1) { ((r.left + r.right - w) / 2, (r.top + r.bottom - hh) / 2) } else { (c.x.min(r.right - w).max(r.left), c.y.min(r.bottom - hh).max(r.top)) };
    SetWindowPos(h, HWND_TOPMOST, px, py, w, hh, SWP_SHOWWINDOW);
    SetForegroundWindow(h);
    APP.with_borrow_mut(|a| {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        a.pos = (r.left, r.top); a.slide = if a.cfg[6] == 1 { a.s(14) } else { 0 }; a.scroll = 0.0; a.tabx = 0.0; a.fab = 0.0; a.hot = 0;
    });
    SetTimer(h, 1, 500, None);
    SetTimer(h, 2, 15, None);
    InvalidateRect(h, null(), 0);
}
// mode: 0 dán, C chỉ sao chép, U IN HOA, L chữ thường, T cắt khoảng trắng
unsafe fn paste(h: HWND, row: usize, mode: u8) {
    let Some((mut x, prev)) = APP.with_borrow(|a| a.view().get(row).map(|&i| (a.items[i].clone(), a.prev))) else { return };
    let mode = if mode == 0 && APP.with_borrow(|a| a.cfg[3] == 0) { b'C' } else { mode };
    if x.kind == TEXT {
        let t = match mode { b'U' => Some(x.text.to_uppercase()), b'L' => Some(x.text.to_lowercase()), b'T' => Some(x.text.trim().to_string()), _ => None };
        if let Some(t) = t { x.data = wide(&t).iter().flat_map(|c| c.to_le_bytes()).collect(); }
    }
    send(h, &x, prev, mode);
}
unsafe fn send(h: HWND, x: &Item, prev: isize, mode: u8) {
    if !write(h, x) { return; }
    ShowWindow(h, SW_HIDE);
    if mode == b'C' { return; }
    SetForegroundWindow(prev as HWND);
    key(VK_CONTROL, false); key('V' as u16, false); key('V' as u16, true); key(VK_CONTROL, true);
}
unsafe fn paste_emoji(h: HWND, i: usize) {
    let Some((e, prev, paste)) = APP.with_borrow(|a| emoji_list(&a.query).get(i).map(|e| (e.0, a.prev, a.cfg[3] == 1))) else { return };
    let x = item(TEXT, false, wide(e).iter().flat_map(|c| c.to_le_bytes()).collect());
    send(h, &x, prev, if paste { 0 } else { b'C' });
}
// Ctrl+A/C/X/V và Delete cho ô tìm kiếm, trả về true nếu đã xử lý phím
unsafe fn search_key(h: HWND, vk: u16, ctrl: bool) -> bool {
    let (all, query) = APP.with_borrow(|a| (a.all, a.query.clone()));
    let clear_query = |a: &mut App| { a.query.clear(); a.all = false; a.sel = 0; a.top = 0; };
    match vk {
        0x41 if ctrl => edit(h, |a| a.all = !a.query.is_empty()),
        0x43 | 0x58 if ctrl && all => {
            write(h, &item(TEXT, false, query.iter().chain([&0]).flat_map(|c| c.to_le_bytes()).collect()));
            if vk == 0x58 { edit(h, clear_query); }
        }
        0x56 if ctrl => if let Some((TEXT, data)) = read(h) {
            let pasted = item(TEXT, false, data).text;
            edit(h, |a| {
                if a.all { clear_query(a); }
                a.query.extend(pasted.lines().next().unwrap_or("").encode_utf16().take(200));
                a.sel = 0; a.top = 0;
            });
        },
        VK_DELETE if all => edit(h, clear_query),
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END if all => { edit(h, |a| a.all = false); return false; }
        _ => return false,
    }
    true
}
unsafe fn open_link(h: HWND) {
    let url = APP.with_borrow(|a| a.view().get(a.sel).map(|&i| &a.items[i]).filter(|x| x.text.starts_with("http://") || x.text.starts_with("https://")).map(|x| wide(x.text.trim())));
    if let Some(u) = url { ShowWindow(h, SW_HIDE); ShellExecuteW(h, wide("open").as_ptr(), u.as_ptr(), null(), null(), SW_SHOWNORMAL); }
}
unsafe fn registry(sub: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = ([0u32; 256], 1024u32);
    (RegGetValueW(HKEY_CURRENT_USER, wide(sub).as_ptr(), wide(name).as_ptr(), RRF_RT_ANY, null_mut(), v.as_mut_ptr() as _, &mut n) == 0).then_some(v[0])
}
unsafe fn autostart(on: bool) {
    let (k, n) = (wide(RUN), wide("ClipX"));
    if !on { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()); return; }
    let Ok(exe) = std::env::current_exe() else { return };
    let v = wide(&format!("\"{}\"", exe.display()));
    RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32);
}
unsafe fn menu(h: HWND, items: &[(usize, &str, &str)]) -> usize {
    let (pal, scale, fonts) = APP.with_borrow_mut(|a| { a.modal = true; (palette(a), a.scale, a.fonts) });
    let id = ui::popup(h, items, pal, scale, fonts);
    APP.with_borrow_mut(|a| a.modal = false);
    if IsWindowVisible(h) != 0 { SetForegroundWindow(h); }
    id
}
// Mở hộp xác nhận, chỉ xoá khi người dùng đồng ý
unsafe fn clear(h: HWND, all: bool) {
    if IsWindowVisible(h) == 0 { toggle(h); }
    edit(h, |a| a.confirm = if all { 2 } else { 1 });
}
unsafe fn answer(h: HWND, yes: bool) {
    edit(h, |a| {
        if yes { let all = a.confirm == 2; a.items.retain(|x| !all && x.pin); images::sweep(&a.items); a.save(); }
        a.confirm = 0;
    });
}
unsafe fn open_page(h: HWND, tab: usize) {
    if IsWindowVisible(h) == 0 { toggle(h); }
    edit(h, |a| a.set_tab(tab));
}
unsafe fn tray_menu(h: HWND) {
    let paused = APP.with_borrow(|a| a.paused);
    let (glyph, pause) = if paused { ("\u{E768}", t("Tiếp tục theo dõi", "Resume")) } else { ("\u{E769}", t("Tạm dừng", "Pause")) };
    match menu(h, &[(0, "", "ClipX · Win+V"), (5, "\u{E8A7}", t("Mở ClipX", "Open ClipX")), (1, glyph, pause), (2, "\u{E713}", t("Cài đặt", "Settings")),
        (6, "\u{E946}", t("Giới thiệu", "About")), (3, "\u{E74D}", t("Xoá lịch sử", "Clear history")), (4, "\u{E7E8}", t("Thoát", "Exit"))]) {
        1 => APP.with_borrow_mut(|a| a.paused = !a.paused),
        2 => open_page(h, 6),
        3 => clear(h, false),
        4 => { DestroyWindow(h); }
        5 => open_page(h, 0),
        6 => open_page(h, 7),
        _ => {}
    }
}
unsafe fn edit(h: HWND, f: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|a| { f(a); a.clamp(); });
    InvalidateRect(h, null(), 0);
}
fn remove(a: &mut App) { if let Some(&i) = a.view().get(a.sel) { a.items.remove(i); images::sweep(&a.items); a.save(); } }
fn pin(a: &mut App) { if let Some(&i) = a.view().get(a.sel) { a.items[i].pin ^= true; a.save(); } }
#[track_caller]
unsafe fn text(dc: HDC, font: isize, s: &str, mut r: RECT, color: u32, flags: u32) {
    LINE.store(std::panic::Location::caller().line() as isize, SeqCst);
    // DrawTextW với chuỗi rỗng sẽ đọc con trỏ treo của Vec rỗng => crash
    if s.is_empty() { return; }
    SelectObject(dc, font as HGDIOBJ);
    // Luôn có ký tự 0 kết thúc và chừa chỗ, phòng khi Windows đọc/ghi quá độ dài
    let mut t: Vec<u16> = s.encode_utf16().take(300).collect();
    let len = t.len() as i32;
    t.extend([0; 8]);
    SetTextColor(dc, color);
    DrawTextW(dc, t.as_mut_ptr(), len, &mut r, flags | DT_NOPREFIX);
}
#[track_caller]
unsafe fn image(dc: HDC, d: &[u8], r: RECT) {
    LINE.store(std::panic::Location::caller().line() as isize, SeqCst);
    if d.len() < 40 { return; }
    let n = |o: usize| i32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let (hs, w, h) = (n(0) as usize, n(4), n(8).abs());
    let bits = u16::from_le_bytes([d[14], d[15]]);
    let mut colors = n(32) as usize;
    if colors == 0 && bits <= 8 { colors = 1 << bits; }
    let off = hs + if hs == 40 && n(16) == 3 { 12 } else { 0 } + colors * 4;
    if w <= 0 || h <= 0 || off >= d.len() || (d.len() - off) < ((w as usize * bits as usize + 31) / 32 * 4) * h as usize { return; }
    let dh = r.bottom - r.top;
    let dw = (w as i64 * dh as i64 / h as i64).min((r.right - r.left) as i64) as i32;
    SetStretchBltMode(dc, HALFTONE);
    StretchDIBits(dc, r.left, r.top, dw, dh, 0, 0, w, h, d[off..].as_ptr() as _, d.as_ptr() as _, DIB_RGB_COLORS, SRCCOPY);
}
unsafe fn paint(h: HWND) { ui::buffered(h, |dc, c| APP.with_borrow(|a| { draw(a, dc, c); views::overlay(a, dc, c); })); }
unsafe fn solid(dc: HDC, r: RECT, color: u32) { let b = CreateSolidBrush(color); FillRect(dc, &r, b); DeleteObject(b); }
unsafe fn draw(a: &App, dc: HDC, c: RECT) {
    let [bg, card, hi, fg, sub, acc] = palette(a);
    let s = |v: i32| a.s(v);
    let rc = |x, y, r, b| RECT { left: s(x), top: s(y), right: s(r), bottom: s(b) };
    let [main, small, icon, _] = a.fonts;
    let glow = a.glow / 100.0;
    let shade = |on: bool, base: u32| if on { mix(base, hi, glow) } else { base };
    let center = ONE | DT_CENTER;
    let off = a.scroll as i32;
    let view = if a.tab < 6 && a.tab != 3 { a.view() } else { Vec::new() };
    let (w, h) = (a.w, a.h);
    let until = std::time::Instant::now() + std::time::Duration::from_millis(8);
    solid(dc, c, bg);
    SetBkMode(dc, TRANSPARENT as _);
    if a.tab == 3 {
        let list = emoji_list(&a.query);
        let (cols, cell) = (a.cols(), a.cell());
        let first = (off / 46) as usize * cols;
        for i in first..list.len().min(first + cols * (h / 46) as usize) {
            let (x, y) = (12 + (i % cols) as i32 * cell, 122 + (i / cols) as i32 * 46 - off);
            let r = rc(x, y, x + 45, y + 44);
            if i == a.hover || (a.keys && i == a.sel) { let f = shade(true, bg); ui::round(dc, r, f, if a.keys && i == a.sel { acc } else { f }, s(12)); }
            ui::emoji(dc, list[i].0, r, s(24), until);
        }
        if list.is_empty() { text(dc, main, t("Không tìm thấy emoji", "No emoji found"), rc(10, 200, w - 10, 240), sub, center); }
    } else if a.tab == 6 {
        views::settings(a, dc);
    } else if a.tab == 7 {
        views::about(a, dc);
    } else {
        for (row, &i) in view.iter().enumerate().skip((off / 84) as usize).take(a.rows() + 2) {
            let y = 122 + row as i32 * 84 - off;
            let x = &a.items[i];
            let chosen = a.keys && row == a.sel;
            let on = chosen || row == a.hover;
            let f = shade(on, card);
            ui::round(dc, rc(10, y, w - 10, y + 78), f, if chosen { acc } else { mix(f, fg, 0.06) }, s(14));
            let (kind, meta) = match x.kind {
                DIB if x.data.len() >= 12 => {
                    let n = |o: usize| i32::from_le_bytes(x.data[o..o + 4].try_into().unwrap()).unsigned_abs();
                    ("\u{EB9F}", format!("{}×{}", n(4), n(8)))
                }
                HDROP => ("\u{E8A5}", x.text.lines().count().to_string()),
                _ => (if x.text.starts_with("http") { "\u{E71B}" } else { "\u{E8D2}" }, x.text.chars().count().to_string()),
            };
            text(dc, icon, kind, rc(20, y + 4, 40, y + 26), acc, ONE);
            let meta = if row < 9 { format!("{meta}  ·  Ctrl+{}", row + 1) } else { meta };
            text(dc, small, &meta, rc(42, y + 5, w - 80, y + 25), sub, ONE);
            for (zone, px, glyph, show) in [(20, w - 76, if x.pin { "\u{E840}" } else { "\u{E718}" }, on || x.pin), (21, w - 46, "\u{E74D}", on)] {
                if !show { continue; }
                if row == a.hover && a.hot == zone { let h = mix(f, fg, 0.12); ui::round(dc, rc(px + 2, y + 3, px + 28, y + 29), h, h, s(8)); }
                text(dc, icon, glyph, rc(px, y + 4, px + 30, y + 28), if zone == 20 && x.pin { acc } else { sub }, center);
            }
            let inner = rc(20, y + 28, w - 20, y + 72);
            if x.kind == DIB { images::thumbnail(dc, &x.data, inner); }
            else { text(dc, main, x.text.trim_start(), inner, fg, DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL | DT_EXPANDTABS); }
        }
        if view.is_empty() { text(dc, main, t("Không có mục nào", "Nothing here"), rc(10, 200, w - 10, 240), sub, center); }
    }
    // Che phần danh sách cuộn lấn lên đầu và xuống đáy
    solid(dc, rc(0, 0, w, if a.tab >= 6 { 44 } else { 120 }), bg);
    solid(dc, rc(0, h - 6, w, h), bg);
    DrawIconEx(dc, s(12), s(12), a.icon as HICON, s(24), s(24), 0, null_mut(), DI_NORMAL);
    text(dc, main, if a.tab == 7 { t("Giới thiệu", "About") } else if a.tab == 6 { t("Cài đặt", "Settings") } else if a.paused { t("Đang tạm dừng", "Paused") } else { "ClipX" }, rc(44, 8, 300, 40), fg, ONE);
    for (zone, x, glyph) in [(1, a.w - 72, "\u{E80F}"), (2, a.w - 40, "\u{E713}")] {
        if a.hot == zone { let h = shade(true, bg); ui::round(dc, rc(x, 9, x + 30, 39), h, h, s(10)); }
        text(dc, icon, glyph, rc(x, 8, x + 30, 40), if (zone == 2 && a.tab >= 6) || (zone == 1 && a.tab == 0) { acc } else { sub }, center);
    }
    if a.tab < 6 {
        ui::round(dc, rc(10, 44, w - 10, 80), card, if a.query.is_empty() { hi } else { acc }, s(12));
        text(dc, icon, "\u{E721}", rc(18, 44, 40, 80), sub, ONE);
        let q = String::from_utf16_lossy(&a.query);
        let caret = if a.blink { "|" } else { "" };
        if q.is_empty() { text(dc, main, caret, rc(44, 44, 50, 80), fg, ONE); text(dc, main, if a.tab == 3 { t("Tìm emoji…", "Search emoji…") } else { t("Gõ để tìm…", "Type to search…") }, rc(50, 44, w - 20, 80), sub, ONE); }
        else if a.all {
            // Tô nền phần chữ đang được chọn
            SelectObject(dc, main as HGDIOBJ);
            let mut size = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, a.query.as_ptr(), a.query.len() as i32, &mut size);
            let mark = mix(card, acc, 0.45);
            ui::round(dc, RECT { left: s(45), top: s(51), right: (s(47) + size.cx).min(s(w - 18)), bottom: s(73) }, mark, mark, s(4));
            text(dc, main, &q, rc(46, 44, w - 20, 80), fg, ONE);
        }
        else { text(dc, main, &format!("{q}{caret}"), rc(46, 44, w - 20, 80), fg, ONE); }
        let x = a.tabx as i32 + 10;
        if a.hot >= 10 && a.hot < 16 { let hx = 10 + (a.hot - 10) as i32 * ((w - 20) / 6); let h = mix(bg, hi, glow * 0.6); ui::round(dc, rc(hx + 4, 86, hx + (w - 20) / 6 - 4, 114), h, h, s(12)); }
        ui::round(dc, rc(x + 4, 86, x + (w - 20) / 6 - 4, 114), hi, hi, s(12));
        ui::round(dc, rc(x + (w - 20) / 12 - 9, 113, x + (w - 20) / 12 + 10, 117), acc, acc, s(4));
        for (i, glyph) in ["\u{E8FD}", "\u{E718}", "\u{E8D2}", "\u{E76E}", "\u{EB9F}", "\u{E8A5}"].iter().enumerate() {
            let x = 10 + i as i32 * ((w - 20) / 6);
            text(dc, icon, glyph, rc(x, 86, x + (w - 20) / 6, 114), if i == a.tab { fg } else { sub }, center);
        }
    }
    let (total, rows) = a.page();
    if total > rows && a.tab != 7 {
        let (top, rh) = match a.tab { 3 => (122, 46), 6 => (46, 52), _ => (122, 84) };
        let area = h - 12 - top;
        let len = (area * rows as i32 / total as i32).max(24);
        let y = top + ((area - len) * off / ((total - rows) as i32 * rh)).clamp(0, area - len);
        ui::round(dc, rc(w - 7, y, w - 2, y + len), sub, sub, s(5));
    }
    if a.tab < 7 {
        if a.fab > 1.0 {
            let k = a.fab / 100.0;
            let y = a.h - 56 + ((1.0 - k) * 16.0) as i32;
            let f = mix(bg, if a.hot == 3 { mix(acc, 0xffffff, 0.25) } else { acc }, k);
            ui::round(dc, rc(a.w - 60, y, a.w - 18, y + 42), f, f, s(42));
            text(dc, icon, "\u{E74A}", rc(a.w - 60, y, a.w - 18, y + 42), mix(f, bg, k), center);
        }
    }
}
// Vùng bấm đang trỏ vào: 1 xoá, 2 cài đặt, 3 lên đầu, 1x tab, 20 ghim, 21 xoá mục
fn zone(a: &App, x: i32, y: i32, i: usize) -> u8 {
    if y < 42 { return if x >= a.w - 40 { 2 } else if x >= a.w - 72 { 1 } else { 0 }; }
    if a.tab == 7 { return 0; }
    if a.fab > 50.0 && x >= a.w - 60 && x < a.w - 18 && y >= a.h - 56 && y < a.h - 14 { return 3; }
    if a.tab == 6 { return 0; }
    if (86..118).contains(&y) { return 10 + ((x - 10) / ((a.w - 20) / 6)).clamp(0, 5) as u8; }
    if a.tab == 3 || i == NONE || y - (122 + (i as i32 - a.top as i32) * 84) >= 30 { return 0; }
    match x - (a.w - 400) { 324..=353 => 20, 354..=383 => 21, _ => 0 }
}
// Một khung hình animation, trả về true nếu có gì thay đổi
fn tick(a: &mut App) -> bool {
    let k = if a.cfg[6] == 1 { 0.35 } else { 1.0 };
    let ease = |v: &mut f32, to: f32| { if *v == to { return false; } *v += (to - *v) * k; if (to - *v).abs() < 0.8 { *v = to; } true };
    let h = match a.tab { 3 => 46, 6 => 52, _ => 84 };
    let fab = if a.top >= 2 && a.tab < 7 { 100.0 } else { 0.0 };
    let pointing = a.hot != 0 || (a.tab == 3 && a.hover != NONE);
    let tip = pointing && a.tip < 26;
    if tip { a.tip += 1; }
    ease(&mut a.scroll, (a.top * h) as f32) | ease(&mut a.tabx, (a.tab.min(5) as i32 * ((a.w - 20) / 6)) as f32) | ease(&mut a.glow, 100.0) | ease(&mut a.fab, fab) | (tip && a.tip == 26) | ui::PENDING.swap(false, SeqCst)
}
// Toạ độ chuột (logic 96 DPI) và mục đang trỏ vào
fn hit(a: &App, l: LPARAM) -> (i32, i32, usize) {
    let (x, y) = ((l as i16 as i32) * 96 / a.scale, ((l >> 16) as i16 as i32) * 96 / a.scale);
    let i = match a.tab {
        6 if y >= 46 => { let i = a.top + ((y - 46) / 52) as usize; if i < views::SET.len() && views::SET[i].0 != 0 { i } else { NONE } }
        3 if y >= 122 && x >= 12 && x < 12 + a.cols() as i32 * a.cell() => { let i = (a.top + ((y - 122) / 46) as usize) * a.cols() + ((x - 12) / a.cell()) as usize; if i < emoji_list(&a.query).len() { i } else { NONE } }
        3 | 6 | 7 => NONE,
        _ if y >= 122 && x < a.w - 10 => { let i = a.top + ((y - 122) / 84) as usize; if i < a.view().len() { i } else { NONE } }
        _ => NONE,
    };
    (x, y, i)
}
fn drag(a: &mut App, l: LPARAM) {
    let y = hit(a, l).1;
    let (n, r) = a.page();
    let area = a.h - 134;
    a.top = ((y - 122).clamp(0, area) as usize * n.saturating_sub(r) + area as usize / 2) / area as usize;
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ctrl = || GetKeyState(VK_CONTROL as i32) < 0;
    let sel = || APP.with_borrow(|a| a.sel);
    let tab = || APP.with_borrow(|a| a.tab);
    match m {
        TOGGLE => toggle(h),
        WM_PAINT => paint(h),
        WM_ACTIVATE if w & 0xffff == 0 => { if !APP.with_borrow(|a| a.modal) { ShowWindow(h, SW_HIDE); } }
        // Cửa sổ vừa ẩn, hoặc vừa nhận dữ liệu mới: 1,5 giây sau thì giải phóng
        WM_SHOWWINDOW if w == 0 => { SetTimer(h, 3, 1500, None); }
        WM_TIMER => {
            if w == 3 {
                KillTimer(h, 3);
                if IsWindowVisible(h) == 0 { KillTimer(h, 1); KillTimer(h, 2); images::release(); }
                return 0;
            }
            if IsWindowVisible(h) == 0 { if w == 2 { KillTimer(h, 2); } return 0; }
            if w == 1 { edit(h, |a| a.blink = !a.blink); return 0; }
            let (dirty, mv) = APP.with_borrow_mut(|a| {
                let mv = (a.slide > 0).then(|| { a.slide = a.slide * 2 / 3; (a.pos.0, a.pos.1 + a.slide) });
                (tick(a), mv)
            });
            if let Some((x, y)) = mv { SetWindowPos(h, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
            if dirty { InvalidateRect(h, null(), 0); }
        }
        0x02A3 => edit(h, |a| { a.hover = NONE; a.hot = 0; }),
        WM_SETCURSOR => {
            let mut c = POINT { x: 0, y: 0 };
            GetCursorPos(&mut c); ScreenToClient(h, &mut c);
            let search = APP.with_borrow(|a| a.tab < 6 && c.x >= a.s(10) && c.x < a.s(a.w - 10) && c.y >= a.s(44) && c.y < a.s(80));
            let hand = APP.with_borrow(|a| a.hot != 0 || a.hover != NONE);
            SetCursor(LoadCursorW(null_mut(), if search { IDC_IBEAM } else if hand { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_CLIPBOARDUPDATE => if !APP.with_borrow(|a| a.paused) {
            if IsWindowVisible(h) == 0 { SetTimer(h, 3, 1500, None); } if let Some((k, d)) = read(h) { edit(h, |a| if k != DIB || a.cfg[4] == 1 { a.add(k, d); a.save(); }) } },
        WM_CHAR => edit(h, |a| {
            if a.confirm != 0 { return; }
            let c = w as u16;
            if c != 8 && (c < 32 || c == 127) { return; }
            if a.tab >= 6 { a.set_tab(0); }
            if a.all { a.query.clear(); a.all = false; }
            if c == 8 { a.query.pop(); } else { a.query.push(c); }
            a.sel = 0; a.top = 0; a.keys = true;
        }),
        WM_KEYDOWN if APP.with_borrow(|a| a.confirm != 0) => match w as u16 { VK_RETURN => answer(h, true), VK_ESCAPE => answer(h, false), _ => {} },
        WM_KEYDOWN if APP.with_borrow(|a| a.confirm == 0 && a.tab < 6) && search_key(h, w as u16, ctrl()) => {}
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => if tab() >= 6 { edit(h, |a| a.set_tab(if a.tab == 7 { 6 } else { 0 })) } else { ShowWindow(h, SW_HIDE); },
            VK_UP => edit(h, |a| a.step(-1)),
            VK_DOWN => edit(h, |a| a.step(1)),
            VK_PRIOR => edit(h, |a| a.step(-(APP.with_borrow(|a| a.rows()) as isize))),
            VK_NEXT => edit(h, |a| a.step(APP.with_borrow(|a| a.rows()) as isize)),
            VK_LEFT => edit(h, |a| a.set_tab((a.tab + 5) % 6)),
            VK_RIGHT | VK_TAB => edit(h, |a| a.set_tab((a.tab + 1) % 6)),
            VK_RETURN => match tab() { 6 => views::click(h, sel(), 0), 7 => {} 3 => paste_emoji(h, sel()), _ => paste(h, sel(), 0) },
            VK_DELETE if ctrl() => clear(h, GetKeyState(VK_SHIFT as i32) < 0),
            _ if matches!(tab(), 3 | 6 | 7) => {}
            VK_DELETE => edit(h, remove),
            0x50 if ctrl() => edit(h, pin),
            0x4F if ctrl() => open_link(h),
            k @ (0x43 | 0x55 | 0x4C | 0x54) if ctrl() => paste(h, sel(), k as u8),
            k @ 0x31..=0x39 if ctrl() => paste(h, (k - 0x31) as usize, 0),
            _ => {}
        },
        WM_MOUSEWHEEL => { let up = (w >> 16) as i16 > 0; edit(h, |a| { let n = if a.tab == 3 { 3 } else { 1 };
            a.top = if up { a.top.saturating_sub(n) } else { a.top + n }; a.hover = NONE; a.keys = false; }) }
        WM_MOUSEMOVE => if APP.with_borrow(|a| a.drag) { edit(h, |a| drag(a, l)) }
            else {
                let mut e = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut e);
                let (i, z) = APP.with_borrow(|a| { let (x, y, i) = hit(a, l); (i, zone(a, x, y, i)) });
                if APP.with_borrow(|a| a.confirm == 0 && (i != a.hover || z != a.hot)) { edit(h, |a| { a.tip = 0; a.hover = i; a.hot = z; a.glow = 0.0; a.keys = false; }) }
            },
        WM_LBUTTONDOWN => if APP.with_borrow(|a| { let (x, y, _) = hit(a, l); a.tab < 6 && x >= a.w - 10 && y >= 122 }) { SetCapture(h); edit(h, |a| { a.drag = true; drag(a, l) }) },
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            if APP.with_borrow(|a| a.drag) { ReleaseCapture(); edit(h, |a| a.drag = false); return 0; }
            let (x, y, i) = APP.with_borrow(|a| hit(a, l));
            if APP.with_borrow(|a| a.confirm != 0) {
                let (x, y) = APP.with_borrow(|a| (x - (a.w - 400) / 2, y - (a.h - 548) / 2));
                if (296..334).contains(&y) && (204..344).contains(&x) { answer(h, true) }
                else if !(36..364).contains(&x) || !(180..352).contains(&y) || ((296..334).contains(&y) && (56..196).contains(&x)) { answer(h, false) }
                return 0;
            }
            edit(h, |a| { a.tip = 0; a.all = false; });
            if tab() == 7 && y >= 44 { views::about_click(h, y) }
            else if APP.with_borrow(|a| zone(a, x, y, i) == 3) { edit(h, |a| { a.top = 0; a.sel = 0; a.hover = NONE; }) }
            else if y < 42 && x >= APP.with_borrow(|a| a.w - 40) { edit(h, |a| a.set_tab(if a.tab >= 6 { 0 } else { 6 })) }
            else if y < 42 && x >= APP.with_borrow(|a| a.w - 72) { edit(h, |a| { a.set_tab(0); a.query.clear(); }) }
            else if tab() < 6 && (86..118).contains(&y) { edit(h, |a| a.set_tab(((x - 10) / ((a.w - 20) / 6)).clamp(0, 5) as usize)) }
            else if i != NONE {
                match tab() {
                    6 => views::click(h, i, x),
                    3 => paste_emoji(h, i),
                    _ => {
                        let top = APP.with_borrow(|a| y - (122 + (i as i32 - a.top as i32) * 84) < 30);
                        edit(h, |a| a.sel = i);
                        if m == WM_RBUTTONUP || (top && APP.with_borrow(|a| (324..354).contains(&(x - (a.w - 400))))) { edit(h, pin) }
                        else if m == WM_MBUTTONUP || (top && x >= APP.with_borrow(|a| a.w - 46)) { edit(h, remove) }
                        else { paste(h, i, 0) }
                    }
                }
            }
        }
        TRAY if l as u32 == WM_RBUTTONUP => tray_menu(h),
        TRAY if l as u32 == WM_LBUTTONUP => toggle(h),
        WM_ENDSESSION | WM_DESTROY => {
            let out = APP.with_borrow(|a| a.bytes());
            flush(out, SEQ.fetch_add(1, SeqCst) + 1);
            if m == WM_DESTROY { PostQuitMessage(0); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
fn main() {
    std::panic::set_hook(Box::new(|i| log(i.to_string())));
    unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide("ClipXWindow");
        if !FindWindowW(class.as_ptr(), null()).is_null() { return; }
        let inst = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc); wc.hInstance = inst; wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 380, 540, null_mut(), null_mut(), inst, null());
        MAIN.store(h as isize, SeqCst);
        let round: u32 = 2;
        DwmSetWindowAttribute(h, 33 as _, &round as *const _ as _, 4);
        APP.with_borrow_mut(|a| {
            a.cfg = [0, 0, 1, 1, 1, 0, 1, 1, 0, 1, 1, 1, 1];
            if let Ok(v) = std::fs::read(path().replace(".bin", ".cfg")) { for (d, s) in a.cfg.iter_mut().zip(v) { *d = s; } }
            apply(a);
            metrics(a);
            a.load();
            images::sweep(&a.items);
            a.save();
        });
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = h; n.uID = 1; n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP; n.uCallbackMessage = TRAY;
        n.hIcon = app_icon(GetSystemMetrics(SM_CXSMICON));
        SetTimer(h, 3, 2000, None); // thu gọn RAM sau khi khởi động
        for (d, s) in n.szTip.iter_mut().zip(wide("ClipX (Win+V)")) { *d = s; }
        Shell_NotifyIconW(NIM_ADD, &n);
        AddClipboardFormatListener(h);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), inst, 0);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        Shell_NotifyIconW(NIM_DELETE, &n);
    }
}
