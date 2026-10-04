//! UI. `workspace` is the window root, `overview`/`detail_panel` are the two
//! tab bodies (the Übersicht embeds the Verlauf chart from `chart_panel`),
//! `period_switcher` is the Zeitraum switcher in the header and `filter_panel`
//! is the right-hand Mitarbeiter column. `stacked_bar_chart` is the custom
//! `Plot` the chart draws; `settings_dialog` is the ⌘, Einstellungen dialog.
//! This module also holds the helpers shared by all views.

pub mod chart_panel;
pub mod detail_panel;
pub mod filter_panel;
pub mod overview;
pub mod period_switcher;
pub mod settings_dialog;
pub mod stacked_bar_chart;
pub mod workspace;

pub use workspace::Workspace;

/// The two tab bodies, in tab-bar order (`View as usize` is the tab index).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Overview,
    Detail,
}

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{App, Hsla, Window};

/// Applies an [`crate::settings::AppSettings::theme_mode`] value: `"light"`/
/// `"dark"` pin an explicit [`ThemeMode`], anything else (`None`) delegates
/// to the OS-appearance sync. Shared by `main.rs` (startup and every OS
/// appearance change, so a pinned choice survives one).
pub fn apply_theme(mode: Option<&str>, window: Option<&mut Window>, cx: &mut App) {
    match mode {
        Some("light") => Theme::change(ThemeMode::Light, window, cx),
        Some("dark") => Theme::change(ThemeMode::Dark, window, cx),
        _ => Theme::sync_system_appearance(window, cx),
    }
}

/// Color for the employee at index `ix`, cycling the five theme chart colors.
pub fn series_color(ix: usize, cx: &App) -> Hsla {
    let theme = cx.theme();
    let palette = [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
    ];
    palette[ix % palette.len()]
}
