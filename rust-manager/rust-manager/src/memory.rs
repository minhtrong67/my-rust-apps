/// Trả lại các trang RAM không dùng cho Windows (giảm Working Set)
pub fn trim() {
    #[cfg(windows)]
    // SAFETY: chỉ thao tác trên tiến trình hiện tại
    unsafe {
        use windows_sys::Win32::System::{ProcessStatus::EmptyWorkingSet, Threading::GetCurrentProcess};
        EmptyWorkingSet(GetCurrentProcess());
    }
}
