// Trang cài đặt, giới thiệu, tooltip và hộp xác nhận
use super::*;

// (loại, ô cfg, icon, tiếng Việt, tiếng Anh). Loại: 0 tiêu đề, 1 công tắc, 2 lựa chọn, 3 màu, 4 nút
pub const SET: [(u8, usize, &str, &str, &str); 16] = [
    (0, 0, "", "CHUNG", "GENERAL"), (1, 99, "\u{E7E8}", "Khởi động cùng Windows", "Start with Windows"), (1, 3, "\u{E77F}", "Tự dán khi chọn", "Paste on select"), (2, 8, "\u{E7F4}", "Vị trí mở", "Open at"),
    (0, 0, "", "GIAO DIỆN", "APPEARANCE"), (2, 1, "\u{E793}", "Chủ đề", "Theme"), (3, 5, "\u{E790}", "Màu nhấn", "Accent"), (2, 0, "\u{E774}", "Ngôn ngữ", "Language"), (1, 6, "\u{E916}", "Hiệu ứng", "Animations"), (1, 7, "\u{E946}", "Chú thích khi rê", "Tooltips"),
    (0, 0, "", "LỊCH SỬ", "HISTORY"), (2, 2, "\u{E81C}", "Số mục tối đa", "Limit"), (1, 4, "\u{EB9F}", "Lưu hình ảnh", "Save images"), (4, 1, "\u{E74D}", "Xoá lịch sử (giữ ghim)", "Clear (keep pinned)"), (4, 2, "\u{E7BA}", "Xoá tất cả", "Clear all"),
    (4, 3, "\u{E897}", "Giới thiệu ClipX", "About ClipX"),
];
// Màu nhấn (BGR): nền tối, nền sáng
pub const ACCENTS: [(u32, u32); 5] = [(0xffcd60, 0xc06700), (0xfa8ba7, 0xc0407a), (0xb472f4, 0x7a2fd0), (0x8fd66c, 0x2f7a0f), (0x3da5ff, 0x0f63c5)];
const REPO: &str = "https://github.com/minhtrong67";
fn options(cfg: usize) -> Vec<&'static str> {
    match cfg {
        0 => vec![t("Hệ thống", "System"), "Việt", "English"],
        1 => vec![t("Hệ thống", "System"), t("Tối", "Dark"), t("Sáng", "Light")],
        2 => vec!["200", "1000", "5000", "∞"],
        _ => vec![t("Con trỏ", "Cursor"), t("Giữa", "Center")],
    }
}
fn rc(a: &App, x: i32, y: i32, r: i32, b: i32) -> RECT { RECT { left: a.s(x), top: a.s(y), right: a.s(r), bottom: a.s(b) } }

pub unsafe fn settings(a: &App, dc: HDC) {
    let [_, card, hi, fg, sub, acc] = palette(a);
    let [main, small, icon, _] = a.fonts;
    for (i, &(kind, c, glyph, vi, en)) in SET.iter().enumerate() {
        let y = 46 + i as i32 * 52 - a.scroll as i32;
        if y < -10 || y > 548 { continue; }
        if kind == 0 { text(dc, small, t(vi, en), rc(a, 18, y + 18, 380, y + 46), acc, ONE); continue; }
        let f = if i == a.hover || (a.keys && i == a.sel) { mix(card, hi, a.glow / 100.0) } else { card };
        ui::round(dc, rc(a, 10, y, 390, y + 47), f, f, a.s(14));
        text(dc, icon, glyph, rc(a, 20, y, 46, y + 47), if kind == 4 && c == 2 { 0x6060ff } else { acc }, ONE);
        text(dc, main, t(vi, en), rc(a, 52, y, 250, y + 47), fg, ONE);
        match kind {
            1 => {
                let on = if c == 99 { registry(RUN, "ClipX").is_some() } else { a.cfg[c] == 1 };
                let track = if on { acc } else { f };
                ui::round(dc, rc(a, 334, y + 13, 376, y + 35), track, if on { acc } else { sub }, a.s(22));
                let k = if on { 357 } else { 337 };
                let dot = if on { f } else { sub };
                ui::round(dc, rc(a, k, y + 16, k + 16, y + 32), dot, dot, a.s(16));
            }
            2 => {
                let list = options(c);
                let w = 176 / list.len() as i32;
                ui::round(dc, rc(a, 202, y + 9, 382, y + 39), hi, hi, a.s(12));
                for (n, label) in list.iter().enumerate() {
                    let x = 204 + n as i32 * w;
                    let on = a.cfg[c] as usize == n;
                    if on { ui::round(dc, rc(a, x, y + 11, x + w, y + 37), acc, acc, a.s(10)); }
                    text(dc, small, label, rc(a, x, y + 11, x + w, y + 37), if on { card } else { fg }, ONE | DT_CENTER);
                }
            }
            3 => for (n, &(d, l)) in ACCENTS.iter().enumerate() {
                let x = 230 + n as i32 * 30;
                let col = if a.dark { d } else { l };
                if a.cfg[5] as usize == n { ui::round(dc, rc(a, x, y + 11, x + 26, y + 37), f, fg, a.s(26)); }
                ui::round(dc, rc(a, x + 4, y + 15, x + 22, y + 33), col, col, a.s(18));
            },
            _ => text(dc, icon, "\u{E76C}", rc(a, 350, y, 380, y + 47), sub, ONE | DT_CENTER),
        }
    }
}
// Bấm vào một dòng cài đặt, x = 0 nghĩa là dùng bàn phím (chuyển sang giá trị kế)
pub unsafe fn click(h: HWND, i: usize, x: i32) {
    let Some(&(kind, c, ..)) = SET.get(i) else { return };
    match kind {
        4 if c == 3 => edit(h, |a| a.set_tab(7)),
        4 => clear(h, c == 2),
        1 if c == 99 => autostart(registry(RUN, "ClipX").is_none()),
        1..=3 => edit(h, |a| {
            let n = match kind { 1 => 2, 3 => ACCENTS.len(), _ => options(c).len() };
            let next = (a.cfg[c] as usize + 1) % n;
            let pick = match kind {
                2 if x >= 204 => ((x - 204) / (176 / n as i32)).min(n as i32 - 1) as usize,
                3 if x >= 230 => (((x - 230) / 30) as usize).min(n - 1),
                1 => next,
                _ if x == 0 => next,
                _ => return,
            };
            a.cfg[c] = pick as u8;
            apply(a);
            let _ = std::fs::write(path().replace(".bin", ".cfg"), a.cfg);
        }),
        _ => {}
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn about(a: &App, dc: HDC) {
    let [_, card, hi, fg, sub, acc] = palette(a);
    let [main, small, icon, _] = a.fonts;
    let mid = ONE | DT_CENTER;
    DrawIconEx(dc, a.s(168), a.s(62), a.icon as HICON, a.s(64), a.s(64), 0, null_mut(), DI_NORMAL);
    text(dc, main, "ClipX", rc(a, 0, 134, 400, 156), fg, mid);
    text(dc, small, concat!("v", env!("CARGO_PKG_VERSION"), " · Rust + Win32"), rc(a, 0, 156, 400, 176), sub, mid);
    text(dc, small, t("Trình quản lý clipboard nhanh, nhẹ cho Windows", "A fast, light clipboard manager for Windows"), rc(a, 0, 180, 400, 200), sub, mid);
    ui::round(dc, rc(a, 10, 214, 390, 330), card, card, a.s(14));
    for (n, (k, v)) in [(t("Tác giả", "Author"), "gnort67 (minhtrong67)"), (t("Mở ClipX", "Open ClipX"), "Win + V"), (t("Số mục đã lưu", "Saved items"), &a.items.len().to_string()[..])].iter().enumerate() {
        let y = 222 + n as i32 * 34;
        text(dc, main, k, rc(a, 24, y, 200, y + 32), sub, ONE);
        text(dc, main, v, rc(a, 150, y, 376, y + 32), fg, ONE | DT_RIGHT);
    }
    for (n, (glyph, label)) in [("\u{E71B}", "GitHub"), ("\u{E8B7}", t("Thư mục dữ liệu", "Data folder"))].iter().enumerate() {
        let y = 342 + n as i32 * 52;
        ui::round(dc, rc(a, 10, y, 390, y + 44), hi, hi, a.s(14));
        text(dc, icon, glyph, rc(a, 24, y, 50, y + 44), acc, ONE);
        text(dc, main, label, rc(a, 56, y, 370, y + 44), fg, ONE);
    }
}
pub unsafe fn about_click(h: HWND, y: i32) {
    let target = match y { 342..=385 => REPO.to_string(), 394..=437 => path().replace("\\clipx.bin", ""), _ => return };
    ShowWindow(h, SW_HIDE);
    ShellExecuteW(h, wide("open").as_ptr(), wide(&target).as_ptr(), null(), null(), SW_SHOWNORMAL);
}
// Tooltip và hộp xác nhận, vẽ đè lên trên cùng
pub unsafe fn overlay(a: &App, dc: HDC, window: RECT) {
    let [bg, card, hi, fg, sub, acc] = palette(a);
    let [main, small, ..] = a.fonts;
    if a.confirm != 0 {
        ui::dim(dc, window);
        ui::round(dc, rc(a, 36, 180, 364, 352), card, hi, a.s(20));
        let all = a.confirm == 2;
        text(dc, main, if all { t("Xoá tất cả?", "Clear everything?") } else { t("Xoá lịch sử?", "Clear history?") }, rc(a, 56, 196, 344, 224), fg, ONE);
        text(dc, small, if all { t("Kể cả các mục đã ghim. Không thể hoàn tác.", "Includes pinned items. This cannot be undone.") } else { t("Mục đã ghim được giữ lại. Không thể hoàn tác.", "Pinned items are kept. This cannot be undone.") }, rc(a, 56, 232, 344, 280), sub, DT_WORDBREAK);
        ui::round(dc, rc(a, 56, 296, 196, 334), hi, hi, a.s(12));
        ui::round(dc, rc(a, 204, 296, 344, 334), 0x3c3cd1, 0x3c3cd1, a.s(12));
        text(dc, main, t("Huỷ", "Cancel"), rc(a, 56, 296, 196, 334), fg, ONE | DT_CENTER);
        text(dc, main, t("Xoá", "Delete"), rc(a, 204, 296, 344, 334), 0xffffff, ONE | DT_CENTER);
        return;
    }
    if a.cfg[7] == 0 || a.tip < 26 { return; }
    let tabs = [t("Tất cả", "All"), t("Đã ghim", "Pinned"), t("Văn bản", "Text"), "Emoji", t("Hình ảnh", "Images"), t("Tệp", "Files")];
    let card_y = 122 + a.hover as i32 * 84 - a.scroll as i32 + 30;
    let (label, x, y) = match a.hot {
        1 => (t("Xoá lịch sử", "Clear history"), 343, 42),
        2 => (t("Cài đặt", "Settings"), 375, 42),
        3 => (t("Lên đầu", "Scroll to top"), 361, 462),
        n @ 10..=15 => (tabs[n as usize - 10], 41 + (n as i32 - 10) * 63, 118),
        20 => (t("Ghim / bỏ ghim", "Pin / unpin"), 339, card_y),
        21 => (t("Xoá mục này", "Delete item"), 369, card_y),
        _ if a.tab == 3 && a.hover != NONE => {
            let Some(e) = emoji_list(&a.query).get(a.hover).copied() else { return };
            let y = 122 + (a.hover / 8) as i32 * 46 - a.scroll as i32;
            (e.1, 34 + (a.hover % 8) as i32 * 47, if y > 440 { y - 30 } else { y + 46 })
        }
        _ => return,
    };
    SelectObject(dc, small as HGDIOBJ);
    let w: Vec<u16> = label.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size);
    let width = size.cx + a.s(20);
    let left = (a.s(x) - width / 2).clamp(a.s(6), a.s(394) - width);
    let r = RECT { left, top: a.s(y), right: left + width, bottom: a.s(y + 26) };
    ui::round(dc, r, mix(fg, bg, 0.08), acc, a.s(10));
    text(dc, small, label, r, bg, ONE | DT_CENTER);
}
