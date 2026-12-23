//! Icons: GPUI Component's own set plus the extra Lucide glyphs rsphotos uses.
use gpui_kit::{
    AssetSource, Result, SharedString,
    assets::{Assets, icon_assets},
};
use std::borrow::Cow;

icon_assets!(
    Extra,
    [
        ChevronLeft,
        ChevronRight,
        CircleAlert,
        CircleCheck,
        Close,
        Crop,
        Ellipsis,
        Expand,
        FlipHorizontal2,
        FlipVertical2,
        Folder,
        FolderOpen,
        GalleryThumbnails,
        Image,
        ImageOff,
        Images,
        Info,
        Maximize,
        Minimize,
        RotateCcw,
        RotateCw,
        Settings,
        SlidersHorizontal,
        Star,
        StarFill,
        Trash,
        ZoomIn,
        ZoomOut,
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Extra.load(path)? {
            Some(data) => Ok(Some(data)),
            None => Assets.load(path),
        }
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = Assets.list(path)?;
        all.extend(Extra.list(path)?);
        Ok(all)
    }
}
