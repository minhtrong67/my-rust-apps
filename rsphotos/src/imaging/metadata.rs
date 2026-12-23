//! File facts and EXIF. Only values that exist are returned.
use crate::{
    filesystem::explorer::{extension, file_name},
    i18n::t,
};
use std::{
    fs,
    io::BufReader,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Metadata {
    pub sections: Vec<(&'static str, Vec<(&'static str, String)>)>,
}

pub fn human_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.2} MB", bytes as f64 / 1_048_576.0),
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

pub fn aspect(w: u32, h: u32) -> String {
    let g = gcd(w, h).max(1);
    let (a, b) = (w / g, h / g);
    if a.max(b) <= 32 {
        format!("{a}:{b}")
    } else {
        format!("{:.2}:1", w as f64 / h.max(1) as f64)
    }
}

fn date(time: std::io::Result<SystemTime>) -> Option<String> {
    let secs = time.ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(crate::platform::local_time(secs))
}

pub fn read(path: &Path, width: u32, height: u32) -> Metadata {
    let mut out = Metadata::default();
    let mut file = vec![
        (t("Name", "Tên"), file_name(path)),
        (t("Type", "Loại"), extension(path).to_uppercase()),
    ];
    if let Ok(m) = fs::metadata(path) {
        file.push((t("Size", "Dung lượng"), human_size(m.len())));
        file.extend(date(m.created()).map(|d| (t("Created", "Ngày tạo"), d)));
        file.extend(date(m.modified()).map(|d| (t("Modified", "Ngày sửa"), d)));
    }
    if let Some(dir) = path.parent() {
        file.push((t("Folder", "Thư mục"), dir.display().to_string()));
    }
    out.sections.push((t("File", "Tệp"), file));
    if width > 0 && height > 0 {
        out.sections.push((
            t("Image", "Hình ảnh"),
            vec![
                (t("Dimensions", "Kích thước"), format!("{width} × {height}")),
                (
                    t("Megapixels", "Độ phân giải"),
                    format!("{:.1} MP", width as f64 * height as f64 / 1e6),
                ),
                (t("Aspect ratio", "Tỉ lệ khung"), aspect(width, height)),
            ],
        ));
    }
    read_exif(path, &mut out);
    out
}

fn read_exif(path: &Path, out: &mut Metadata) {
    use exif::{In, Tag, Value};
    let Ok(f) = fs::File::open(path) else { return };
    let Ok(data) = exif::Reader::new().read_from_container(&mut BufReader::new(f)) else {
        return;
    };
    let text = |tag: Tag| {
        data.get_field(tag, In::PRIMARY)
            .map(|f| {
                f.display_value()
                    .with_unit(&data)
                    .to_string()
                    .replace('"', "")
                    .trim()
                    .to_string()
            })
            .filter(|s| !s.is_empty())
    };
    let pick = |list: &[(&'static str, Tag)]| -> Vec<(&'static str, String)> {
        list.iter()
            .filter_map(|(label, tag)| text(*tag).map(|v| (*label, v)))
            .collect()
    };
    let camera = pick(&[
        (t("Maker", "Hãng"), Tag::Make),
        (t("Model", "Máy"), Tag::Model),
        (t("Lens", "Ống kính"), Tag::LensModel),
        (t("Taken", "Ngày chụp"), Tag::DateTimeOriginal),
        ("ISO", Tag::PhotographicSensitivity),
        (t("Aperture", "Khẩu độ"), Tag::FNumber),
        (t("Shutter", "Tốc độ"), Tag::ExposureTime),
        (t("Focal length", "Tiêu cự"), Tag::FocalLength),
    ]);
    if !camera.is_empty() {
        out.sections.push((t("Camera", "Máy ảnh"), camera));
    }
    let coordinate = |tag: Tag, reference: Tag, negative: &str| -> Option<f64> {
        let Value::Rational(v) = &data.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let degrees = v.first()?.to_f64() + v.get(1)?.to_f64() / 60.0 + v.get(2)?.to_f64() / 3600.0;
        let sign = if text(reference).is_some_and(|r| r.starts_with(negative)) {
            -1.0
        } else {
            1.0
        };
        degrees.is_finite().then_some(degrees * sign)
    };
    if let (Some(lat), Some(lon)) = (
        coordinate(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S"),
        coordinate(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W"),
    ) {
        out.sections.push((
            "GPS",
            vec![
                (t("Latitude", "Vĩ độ"), format!("{lat:.6}")),
                (t("Longitude", "Kinh độ"), format!("{lon:.6}")),
            ],
        ));
    }
}
