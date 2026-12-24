use serde_json::Value;
use std::{fs, path::Path};

pub fn kind(ext: &str) -> &'static str {
    match ext {
        "csv" | "tsv" | "tab" | "psv" => "table",
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" | "geojson" => "json",
        _ => "md",
    }
}
pub fn read(p: &Path) -> Result<String, String> {
    if fs::metadata(p).map_err(|e| e.to_string())?.len() > 30 * 1024 * 1024 {
        return Err("File lớn hơn 30 MB".into());
    }
    fs::read_to_string(p).map_err(|_| "Không đọc được file (cần UTF-8)".into())
}
// Ghi qua file tạm để không hỏng file gốc
pub fn write(p: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".fdtmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, p)
}
pub fn delimiter(ext: &str, text: &str) -> u8 {
    match ext {
        "tsv" | "tab" => b'\t',
        "psv" => b'|',
        _ => {
            let head = text.lines().next().unwrap_or("");
            *b"|\t;,".iter().max_by_key(|d| head.bytes().filter(|b| b == *d).count()).unwrap()
        }
    }
}
pub fn rows(ext: &str, text: &str) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter(ext, text))
        .from_reader(text.as_bytes()).records().filter_map(Result::ok)
        .map(|r| r.iter().map(String::from).collect()).collect()
}
pub fn to_csv(rows: &[Vec<String>], delim: u8) -> String {
    let mut w = csv::WriterBuilder::new().flexible(true).delimiter(delim).from_writer(Vec::new());
    for r in rows { let _ = w.write_record(r); }
    String::from_utf8(w.into_inner().unwrap_or_default()).unwrap_or_default()
}
pub fn json(ext: &str, text: &str) -> Result<Value, String> {
    let t = text.trim_start_matches('\u{feff}');
    match ext {
        "jsonl" | "ndjson" => t.lines().filter(|l| !l.trim().is_empty())
            .map(serde_json::from_str).collect::<Result<Vec<Value>, _>>().map(Value::Array).map_err(|e| e.to_string()),
        "jsonc" | "json5" => json5::from_str(t).map_err(|e| e.to_string()),
        _ => serde_json::from_str(t).map_err(|e| e.to_string()),
    }
}
pub fn format(ext: &str, text: &str) -> Result<String, String> {
    match kind(ext) {
        "table" => {
            let mut r = rows(ext, text);
            let n = r.iter().map(Vec::len).max().unwrap_or(0);
            r.iter_mut().for_each(|x| x.resize(n, String::new()));
            Ok(to_csv(&r, delimiter(ext, text)))
        }
        "json" if ext == "jsonc" || ext == "json5" => Err("Không định dạng để giữ chú thích".into()),
        "json" => Ok(dump(ext, &json(ext, text)?)),
        _ => Ok(crate::extra::markdown(text)),
    }
}
pub fn dump(ext: &str, v: &Value) -> String {
    match v {
        Value::Array(a) if ext == "jsonl" || ext == "ndjson" => a.iter().map(|x| format!("{x}\n")).collect(),
        _ => format!("{v:#}"),
    }
}
