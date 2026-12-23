//! Keyboard shortcuts. Viewer keys are bound to the "Viewer" context only, so they
//! never fire while a dialog with a text field is open.
use gpui_kit::{App, KeyBinding};

gpui_kit::actions!(
    rsphotos,
    [
        Prev,
        Next,
        ZoomIn,
        ZoomOut,
        Fit,
        ActualSize,
        ToggleFullscreen,
        Cancel,
        Confirm,
        OpenFile,
        OpenFolder,
        CopyImage,
        CopyPath,
        ToggleInfo,
        Delete,
        RotateRight,
        RotateLeft,
        ToggleFilmstrip,
        ToggleFavorite,
        ToggleEdit,
        Rename,
        MoveTo,
        Reveal,
        OpenWith,
        SetWallpaper,
        Properties,
        SaveAs,
        ShowFavorites,
        OpenSettings,
        ShowHelp,
    ]
);

pub const VIEWER: &str = "Viewer";
pub const DIALOG: &str = "Dialog";

/// (keys, English, Vietnamese) – shown in the shortcut help.
pub const HELP: &[(&str, &str, &str)] = &[
    ("← / →", "Previous / next", "Ảnh trước / sau"),
    ("+ / −", "Zoom in / out", "Phóng to / thu nhỏ"),
    ("0 / 1", "Fit / actual size", "Vừa khung / 100%"),
    ("F11", "Fullscreen", "Toàn màn hình"),
    ("Ctrl+O / Ctrl+Shift+O", "Open image / folder", "Mở ảnh / thư mục"),
    ("Ctrl+C / Ctrl+Shift+C", "Copy image / path", "Chép ảnh / đường dẫn"),
    ("Ctrl+I", "Information", "Thông tin"),
    ("Ctrl+E", "Edit", "Chỉnh sửa"),
    ("Ctrl+S", "Save as", "Lưu thành"),
    ("Ctrl+R / Ctrl+Shift+R", "Rotate right / left", "Xoay phải / trái"),
    ("F2", "Rename", "Đổi tên"),
    ("Delete / Ctrl+D", "Delete", "Xoá"),
    ("Space", "Filmstrip", "Dải ảnh"),
    ("F", "Favorite", "Yêu thích"),
    ("Esc", "Close / exit", "Đóng / thoát"),
];

pub fn bind(cx: &mut App) {
    macro_rules! keys {
        ($ctx:expr, $($key:literal => $action:ident),* $(,)?) => {
            cx.bind_keys([$(KeyBinding::new($key, $action, Some($ctx))),*]);
        };
    }
    keys!(VIEWER,
        "left" => Prev, "right" => Next,
        "=" => ZoomIn, "+" => ZoomIn, "shift-=" => ZoomIn, "-" => ZoomOut,
        "0" => Fit, "1" => ActualSize, "ctrl-0" => Fit,
        "f11" => ToggleFullscreen, "escape" => Cancel, "enter" => Confirm,
        "ctrl-o" => OpenFile, "ctrl-shift-o" => OpenFolder,
        "ctrl-c" => CopyImage, "ctrl-shift-c" => CopyPath,
        "ctrl-i" => ToggleInfo, "ctrl-e" => ToggleEdit, "ctrl-s" => SaveAs,
        "delete" => Delete, "ctrl-d" => Delete, "f2" => Rename,
        "ctrl-r" => RotateRight, "ctrl-shift-r" => RotateLeft,
        "space" => ToggleFilmstrip, "f" => ToggleFavorite,
        "ctrl-," => OpenSettings, "f1" => ShowHelp,
    );
    keys!(DIALOG, "escape" => Cancel, "enter" => Confirm);
}
