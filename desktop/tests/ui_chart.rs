//! Verlauf tab: Monat (the default) draws weekly bars, an empty selection shows the no-data hint, Woche draws daily bars.
//! No `use gpui_kit::*`: with `test-support` on, that glob would shadow the built-in `#[test]`.

mod common;

use gpui_kit::{AppContext as _, TestAppContext};
use gpui_kit::test::TestWindowExt;

#[gpui_kit::test]
fn chart_tab_renders_for_week_and_month(cx: &mut TestAppContext) {
    common::boot(cx);
    let (handle, workspace, _temp) = common::open_workspace(cx);
    common::load_sample(cx, handle, &workspace);

    // Monat is the default granularity: the chart shows weekly stacked columns.
    cx.update_window(handle, |_, window, cx| {
        window.press("cmd-3", cx);
        window.render_frame(cx);
        assert!(window.find("chart-stacked").visible());
        assert!(window.find("chart-legend").visible());
        assert!(window.try_find("chart-unsupported").is_none());
        assert!(window.try_find("chart-empty").is_none());
    })
    .unwrap();

    // No employee selected: every total is 0 and the no-data hint replaces the charts.
    cx.update_window(handle, |_, window, cx| {
        window.click("select-none", cx);
        window.render_frame(cx);
        assert!(window.find("chart-empty").visible());
        assert!(window.try_find("chart-stacked").is_none());
        assert!(window.try_find("chart-legend").is_none());
    })
    .unwrap();

    // Back to everyone, Woche (KW 10, one step after the week of March 1): daily columns.
    cx.update_window(handle, |_, window, cx| {
        window.click("select-all", cx);
        window.click("gran-week", cx);
        window.press("cmd-]", cx);
        window.render_frame(cx);
        assert!(window.find("chart-stacked").visible());
        assert!(window.find("chart-legend").visible());
        assert!(window.try_find("chart-unsupported").is_none());
        assert!(window.try_find("chart-empty").is_none());
    })
    .unwrap();
}
