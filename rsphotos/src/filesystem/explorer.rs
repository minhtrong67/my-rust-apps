//! Folder scanning and safe file operations (no silent overwrites).
use anyhow::{Context as _, Result, bail};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
};

pub const EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico", "qoi", "tga", "dds", "svg",
    "avif", "heic", "heif",
];

pub fn extension(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_image(p: &Path) -> bool {
    EXTENSIONS.contains(&extension(p).as_str())
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Explorer-like ordering: digit runs compare by value, so "img2" < "img10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[char], start: usize| {
                let mut end = start;
                while end < s.len() && s[end].is_ascii_digit() {
                    end += 1;
                }
                let digits: String = s[start..end].iter().collect();
                (digits.trim_start_matches('0').to_string(), end)
            };
            let (x, ni) = run(&a, i);
            let (y, nj) = run(&b, j);
            let ord = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
            if ord != Ordering::Equal {
                return ord;
            }
            (i, j) = (ni, nj);
        } else {
            let ord = a[i].cmp(&b[j]);
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

pub fn scan_folder(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.path())
        .filter(|p| is_image(p))
        .collect();
    files.sort_by(|a, b| natural_cmp(&file_name(a), &file_name(b)));
    files
}

pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf> {
    let name = new_name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.ends_with('.')
        || name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        bail!("invalid file name");
    }
    let target = path.with_file_name(name);
    let case_only = name.to_lowercase() == file_name(path).to_lowercase();
    if target.exists() && !case_only {
        bail!("a file with that name already exists");
    }
    fs::rename(path, &target).context("rename failed")?;
    Ok(target)
}

pub fn move_to(path: &Path, dir: &Path) -> Result<PathBuf> {
    let target = dir.join(path.file_name().context("no file name")?);
    if target.exists() {
        bail!("the destination already has a file with that name");
    }
    if fs::rename(path, &target).is_err() {
        // Different volume: copy first, delete only after the copy succeeded.
        fs::copy(path, &target).context("copy failed")?;
        fs::remove_file(path).context("could not remove the original")?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["img10.png", "IMG2.png", "img1.png"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["img1.png", "IMG2.png", "img10.png"]);
    }

    #[test]
    fn rename_rejects_paths() {
        assert!(rename(Path::new("a.png"), "../b.png").is_err());
        assert!(rename(Path::new("a.png"), "x\\y.png").is_err());
    }
}
