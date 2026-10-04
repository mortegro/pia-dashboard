//! Asset source: gpui-kit's default component icons plus the extra Lucide
//! icons this app uses. Add an icon here when using a new `IconName`;
//! unlisted icons render as empty space.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::icon_assets};

icon_assets!(
    AppIcons,
    [
        FolderOpen,
        PanelRight,
        Download,
        ChevronLeft,
        ChevronRight,
        Close,
        Settings,
        FileUp,
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match AppIcons.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(AppIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
