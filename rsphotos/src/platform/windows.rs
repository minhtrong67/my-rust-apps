use crate::filesystem::explorer::EXTENSIONS;
use anyhow::{Context as _, Result, bail};
use image::RgbaImage;
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{
        Foundation::{FILETIME, GENERIC_READ, GlobalFree, HANDLE, SYSTEMTIME},
        Graphics::Imaging::*,
        Storage::FileSystem::FileTimeToLocalFileTime,
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            DataExchange::*,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Registry::*,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

pub fn system_is_vietnamese() -> bool {
    // Primary language id of the user's locale; 0x2A is Vietnamese.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x2a }
}

pub fn local_time(unix_secs: u64) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(file: *const FILETIME, system: *mut SYSTEMTIME) -> i32;
    }
    let ticks = (unix_secs + 11_644_473_600) * 10_000_000;
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut local, mut st) = (FILETIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToLocalFileTime(&utc, &mut local).is_err() || FileTimeToSystemTime(&local, &mut st) == 0 {
            return String::new();
        }
    }
    format!(
        "{:02}/{:02}/{} {:02}:{:02}",
        st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute
    )
}

/// Decode with Windows Imaging Component (AVIF/HEIC need the Store codec extensions).
pub fn wic_decode(path: &Path) -> Result<RgbaImage> {
    unsafe {
        // Fails harmlessly if COM is already initialised on this thread.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let name = wide(path);
        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(name.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .context("Windows has no codec for this file (install the HEIF/AV1 extension)")?;
        let frame = decoder.GetFrame(0)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut w, mut h) = (0, 0);
        converter.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 400_000_000 {
            bail!("unreasonable image size");
        }
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        converter.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        RgbaImage::from_raw(w, h, pixels).context("bad pixel buffer")
    }
}

unsafe fn put_clipboard(format: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let target = GlobalLock(mem);
        if target.is_null() {
            let _ = GlobalFree(Some(mem));
            bail!("out of memory");
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(mem);
        // On success the system owns the memory.
        if SetClipboardData(format, Some(HANDLE(mem.0))).is_err() {
            let _ = GlobalFree(Some(mem));
            bail!("clipboard refused the data");
        }
        Ok(())
    }
}

/// Puts both CF_DIB (classic apps) and PNG (keeps transparency) on the clipboard.
pub fn copy_image(img: &RgbaImage) -> Result<()> {
    const CF_DIB: u32 = 8;
    let (w, h) = img.dimensions();
    let mut dib = Vec::with_capacity(40 + (w * h * 4) as usize);
    for v in [40u32, w, h] {
        dib.extend(v.to_le_bytes());
    }
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    dib.extend([0u8; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            let a = p[3] as u32;
            let over_white = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
            dib.extend([over_white(p[2]), over_white(p[1]), over_white(p[0]), 255]);
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)?;
    unsafe {
        OpenClipboard(None).context("clipboard is busy")?;
        let result = EmptyClipboard().map_err(Into::into).and_then(|_| {
            put_clipboard(CF_DIB, &dib)?;
            put_clipboard(RegisterClipboardFormatW(w!("PNG")), png.get_ref())
        });
        let _ = CloseClipboard();
        result
    }
}

/// Move to the Recycle Bin. Windows warns first if the drive has none.
pub fn recycle(path: &Path) -> Result<()> {
    let mut from = wide(path);
    from.push(0); // the list is double-null terminated
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        bail!("Windows could not delete the file (code {code})");
    }
    Ok(())
}

pub fn set_wallpaper(path: &Path) -> Result<()> {
    let mut name = wide(path);
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(name.as_mut_ptr().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )?;
    }
    Ok(())
}

pub fn show_properties(path: &Path) -> Result<()> {
    let name = wide(path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: w!("properties"),
        lpFile: PCWSTR(name.as_ptr()),
        nShow: SW_SHOW.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info)? };
    Ok(())
}

pub fn open_with(path: &Path) -> Result<()> {
    std::process::Command::new("rundll32.exe")
        .arg("shell32.dll,OpenAs_RunDLL")
        .arg(path)
        .spawn()?;
    Ok(())
}

unsafe fn set_value(key: &str, name: &str, value: &str) -> Result<()> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            (value.len() * 2) as u32,
        )
        .ok()?;
    }
    Ok(())
}

const PROG_ID: &str = "rsphotos.Image";

/// Per-user registration (no admin rights). The user still picks the default in Settings.
pub fn register_file_types() -> Result<()> {
    let exe = std::env::current_exe()?.display().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    let class = format!("Software\\Classes\\{PROG_ID}");
    let caps = "Software\\rsphotos\\Capabilities";
    unsafe {
        set_value(&class, "", "rsphotos image")?;
        set_value(&format!("{class}\\DefaultIcon"), "", &format!("\"{exe}\",0"))?;
        set_value(&format!("{class}\\shell\\open\\command"), "", &command)?;
        set_value(
            "Software\\Classes\\Applications\\rsphotos.exe\\shell\\open\\command",
            "",
            &command,
        )?;
        set_value(caps, "ApplicationName", "rsphotos")?;
        set_value(
            caps,
            "ApplicationDescription",
            "A native photo viewer, powered by Rust.",
        )?;
        for ext in EXTENSIONS {
            set_value(&format!("Software\\Classes\\.{ext}\\OpenWithProgids"), PROG_ID, "")?;
            set_value(&format!("{caps}\\FileAssociations"), &format!(".{ext}"), PROG_ID)?;
        }
        set_value("Software\\RegisteredApplications", "rsphotos", caps)?;
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps")
        .spawn()?;
    Ok(())
}

pub fn unregister_file_types() -> Result<()> {
    let delete_tree = |key: &str| {
        let key = wide(key);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()));
        }
    };
    let delete_value = |key: &str, name: &str| {
        let (key, name) = (wide(key), wide(name));
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
        }
    };
    delete_tree(&format!("Software\\Classes\\{PROG_ID}"));
    delete_tree("Software\\Classes\\Applications\\rsphotos.exe");
    delete_tree("Software\\rsphotos");
    delete_value("Software\\RegisteredApplications", "rsphotos");
    for ext in EXTENSIONS {
        delete_value(&format!("Software\\Classes\\.{ext}\\OpenWithProgids"), PROG_ID);
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
