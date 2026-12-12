//! Lời gọi Windows API nhỏ: RAM riêng của tiến trình và mô tả file .exe

/// "Private working set": con số cột Memory của Task Manager
#[cfg(windows)]
pub fn private_ws(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: handle được đóng ngay sau khi dùng
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let mut c: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
        let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        c.cb = cb;
        let ok = GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, cb);
        CloseHandle(h);
        (ok != 0).then_some(c.PrivateWorkingSetSize as u64)
    }
}

/// Trường trong version info của file .exe: FileDescription, CompanyName...
#[cfg(windows)]
pub fn file_info(path: &str, key: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let p = wide(path);
    // SAFETY: buffer đủ lớn theo GetFileVersionInfoSizeW; con trỏ trả về nằm trong buffer
    unsafe {
        let mut h = 0u32;
        let size = GetFileVersionInfoSizeW(p.as_ptr(), &mut h);
        if size == 0 { return None; }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(p.as_ptr(), 0, size, buf.as_mut_ptr() as *mut c_void) == 0 { return None; }
        let (mut ptr, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
        if VerQueryValueW(buf.as_ptr() as *const c_void, wide(r"\VarFileInfo\Translation").as_ptr(), &mut ptr, &mut len) == 0 || len < 4 {
            return None;
        }
        let t = *(ptr as *const [u16; 2]);
        let q = wide(&format!(r"\StringFileInfo\{:04x}{:04x}\{key}", t[0], t[1]));
        if VerQueryValueW(buf.as_ptr() as *const c_void, q.as_ptr(), &mut ptr, &mut len) == 0 || len == 0 { return None; }
        let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        Some(String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string())
    }
}

pub fn file_description(path: &str) -> Option<String> { file_info(path, "FileDescription") }

/// Chế độ hiệu quả: ưu tiên thấp nhất và bật EcoQoS
#[cfg(windows)]
pub fn efficiency(pid: u32) -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    // SAFETY: handle được đóng ngay sau khi dùng
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() { return false; }
        let s = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let a = SetProcessInformation(h, ProcessPowerThrottling, &s as *const _ as *const c_void, std::mem::size_of_val(&s) as u32);
        let b = SetPriorityClass(h, IDLE_PRIORITY_CLASS);
        CloseHandle(h);
        a != 0 || b != 0
    }
}

#[cfg(not(windows))]
pub fn efficiency(_: u32) -> bool { false }
#[cfg(not(windows))]
pub fn file_info(_: &str, _: &str) -> Option<String> { None }
#[cfg(not(windows))]
pub fn private_ws(_: u32) -> Option<u64> { None }
