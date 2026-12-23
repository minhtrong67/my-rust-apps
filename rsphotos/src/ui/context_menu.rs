use crate::{i18n::t, shortcuts::*};
use gpui_kit::{FocusHandle, component::menu::PopupMenu};

/// Right-click menu on the picture.
pub(super) fn image_menu(menu: PopupMenu, focus: FocusHandle) -> PopupMenu {
    menu.action_context(focus)
        .menu(t("Open with…", "Mở bằng…"), Box::new(OpenWith))
        .menu(t("Open file location", "Mở vị trí tệp"), Box::new(Reveal))
        .separator()
        .menu(t("Copy", "Sao chép"), Box::new(CopyImage))
        .menu(t("Copy path", "Chép đường dẫn"), Box::new(CopyPath))
        .menu(t("Rename…", "Đổi tên…"), Box::new(Rename))
        .menu(t("Delete", "Xoá"), Box::new(Delete))
        .separator()
        .menu(t("Rotate clockwise", "Xoay phải"), Box::new(RotateRight))
        .menu(t("Rotate counterclockwise", "Xoay trái"), Box::new(RotateLeft))
        .menu(
            t("Set as desktop wallpaper", "Đặt làm hình nền"),
            Box::new(SetWallpaper),
        )
        .separator()
        .menu(t("Image information", "Thông tin ảnh"), Box::new(ToggleInfo))
        .menu(t("Properties", "Thuộc tính"), Box::new(Properties))
}
