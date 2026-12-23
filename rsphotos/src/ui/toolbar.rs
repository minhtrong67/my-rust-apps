use super::icon_button;
use crate::{
    app::{Panel, RsPhotos},
    i18n::t,
    shortcuts::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Selectable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::DropdownMenu,
    },
    *,
};

/// Toolbar buttons send the same action as their keyboard shortcut.
fn tool(id: &'static str, icon: IconName, tip: &'static str, action: impl Action + Clone) -> Button {
    icon_button(id, icon, tip).on_click(move |_, window, cx| window.dispatch_action(Box::new(action.clone()), cx))
}

impl RsPhotos {
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let ready = self.decoded().is_some();
        let single = self.files.len() < 2;
        let favorite = self.current().is_some_and(|p| self.favorites.contains(p));
        let zoom = format!("{:.0}%", self.effective_zoom() * 100.0);
        let sep = || div().w(px(1.)).h(px(20.)).mx_1().bg(theme.border);
        h_flex().w_full().justify_center().py_1p5().child(
            h_flex()
                .gap_0p5()
                .p_1()
                .rounded_xl()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_sm()
                .child(tool("prev", IconName::ChevronLeft, t("Previous (←)", "Trước (←)"), Prev).disabled(single))
                .child(tool("next", IconName::ChevronRight, t("Next (→)", "Sau (→)"), Next).disabled(single))
                .child(sep())
                .child(tool("zoom-out", IconName::ZoomOut, t("Zoom out (−)", "Thu nhỏ (−)"), ZoomOut).disabled(!ready))
                .child(
                    Button::new("zoom")
                        .ghost()
                        .label(zoom)
                        .w(px(64.))
                        .disabled(!ready)
                        .tooltip(t("Actual size (1)", "Kích thước thật (1)"))
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(ActualSize), cx)),
                )
                .child(tool("zoom-in", IconName::ZoomIn, t("Zoom in (+)", "Phóng to (+)"), ZoomIn).disabled(!ready))
                .child(tool("fit", IconName::Expand, t("Fit to window (0)", "Vừa cửa sổ (0)"), Fit).disabled(!ready))
                .child(sep())
                .child(
                    tool(
                        "rotl",
                        IconName::RotateCcw,
                        t("Rotate left (Ctrl+Shift+R)", "Xoay trái (Ctrl+Shift+R)"),
                        RotateLeft,
                    )
                    .disabled(!ready),
                )
                .child(
                    tool(
                        "rotr",
                        IconName::RotateCw,
                        t("Rotate right (Ctrl+R)", "Xoay phải (Ctrl+R)"),
                        RotateRight,
                    )
                    .disabled(!ready),
                )
                .child(
                    tool(
                        "edit",
                        IconName::SlidersHorizontal,
                        t("Edit (Ctrl+E)", "Chỉnh sửa (Ctrl+E)"),
                        ToggleEdit,
                    )
                    .selected(self.panel == Panel::Edit)
                    .disabled(!ready),
                )
                .child(sep())
                .child(if favorite {
                    tool(
                        "fav",
                        IconName::StarFill,
                        t("Remove favorite (F)", "Bỏ yêu thích (F)"),
                        ToggleFavorite,
                    )
                    .text_color(theme.primary)
                } else {
                    tool(
                        "fav",
                        IconName::Star,
                        t("Favorite (F)", "Yêu thích (F)"),
                        ToggleFavorite,
                    )
                })
                .child(tool("delete", IconName::Trash, t("Delete (Del)", "Xoá (Del)"), Delete))
                .child(tool(
                    "reveal",
                    IconName::Folder,
                    t("Show in Explorer", "Mở vị trí tệp"),
                    Reveal,
                ))
                .child(
                    tool(
                        "info",
                        IconName::Info,
                        t("Information (Ctrl+I)", "Thông tin (Ctrl+I)"),
                        ToggleInfo,
                    )
                    .selected(self.panel == Panel::Info),
                )
                .child(
                    tool(
                        "strip",
                        IconName::GalleryThumbnails,
                        t("Show / hide filmstrip (Space)", "Ẩn / hiện dải ảnh (Space)"),
                        ToggleFilmstrip,
                    )
                    .selected(self.config.show_filmstrip)
                    .disabled(single),
                )
                .child(tool(
                    "full",
                    IconName::Maximize,
                    t("Fullscreen (F11)", "Toàn màn hình (F11)"),
                    ToggleFullscreen,
                ))
                .child({
                    let focus = self.focus.clone();
                    icon_button("more", IconName::Ellipsis, t("More", "Thêm")).dropdown_menu(move |menu, _, _| {
                        menu.action_context(focus.clone())
                            .menu(t("Save as…", "Lưu thành…"), Box::new(SaveAs))
                            .menu(t("Copy image", "Chép ảnh"), Box::new(CopyImage))
                            .menu(t("Rename…", "Đổi tên…"), Box::new(Rename))
                            .menu(t("Move to…", "Chuyển tới…"), Box::new(MoveTo))
                            .menu(t("Set as wallpaper", "Đặt làm hình nền"), Box::new(SetWallpaper))
                            .separator()
                            .menu(
                                t("Favorites only / whole folder", "Chỉ yêu thích / cả thư mục"),
                                Box::new(ShowFavorites),
                            )
                            .menu(t("Filmstrip", "Dải ảnh"), Box::new(ToggleFilmstrip))
                            .menu(t("Keyboard shortcuts", "Phím tắt"), Box::new(ShowHelp))
                    })
                }),
        )
    }
}
