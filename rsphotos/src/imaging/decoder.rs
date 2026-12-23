//! Decoding. Everything here runs on background threads.
use crate::{filesystem::explorer::extension, platform};
use gpui_kit::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, Limits, RgbaImage, imageops::FilterType};
use std::{fs, io::Cursor, path::Path, sync::Arc};

/// Largest texture edge handed to the GPU.
pub const MAX_TEXTURE: u32 = 8192;
/// Edge of the pre-filtered copy used when the picture is shown much smaller than its size.
const SCREEN_EDGE: u32 = 2560;
const MAX_ALLOC: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum LoadError {
    Missing,
    Unsupported(String),
    Corrupted(String),
}

pub struct Decoded {
    pub full: Arc<RenderImage>,
    pub screen: Option<Arc<RenderImage>>,
    /// Size of the source file in pixels, after orientation.
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
}

impl Decoded {
    pub fn bytes(&self) -> usize {
        std::iter::once(&self.full)
            .chain(self.screen.iter())
            .map(|r| r.as_bytes(0).map_or(0, <[u8]>::len))
            .sum()
    }

    /// The texture already uploaded at display resolution, as RGBA pixels, for editing.
    pub fn rgba(&self) -> Option<RgbaImage> {
        let size = self.full.size(0);
        let mut px = self.full.as_bytes(0)?.to_vec();
        swap_red_blue(&mut px);
        RgbaImage::from_raw(u32::from(size.width), u32::from(size.height), px)
    }
}

fn swap_red_blue(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
}

/// GPUI expects BGRA pixel order.
pub fn to_render(mut rgba: RgbaImage) -> Arc<RenderImage> {
    swap_red_blue(&mut rgba);
    Arc::new(RenderImage::new(vec![Frame::new(rgba)]))
}

fn shrink(img: DynamicImage, edge: u32) -> DynamicImage {
    if img.width() <= edge && img.height() <= edge {
        img
    } else {
        img.resize(edge, edge, FilterType::Triangle)
    }
}

fn decode_svg(path: &Path, max_edge: u32) -> Result<DynamicImage, LoadError> {
    use resvg::{tiny_skia, usvg};
    let data = fs::read(path).map_err(|e| LoadError::Corrupted(e.to_string()))?;
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    // Do not let an SVG pull in other files from disk.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(&data, &options).map_err(|e| LoadError::Corrupted(e.to_string()))?;
    let size = tree.size();
    let scale = (max_edge as f32 / size.width().max(size.height())).min(4.0);
    let (w, h) = (
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    );
    let mut pixmap =
        tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or_else(|| LoadError::Unsupported("SVG size".into()))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(w.max(1), h.max(1), rgba)
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| LoadError::Corrupted("SVG raster".into()))
}

fn decode_raster(path: &Path, rotate: bool) -> Result<DynamicImage, LoadError> {
    let corrupted = |e: image::ImageError| match e {
        image::ImageError::Unsupported(u) => LoadError::Unsupported(u.to_string()),
        other => LoadError::Corrupted(other.to_string()),
    };
    let data = fs::read(path).map_err(|e| LoadError::Corrupted(e.to_string()))?;
    let mut reader = ImageReader::new(Cursor::new(&data))
        .with_guessed_format()
        .map_err(|e| LoadError::Corrupted(e.to_string()))?;
    // TGA has no magic number, so fall back to the extension.
    if reader.format().is_none() {
        match image::ImageFormat::from_extension(extension(path)) {
            Some(f) => reader.set_format(f),
            None => return Err(LoadError::Unsupported(extension(path))),
        }
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(corrupted)?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(corrupted)?;
    if let (true, Some(o)) = (rotate, orientation) {
        img.apply_orientation(o);
    }
    Ok(img)
}

/// Decode at full resolution (used for display and for export).
pub fn decode_full(path: &Path, rotate: bool) -> Result<DynamicImage, LoadError> {
    if !path.is_file() {
        return Err(LoadError::Missing);
    }
    std::panic::catch_unwind(|| match extension(path).as_str() {
        "svg" => decode_svg(path, 4096),
        // These rely on the codecs installed in Windows (Windows Imaging Component).
        "avif" | "heic" | "heif" => platform::wic_decode(path)
            .map(DynamicImage::ImageRgba8)
            .map_err(|e| LoadError::Unsupported(e.to_string())),
        _ => decode_raster(path, rotate),
    })
    .unwrap_or_else(|_| Err(LoadError::Corrupted("decoder crashed".into())))
}

pub fn load(path: &Path, rotate: bool) -> Result<Decoded, LoadError> {
    let img = decode_full(path, rotate)?;
    let (width, height) = (img.width(), img.height());
    let img = shrink(img, MAX_TEXTURE);
    let has_alpha = img.color().has_alpha();
    let screen = (img.width().max(img.height()) > SCREEN_EDGE + SCREEN_EDGE / 4).then(|| {
        to_render(
            img.resize(SCREEN_EDGE, SCREEN_EDGE, FilterType::CatmullRom)
                .into_rgba8(),
        )
    });
    Ok(Decoded {
        full: to_render(img.into_rgba8()),
        screen,
        width,
        height,
        has_alpha,
    })
}

pub fn thumbnail(path: &Path, rotate: bool, edge: u32) -> Result<Arc<RenderImage>, LoadError> {
    let img = decode_full(path, rotate)?;
    Ok(to_render(img.thumbnail(edge, edge).into_rgba8()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_formats() {
        let dir = std::env::temp_dir().join("rsphotos-decode-test");
        fs::create_dir_all(&dir).unwrap();
        let src = RgbaImage::from_fn(40, 20, |x, y| image::Rgba([x as u8 * 6, y as u8 * 12, 90, 255]));
        for ext in ["png", "jpg", "webp", "bmp", "gif", "tiff", "ico", "qoi", "tga"] {
            let p = dir.join(format!("t.{ext}"));
            let d = DynamicImage::ImageRgba8(src.clone());
            if ext == "jpg" {
                d.to_rgb8().save(&p).unwrap()
            } else {
                d.save(&p).unwrap()
            }
            let got = load(&p, true).unwrap_or_else(|e| panic!("{ext}: {e:?}"));
            assert_eq!((got.width, got.height), (40, 20), "{ext}");
        }
        let svg = dir.join("t.svg");
        fs::write(&svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="5"><rect width="10" height="5" fill="red"/></svg>"#).unwrap();
        assert!(load(&svg, true).is_ok());
        let bad = dir.join("bad.png");
        fs::write(&bad, b"not an image").unwrap();
        assert!(load(&bad, true).is_err());
        assert_eq!(load(&dir.join("none.png"), true).err(), Some(LoadError::Missing));
        fs::remove_dir_all(dir).ok();
    }
}
