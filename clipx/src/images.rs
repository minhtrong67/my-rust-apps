// Ảnh nằm trên đĩa, RAM chỉ giữ: 40 byte header + 8 byte mã băm + 8 byte dung lượng
use super::*;
use std::{collections::HashMap, hash::{DefaultHasher, Hash, Hasher}};
pub const REF: usize = 56;
thread_local!(static THUMBS: RefCell<HashMap<(Vec<u8>, i32, i32), isize>> = Default::default());

fn dir() -> String { path().replace(".bin", "-img") }
fn file(r: &[u8]) -> String { format!("{}\\{:016x}.dib", dir(), u64::from_le_bytes(r[40..48].try_into().unwrap())) }
pub fn size(r: &[u8]) -> usize { if r.len() == REF { u64::from_le_bytes(r[48..56].try_into().unwrap()) as usize } else { r.len() } }
// Ghi ảnh ra đĩa, trả về tham chiếu. Ghi lỗi thì giữ nguyên ảnh trong RAM
pub fn store(data: Vec<u8>) -> Vec<u8> {
    if data.len() <= REF { return data; }
    let mut hash = DefaultHasher::new();
    data.hash(&mut hash);
    let mut r = data[..40].to_vec();
    r.extend(hash.finish().to_le_bytes());
    r.extend((data.len() as u64).to_le_bytes());
    let _ = std::fs::create_dir_all(dir());
    if std::fs::write(file(&r), &data).is_ok() { r } else { data }
}
pub fn load(r: &[u8]) -> Vec<u8> { if r.len() == REF { std::fs::read(file(r)).unwrap_or_default() } else { r.to_vec() } }
// Xoá file ảnh không còn mục nào dùng tới
pub fn sweep(items: &[Item]) {
    let used: Vec<String> = items.iter().filter(|x| x.kind == DIB && x.data.len() == REF).map(|x| file(&x.data)).collect();
    for entry in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        let p = entry.path().to_string_lossy().into_owned();
        if !used.iter().any(|u| u.eq_ignore_ascii_case(&p)) { let _ = std::fs::remove_file(p); }
    }
}
// Vẽ ảnh thu nhỏ, mỗi ảnh chỉ đọc từ đĩa một lần cho tới khi cửa sổ đóng
pub unsafe fn thumbnail(dc: HDC, r: &[u8], area: RECT) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let bmp = THUMBS.with_borrow_mut(|t| *t.entry((r.to_vec(), w, h)).or_insert_with(|| {
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp);
        let all = RECT { left: 0, top: 0, right: w, bottom: h };
        // Nền trùng màu thẻ
        solid(mem, all, APP.with_borrow(|a| palette(a)[1]));
        image(mem, &load(r), all);
        SelectObject(mem, old); DeleteDC(mem);
        bmp as isize
    }));
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, bmp as _);
    // Chỉ chép phần có ảnh để không đè lên màu nền khi rê chuột
    let px = |o: usize| i32::from_le_bytes(r[o..o + 4].try_into().unwrap()).unsigned_abs().max(1) as i64;
    let shown = if r.len() >= 12 { (px(4) * h as i64 / px(8)).min(w as i64) as i32 } else { w };
    BitBlt(dc, area.left, area.top, shown, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old); DeleteDC(mem);
}
// Gọi khi cửa sổ đã ẩn: bỏ bộ đệm rồi trả RAM lại cho Windows
pub unsafe fn release() {
    THUMBS.with_borrow_mut(|t| for (_, b) in t.drain() { DeleteObject(b as _); });
    ui::release();
    SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
}
