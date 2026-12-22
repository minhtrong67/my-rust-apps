use std::{fs, io, path::Path};

#[derive(Clone, Copy)]
pub enum Encoding { Utf8, Utf8Bom, Utf16Le, Utf16Be }

impl Encoding {
    pub fn name(self) -> &'static str {
        match self { Self::Utf8 => "UTF-8", Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE", Self::Utf16Be => "UTF-16 BE" }
    }
}

/// Trả về (nội dung dùng LF, bảng mã, file dùng CRLF?)
pub fn read(path: &Path) -> io::Result<(String, Encoding, bool)> {
    let b = fs::read(path)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "Bảng mã không được hỗ trợ");
    let utf16 = |d: &[u8], f: fn([u8; 2]) -> u16| {
        String::from_utf16(&d.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>()).map_err(|_| bad())
    };
    let utf8 = |d: &[u8]| String::from_utf8(d.to_vec()).map_err(|_| bad());
    let (text, enc) = match b.as_slice() {
        [0xEF, 0xBB, 0xBF, d @ ..] => (utf8(d)?, Encoding::Utf8Bom),
        [0xFF, 0xFE, d @ ..] => (utf16(d, u16::from_le_bytes)?, Encoding::Utf16Le),
        [0xFE, 0xFF, d @ ..] => (utf16(d, u16::from_be_bytes)?, Encoding::Utf16Be),
        d => (utf8(d)?, Encoding::Utf8),
    };
    let crlf = text.contains("\r\n");
    Ok((text.replace("\r\n", "\n"), enc, crlf))
}

pub fn write(path: &Path, text: &str, enc: Encoding, crlf: bool) -> io::Result<()> {
    let text = if crlf { text.replace('\n', "\r\n") } else { text.to_owned() };
    let bytes = match enc {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8Bom => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
        Encoding::Utf16Le => std::iter::once(0xFEFF).chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect(),
        Encoding::Utf16Be => std::iter::once(0xFEFF).chain(text.encode_utf16()).flat_map(u16::to_be_bytes).collect(),
    };
    fs::write(path, bytes)
}
