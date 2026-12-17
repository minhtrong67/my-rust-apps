# Lumin
Launcher tìm tệp cho Windows 10/11, viết bằng Rust + Slint.

    cargo build --release -p lumin   (chạy ở thư mục gốc workspace)
    target\release\lumin.exe

- Alt+Space: mở/ẩn. ↑ ↓ chọn, Enter mở, Ctrl+Enter mở thư mục chứa, Esc đóng.
- Nếu PowerToys Run hoặc Flow Launcher đang chạy, hãy tắt chúng hoặc đổi phím của chúng.
- Gõ không dấu vẫn tìm được tên có dấu.
- Cấu hình: %APPDATA%\Lumin\config.json
- Chỉ mục quét lại mỗi 5 phút.

## Cú pháp
`> lệnh`, `ps lệnh`, `g|bing|yt từ khóa`, `bm từ khóa`, `cb từ khóa`, `? nội dung`, phép tính (ví dụ `(12+3)*4`).

## Quyền admin
App tự xin UAC. Ổ NTFS được đọc thẳng từ MFT. Hãy đặt lumin.exe trong `C:\Program Files\Lumin` trước khi bật khởi động cùng Windows. Lệnh `>` và `ps` chạy với quyền admin. Dùng toolchain MSVC.
