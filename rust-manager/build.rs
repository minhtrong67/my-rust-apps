fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    // Gắn logo và thông tin phiên bản vào file .exe (Explorer, Task Manager, Store)
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/logo.ico")
            .set("ProductName", "Rust Manager")
            .set("FileDescription", "Rust Manager")
            .set("CompanyName", "minhtrong67")
            .set("LegalCopyright", "MIT License, minhtrong67")
            .set("OriginalFilename", "rust-manager.exe");
        res.compile().unwrap();
    }
}
