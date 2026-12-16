fn main() {
    let cfg = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", cfg).unwrap();
    #[cfg(windows)]
    embed_resource::compile("icon.rc", embed_resource::NONE).manifest_optional().unwrap();
}
