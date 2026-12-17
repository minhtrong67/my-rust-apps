//! Liệt kê toàn bộ ổ NTFS qua FSCTL_ENUM_USN_DATA (cần quyền admin).
use std::{ffi::c_void, fs::File, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};

#[link(name = "kernel32")]
extern "system" {
    fn DeviceIoControl(h: *mut c_void, code: u32, inp: *const c_void, in_len: u32,
        out: *mut c_void, out_len: u32, ret: *mut u32, ov: *mut c_void) -> i32;
}

/// Gọn 16 byte/tệp, tên nằm chung một chuỗi: giảm đỉnh RAM khi quét.
pub struct Node { pub frn: u32, pub parent: u32, pub off: u32, pub len: u16, pub attrs: u8 }
pub const ROOT: u32 = 5;
const MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

pub fn scan(drive: char) -> Option<(Vec<Node>, String)> {
    let vol: File = std::fs::OpenOptions::new().read(true).share_mode(3)
        .open(format!(r"\\.\{drive}:")).ok()?;
    let mut input: [u64; 3] = [0, 0, i64::MAX as u64];
    let mut buf = vec![0u64; 32 * 1024]; // 256 KB, căn 8 byte
    let mut out = Vec::new();
    let mut names = String::new();
    loop {
        let mut got = 0u32;
        let ok = unsafe {
            DeviceIoControl(vol.as_raw_handle() as _, 0x000900b3, input.as_ptr() as _, 24,
                buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut got, std::ptr::null_mut())
        };
        if ok == 0 {
            // 38 = hết dữ liệu; lỗi khác thì dùng cách duyệt thư mục.
            return (std::io::Error::last_os_error().raw_os_error() == Some(38)).then_some((out, names));
        }
        if got <= 8 { return Some((out, names)); }
        input[0] = buf[0];
        let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, got as usize) };
        let u16_at = |p: usize| u16::from_le_bytes([b[p], b[p + 1]]);
        let u32_at = |p: usize| u32::from_le_bytes(b[p..p + 4].try_into().unwrap());
        let u64_at = |p: usize| u64::from_le_bytes(b[p..p + 8].try_into().unwrap());
        let mut p = 8;
        while p + 60 <= b.len() {
            let len = u32_at(p) as usize;
            if len == 0 || p + len > b.len() { break; }
            if u16_at(p + 4) == 2 {
                let (n, off) = (u16_at(p + 56) as usize, p + u16_at(p + 58) as usize);
                let wide: Vec<u16> = (0..n / 2).map(|i| u16_at(off + i * 2)).collect();
                let off = names.len();
                names.extend(char::decode_utf16(wide).map(|c| c.unwrap_or('?')));
                out.push(Node { frn: (u64_at(p + 8) & MASK) as u32, parent: (u64_at(p + 16) & MASK) as u32,
                    off: off as u32, len: (names.len() - off) as u16, attrs: u32_at(p + 52) as u8 });
            }
            p += len;
        }
    }
}
