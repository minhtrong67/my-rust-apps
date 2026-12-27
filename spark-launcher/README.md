<p align="center"><img src="assets/logo.ico" width="96" alt="Spark"></p>
<h1 align="center">Spark</h1>
<p align="center">Trình tìm kiếm và khởi chạy nhanh cho Windows, viết bằng Rust thuần (egui), không webview.</p>

## Tính năng
- Tìm ứng dụng, file và thư mục trên ổ C, D (bỏ thư mục hệ thống và thư mục build của dự án)
- Máy tính, tìm web, chạy lệnh, lệnh hệ thống, kết thúc tiến trình
- Mục gần đây, khay hệ thống, khởi động cùng Windows
- Theme theo hệ thống, màu nhấn Windows, Acrylic/Mica, tiếng Việt và tiếng Anh

## Phím tắt
| Phím | Chức năng |
|---|---|
| `Alt+Space` | Hiện/ẩn Spark |
| `↑` `↓` / `Enter` | Chọn / mở |
| `Alt+1…9` | Mở theo số |
| `Ctrl+Enter` | Chạy quyền admin |
| `Shift+Enter` | Mở thư mục chứa |
| `Ctrl+Tab` | Tự hoàn thành |
| `Ctrl+,` | Cài đặt |
| `Esc` | Đóng |

## Cú pháp tìm kiếm
`folder: tên` · `g` / `yt` / `gh từ khoá` · `> lệnh` · `kill tên` · `2*(3+4)` · `lock`, `sleep`, `restart`, `shutdown` · `reindex`

## Build
Yêu cầu Windows 10/11, Rust (MSVC). Chạy tại thư mục gốc monorepo:

```powershell
cargo run --release -p spark        # chạy thử
cargo packager --release -p spark   # tạo bộ cài NSIS
```

Bộ cài nằm ở `target/packager/`. Cài cho người dùng hiện tại, không cần quyền admin. `installer/installer.nsi` được sửa từ template của cargo-packager 0.11.8.

## Dữ liệu
Cài đặt, lịch sử và vị trí cửa sổ lưu ở `%APPDATA%\Spark`.

## Tác giả
**minhtrong67** · AI hỗ trợ: **Claude Sonnet 5.6**
