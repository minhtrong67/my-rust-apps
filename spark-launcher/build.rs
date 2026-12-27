fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo.ico");
        res.set("ProductName", "Spark");
        res.set("FileDescription", "Spark Launcher");
        let _ = res.compile();
    }
}
