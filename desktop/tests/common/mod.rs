//! Shared UI-test harness plus the synthetic fixture (the real export contains patient names and is never used).
//!
//! No `use gpui_kit::*`: with `test-support` on, that glob also pulls in GPUI's `test` attribute, which would
//! shadow the built-in `#[test]` the `#[gpui_kit::test]` expansion relies on.
#![allow(dead_code)]

use chrono::NaiveDate;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext, WindowBounds,
    WindowOptions, px, size,
};
use parking_lot::{Mutex, MutexGuard};
use pia_dashboard::model::dashboard::Dashboard;
use pia_dashboard::model::import::Entry;
use pia_dashboard::model::tarif::load_tarif_periods;
use pia_dashboard::views::Workspace;
use tempfile::TempDir;

/// `Workspace::new` reads `$PIA_CONFIG_DIR`/`$PIA_TARIF_DIR` synchronously during construction, and saving settings
/// re-reads `$PIA_CONFIG_DIR`. Serializes that mutation against window construction (and against tests that save
/// settings, via [`pin_config_dir`]) so parallel tests in one binary never race on each other's paths.
pub static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Initializes GPUI Kit and registers the app's actions/key bindings.
pub fn boot(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(pia_dashboard::actions::init);
}

/// Boots a `Workspace` with settings in a fresh tempdir and its default tariff folder `<tempdir>/tarife` (empty, so
/// only the embedded tables exist). The returned `TempDir` must stay alive for the rest of the test.
pub fn open_workspace(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, TempDir) {
    let temp = tempfile::tempdir().expect("create temp dir for test config");

    let (handle, workspace) = {
        let _guard = ENV_LOCK.lock();
        // SAFETY: mutation is serialized by `ENV_LOCK`, held until `Workspace::new` (inside `open_window`'s build
        // closure) has already read both variables.
        unsafe {
            std::env::set_var("PIA_CONFIG_DIR", temp.path());
            std::env::remove_var("PIA_TARIF_DIR");
        }
        cx.update(|cx| {
            let bounds = Bounds {
                origin: Point::default(),
                size: size(px(1200.), px(800.)),
            };
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| Workspace::new(window, cx)),
            )
            .expect("open test window")
        })
    };
    (handle, workspace, temp)
}

/// Re-points `$PIA_CONFIG_DIR` at `temp` and holds [`ENV_LOCK`] until the guard drops, for tests whose actions save
/// settings (`Settings::update` resolves the settings path at save time).
pub fn pin_config_dir(temp: &TempDir) -> MutexGuard<'static, ()> {
    let guard = ENV_LOCK.lock();
    // SAFETY: mutation is serialized by `ENV_LOCK`, which the returned guard keeps held.
    unsafe {
        std::env::set_var("PIA_CONFIG_DIR", temp.path());
    }
    guard
}

/// Loads [`sample_entries`] as `test.xls` and renders a frame.
pub fn load_sample(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.load_entries(sample_entries(), "test.xls", window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
}

/// A `Dashboard` over [`sample_entries`] and the embedded tariff tables, for computing expected numbers in-test.
pub fn sample_dashboard() -> Dashboard {
    let mut dashboard = Dashboard::new(load_tarif_periods(None, &[]));
    dashboard.load_entries(sample_entries());
    dashboard
}

/// Six entries of employees "AB" and "CD" (codes `P0114`, priced 144,99 € in the first embedded table,
/// and `X999`, absent from every table → code-missing, 0 €).
///
/// | # | date       | ISO week | employee | code  | menge |
/// |---|------------|----------|----------|-------|-------|
/// | 1 | 2026-02-10 | KW 7     | AB       | P0114 | 1     |
/// | 2 | 2026-02-17 | KW 8     | CD       | X999  | 1     |
/// | 3 | 2026-03-03 | KW 10    | AB       | P0114 | 2     |
/// | 4 | 2026-03-04 | KW 10    | CD       | P0114 | 1     |
/// | 5 | 2026-03-05 | KW 10    | AB       | X999  | 1     |
/// | 6 | 2026-03-06 | KW 10    | CD       | P0114 | 3     |
///
/// Default (Monat) current period is the last month, März 2026, holding entries 3-6 (Februar has 1-2):
/// 4 Leistungen, 2 active employees, AB 2 Leistungen / 2×P0114, CD 2 Leistungen / 4×P0114,
/// total amount 6 × 144,99 € = 869,94 €. March holds 6 weekly chart bars (KW 9 … KW 14), only KW 10
/// non-empty. Woche keeps the week of March 1 (KW 9, empty); one step forward, KW 10 (Mon 2026-03-02..
/// Sun 2026-03-08), holds the same entries 3-6 and 7 daily chart bars (Mo 02.03. … So 08.03.), non-empty on
/// Di 03.03. (289,98 €), Mi 04.03. (144,99 €) and Fr 06.03. (434,97 €); Do 05.03. is X999 (0 €).
/// All 6 entries together: 2 × X999 (0 €), 4 × P0114 rows with menge sum 7 → 1.014,93 €.
/// The Detailtabelle for March lists 4 rows (1 X999).
pub fn sample_entries() -> Vec<Entry> {
    let e = |y: i32, m: u32, d: u32, employee: &str, leistung: &str, menge: f64| Entry {
        date: NaiveDate::from_ymd_opt(y, m, d).unwrap(),
        employee: employee.to_string(),
        leistung: leistung.to_string(),
        menge,
    };
    vec![
        e(2026, 2, 10, "AB", "P0114", 1.0),
        e(2026, 2, 17, "CD", "X999", 1.0),
        e(2026, 3, 3, "AB", "P0114", 2.0),
        e(2026, 3, 4, "CD", "P0114", 1.0),
        e(2026, 3, 5, "AB", "X999", 1.0),
        e(2026, 3, 6, "CD", "P0114", 3.0),
    ]
}
