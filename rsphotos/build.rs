fn main() {
    println!("cargo:rerun-if-changed=assets/icons/rsphotos.ico");
    // Icon and version information only; GPUI supplies the application manifest.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/rsphotos.ico")
            .set("ProductName", "rsphotos")
            .set("FileDescription", "rsphotos - Rust Photos");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
}
