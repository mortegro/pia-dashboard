//! Dock icon for unbundled runs. A `.app` built by `scripts/bundle-macos.sh`
//! gets its icon from `Contents/Resources/AppIcon.icns`; a bare binary
//! (`cargo run`) has no bundle, so macOS would show the generic executable icon.
//! GPUI has no API for it, hence the direct AppKit call.

/// 512 px render of `assets/app-icon.svg` (regenerate with `scripts/make-icon.sh`).
#[cfg(target_os = "macos")]
const ICON_PNG: &[u8] = include_bytes!("../assets/app-icon.png");

/// Sets the Dock icon. Call on the main thread after the app started; a no-op
/// off the main thread and on other platforms.
pub fn set_dock_icon() {
    #[cfg(target_os = "macos")]
    {
        use objc2::{AllocAnyThread as _, MainThreadMarker};
        use objc2_app_kit::{NSApplication, NSImage};
        use objc2_foundation::NSData;

        let Some(mtm) = MainThreadMarker::new() else {
            tracing::warn!("set_dock_icon called off the main thread");
            return;
        };
        let data = NSData::with_bytes(ICON_PNG);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            tracing::warn!("embedded app icon is not a valid image");
            return;
        };
        // SAFETY: called on the main thread (checked above) with a valid NSImage.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}
