//! App-wide actions and key bindings. Add new commands here.

use gpui_kit::{App, KeyBinding, actions};

actions!(
    pia_dashboard,
    [
        OpenFile,
        ToggleFilters,
        ExportCsv,
        ShowOverview,
        ShowDetail,
        ShowChart,
        PrevPeriod,
        NextPeriod,
        OpenSettings
    ]
);

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-o", OpenFile, Some("Workspace")),
        KeyBinding::new("cmd-shift-f", ToggleFilters, Some("Workspace")),
        KeyBinding::new("cmd-e", ExportCsv, Some("Workspace")),
        KeyBinding::new("cmd-1", ShowOverview, Some("Workspace")),
        KeyBinding::new("cmd-2", ShowDetail, Some("Workspace")),
        KeyBinding::new("cmd-3", ShowChart, Some("Workspace")),
        KeyBinding::new("cmd-[", PrevPeriod, Some("Workspace")),
        KeyBinding::new("cmd-]", NextPeriod, Some("Workspace")),
        KeyBinding::new("cmd-,", OpenSettings, Some("Workspace")),
    ]);
    // Annotation mode only exists in debug builds (or with the crate's
    // `inspector` feature); gpui_annotations also binds ⌥⌘A globally.
    if gpui_annotations::is_available() {
        cx.bind_keys([KeyBinding::new(
            "cmd-shift-a",
            gpui_annotations::ToggleAnnotationMode,
            Some("Workspace"),
        )]);
    }
}
