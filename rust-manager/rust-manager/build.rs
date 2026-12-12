fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    // Gắn logo vào file .exe
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        winresource::WindowsResource::new().set_icon("ui/logo.ico").compile().unwrap();
    }
}
