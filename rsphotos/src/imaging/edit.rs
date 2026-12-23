//! Non-destructive edits. The source file is only ever written by an explicit export.
use image::{DynamicImage, RgbaImage, codecs::jpeg::JpegEncoder, imageops};
use std::{fs::File, io::BufWriter, path::Path};

/// Crop rectangle as fractions (x, y, w, h) of the oriented picture.
pub type Crop = [f32; 4];

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Edit {
    /// Mirror horizontally first, then rotate `turns` quarter turns clockwise.
    pub mirrored: bool,
    pub turns: u8,
    pub crop: Option<Crop>,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub exposure: f32,
    pub temperature: f32,
}

impl Edit {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }
    pub fn rotate_right(&mut self) {
        self.turns = (self.turns + 1) % 4;
        self.crop = self.crop.map(|[x, y, w, h]| [1.0 - y - h, x, h, w]);
    }
    pub fn rotate_left(&mut self) {
        for _ in 0..3 {
            self.rotate_right();
        }
    }
    /// Flip what is currently on screen, left to right.
    pub fn flip_horizontal(&mut self) {
        self.mirrored = !self.mirrored;
        self.turns = (4 - self.turns) % 4;
        self.crop = self.crop.map(|[x, y, w, h]| [1.0 - x - w, y, w, h]);
    }
    pub fn flip_vertical(&mut self) {
        self.mirrored = !self.mirrored;
        self.turns = (6 - self.turns) % 4;
        self.crop = self.crop.map(|[x, y, w, h]| [x, 1.0 - y - h, w, h]);
    }
    pub fn reset_adjustments(&mut self) {
        (self.brightness, self.contrast, self.saturation) = (0.0, 0.0, 0.0);
        (self.exposure, self.temperature) = (0.0, 0.0);
    }
    fn has_adjustments(&self) -> bool {
        let mut plain = *self;
        plain.reset_adjustments();
        plain != *self
    }
    /// Output size for a source of `w` x `h`.
    pub fn output_size(&self, w: u32, h: u32) -> (u32, u32) {
        let (w, h) = if self.turns % 2 == 1 { (h, w) } else { (w, h) };
        match self.crop {
            Some(c) => (
                ((w as f32 * c[2]).round() as u32).max(1),
                ((h as f32 * c[3]).round() as u32).max(1),
            ),
            None => (w, h),
        }
    }

    pub fn apply(&self, mut img: RgbaImage, with_crop: bool) -> RgbaImage {
        if self.mirrored {
            imageops::flip_horizontal_in_place(&mut img);
        }
        img = match self.turns {
            1 => imageops::rotate90(&img),
            2 => imageops::rotate180(&img),
            3 => imageops::rotate270(&img),
            _ => img,
        };
        if let (true, Some(c)) = (with_crop, self.crop) {
            let (w, h) = img.dimensions();
            let x = ((c[0] * w as f32).round() as u32).min(w - 1);
            let y = ((c[1] * h as f32).round() as u32).min(h - 1);
            let cw = ((c[2] * w as f32).round() as u32).clamp(1, w - x);
            let ch = ((c[3] * h as f32).round() as u32).clamp(1, h - y);
            img = imageops::crop_imm(&img, x, y, cw, ch).to_image();
        }
        if self.has_adjustments() {
            self.adjust(&mut img);
        }
        img
    }

    fn adjust(&self, img: &mut RgbaImage) {
        let gain = 2f32.powf(self.exposure / 100.0 * 1.5);
        let c = self.contrast * 1.27;
        let contrast = (259.0 * (c + 255.0)) / (255.0 * (259.0 - c));
        let lut = |shift: f32| -> [u8; 256] {
            std::array::from_fn(|i| {
                let v = i as f32 * gain + self.brightness * 0.9 + shift;
                ((v - 128.0) * contrast + 128.0).clamp(0.0, 255.0) as u8
            })
        };
        let warm = self.temperature * 0.4;
        let (r, g, b) = (lut(warm), lut(0.0), lut(-warm));
        let sat = 1.0 + self.saturation / 100.0;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let chunk = (img.len() / 4).div_ceil(threads).max(1) * 4;
        std::thread::scope(|scope| {
            for part in img.chunks_mut(chunk) {
                let (r, g, b) = (&r, &g, &b);
                scope.spawn(move || {
                    for p in part.chunks_exact_mut(4) {
                        let px = [r[p[0] as usize], g[p[1] as usize], b[p[2] as usize]].map(f32::from);
                        let luma = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                        for i in 0..3 {
                            p[i] = (luma + (px[i] - luma) * sat).clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            }
        });
    }
}

/// Save in the format named by the extension. Writes a temporary file first.
pub fn export(img: RgbaImage, path: &Path) -> anyhow::Result<()> {
    let ext = crate::filesystem::explorer::extension(path);
    let format = image::ImageFormat::from_extension(&ext)
        .filter(|f| f.writing_enabled())
        .ok_or_else(|| anyhow::anyhow!("cannot save .{ext} files"))?;
    let tmp = path.with_extension(format!("{ext}.tmp"));
    let result = (|| -> anyhow::Result<()> {
        let img = DynamicImage::ImageRgba8(img);
        match format {
            image::ImageFormat::Jpeg => {
                // JPEG has no alpha: blend onto white.
                let mut rgb = image::RgbImage::new(img.width(), img.height());
                for (src, dst) in img.to_rgba8().pixels().zip(rgb.pixels_mut()) {
                    let a = src[3] as u32;
                    for i in 0..3 {
                        dst[i] = ((src[i] as u32 * a + 255 * (255 - a)) / 255) as u8;
                    }
                }
                JpegEncoder::new_with_quality(BufWriter::new(File::create(&tmp)?), 92).encode_image(&rgb)?;
            }
            _ => img.save_with_format(&tmp, format)?,
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn sample() -> RgbaImage {
        RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, y as u8 * 80, 0, 255]))
    }

    #[test]
    fn flips_act_on_screen_after_rotation() {
        for turns in 0..4 {
            let mut e = Edit {
                turns,
                ..Default::default()
            };
            let shown = e.apply(sample(), true);
            e.flip_horizontal();
            assert_eq!(e.apply(sample(), true), imageops::flip_horizontal(&shown));
            let shown = e.apply(sample(), true);
            e.flip_vertical();
            assert_eq!(e.apply(sample(), true), imageops::flip_vertical(&shown));
        }
    }

    #[test]
    fn crop_follows_rotation() {
        let mut e = Edit {
            crop: Some([0.0, 0.0, 1.0 / 3.0, 0.5]),
            ..Default::default()
        };
        let before = e.apply(sample(), true);
        e.rotate_right();
        assert_eq!(e.apply(sample(), true), imageops::rotate90(&before));
    }

    #[test]
    fn export_keeps_size() {
        let p = std::env::temp_dir().join("rsphotos-export.jpg");
        export(sample(), &p).unwrap();
        assert_eq!(image::image_dimensions(&p).unwrap(), (3, 2));
        std::fs::remove_file(p).ok();
    }
}
