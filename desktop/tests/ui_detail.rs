//! Drives the Detailtabelle tab by element id: tab switch, search filter, summary and reset.
//! No `use gpui_kit::*`: with `test-support` on, that glob would shadow the built-in `#[test]`
//! the `#[gpui_kit::test]` expansion relies on.

mod common;

use common::{boot, load_sample, open_workspace, sample_entries};
use gpui_kit::{AppContext as _, TestAppContext};
use gpui_kit::test::TestWindowExt;
use pia_dashboard::model::dashboard::Dashboard;
use pia_dashboard::model::dates::fmt_euro;
use pia_dashboard::model::tarif::load_tarif_periods;

/// `detail-summary` text for the fixture's current period, optionally narrowed by a search needle.
fn expected_summary(search: &str) -> (usize, String) {
    let mut dashboard = Dashboard::new(load_tarif_periods(None, &[]));
    dashboard.load_entries(sample_entries());
    dashboard.detail.search = search.to_string();
    let rows = dashboard.detail_rows();
    let sum: f64 = rows.iter().map(|r| r.amount).sum();
    (
        rows.len(),
        format!("{} Einträge · Summe Vergütung: {}", rows.len(), fmt_euro(sum)),
    )
}

#[gpui_kit::test]
fn detail_search_filters_rows_and_summary(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, _temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);

    let (all_count, all_summary) = expected_summary("");
    let (x_count, x_summary) = expected_summary("x999");
    // Sanity of the fixture: last week lists 4 rows, one of them X999 (0 €).
    assert_eq!((all_count, x_count), (4, 1));

    // ⌘2 switches to the Detailtabelle (the tab bar children are not addressable by id).
    cx.update_window(handle, |_, window, cx| {
        window.press("cmd-2", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible(), "Detailtabelle not shown after cmd-2");
        assert_eq!(window.find("detail-summary").label(), Some(all_summary.as_str()));
        assert!(window.try_find("detail-empty").is_none());
        assert!(window.try_find("leistung-summary").is_some());
        assert!(window.try_find("leistung-summary-empty").is_none());
        window.click("detail-search", cx);
        window.input("x999", cx);
    })
    .unwrap();

    // Only the X999 row remains; it is not a P* Leistung, so the P* summary is empty.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("detail-summary").label(), Some(x_summary.as_str()));
        assert!(window.try_find("leistung-summary-empty").is_some());
        assert!(window.try_find("leistung-summary").is_none());
        window.click("detail-reset", cx);
    })
    .unwrap();

    // Reset restores the unfiltered period.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("detail-summary").label(), Some(all_summary.as_str()));
        assert!(window.try_find("leistung-summary").is_some());
    })
    .unwrap();
}
