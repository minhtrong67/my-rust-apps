use anyhow::{Result, bail};
use image::RgbaImage;
use std::path::Path;

pub fn system_is_vietnamese() -> bool {
    std::env::var("LANG").is_ok_and(|l| l.starts_with("vi"))
}
pub fn local_time(secs: u64) -> String {
    format!("@{secs}")
}
pub fn wic_decode(_: &Path) -> Result<RgbaImage> {
    bail!("needs Windows codecs")
}
pub fn copy_image(_: &RgbaImage) -> Result<()> {
    bail!("Windows only")
}
pub fn recycle(_: &Path) -> Result<()> {
    bail!("Windows only")
}
pub fn set_wallpaper(_: &Path) -> Result<()> {
    bail!("Windows only")
}
pub fn show_properties(_: &Path) -> Result<()> {
    bail!("Windows only")
}
pub fn open_with(_: &Path) -> Result<()> {
    bail!("Windows only")
}
pub fn register_file_types() -> Result<()> {
    bail!("Windows only")
}
pub fn unregister_file_types() -> Result<()> {
    bail!("Windows only")
}
