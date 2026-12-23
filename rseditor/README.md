# RSEditor

Trình xem và chỉnh sửa tệp văn bản cho Windows 10/11, viết bằng Rust và GPUI.

## Tính năng
- JSON (json, jsonc, json5, jsonl, geojson…): kiểm tra lỗi, định dạng, tự động định dạng, xem dạng cây.
- CSV/TSV/PSV: bảng ảo hóa, cột vừa nội dung, sửa ô.
- Markdown: xem, chia đôi, mã nguồn.
- Các tệp văn bản UTF-8 khác (rs, py, js, ts, toml, yaml, html, sql, log…).
- 17 bộ màu, Mica hoặc kính mờ, font hệ thống, tiếng Việt và tiếng Anh.

## Phím tắt
| Phím | Chức năng |
|---|---|
| Ctrl+O | Mở tệp |
| Ctrl+S | Lưu |
| Ctrl+Shift+S | Lưu thành |

## Build (trong workspace)
    cargo run -p rseditor --release

## Tạo bộ cài NSIS
    cargo packager -p rseditor --release

Kết quả nằm trong `target/packager`.

## Cấu hình
`%APPDATA%\RSEditor\settings-v2.json`

## Giới hạn
Chỉ đọc UTF-8. Định dạng JSONC/JSON5 sẽ mất chú thích. Xem mã nguồn CSV giới hạn 2 MB.

## Tác giả
minhtrong67, với sự hỗ trợ của Claude (AI).

JetBrains Mono theo giấy phép SIL OFL (`assets/OFL.txt`).
