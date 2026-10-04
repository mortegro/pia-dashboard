//! Boots the real `Workspace` against throwaway config/tariff env vars and
//! drives it by element id. The harness and the synthetic fixture live in
//! `common`; expected numbers come from the fixture doc comment or are
//! computed in-test from the same `Dashboard` model.

mod common;

use chrono::NaiveDate;
use common::{boot, load_sample, open_workspace, sample_dashboard};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AppContext as _, ExternalPaths, FileDropEvent, InputEvent as _, Point, TestAppContext, px,
};
use pia_dashboard::model::dates::{Granularity, fmt_euro};

#[gpui_kit::test]
fn window_opens_with_empty_state(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, _workspace, _temp) = open_workspace(cx);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("empty-state").visible());
        assert!(window.try_find("filter-panel").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn loading_entries_shows_overview_and_filters(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, _temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);

    // Default granularity is Monat, current period the last month, März (entries 3-6).
    let expected = sample_dashboard().overview();
    assert_eq!(expected.rows.len(), 2, "fixture doc: both employees work in March");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("file-status").label(), Some("test.xls · 6 Leistungen"));
        // The file name lives only in the info button's tooltip.
        assert!(window.find("file-info").visible());
        assert!(window.try_find("empty-state").is_none());
        assert_eq!(
            window.find("stat-amount").label(),
            Some(fmt_euro(expected.total_amount).as_str())
        );
        assert!(window.find("filter-panel").visible());
        assert_eq!(window.find("employee-count").label(), Some("(2/2)"));
        assert!(window.find("row-emp-0").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn deselecting_an_employee_updates_overview(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, _temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);
    // "AB" (emp-0) is gone; "CD" keeps its two Leistungen of March.
    let mut only_cd = sample_dashboard();
    only_cd.set_selected("AB", false);
    let expected = fmt_euro(only_cd.overview().total_amount);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("emp-0", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("employee-count").label(), Some("(1/2)"));
        assert_eq!(window.find("stat-amount").label(), Some(expected.as_str()));
        assert_eq!(window.find("row-emp-0").label(), Some("CD"));
        assert!(window.try_find("row-emp-1").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn granularity_and_period_navigation(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, _temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);

    let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let march = Granularity::Month.label(date(2026, 3, 1), date(2026, 3, 31));
    let february = Granularity::Month.label(date(2026, 2, 1), date(2026, 2, 28));
    let year = Granularity::Year.label(date(2026, 1, 1), date(2026, 12, 31));

    // Monat is the default: no click needed to land on March.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("period-label").label(), Some(march.as_str()));
        // March is the last period: moving forward is clamped.
        window.press("cmd-]", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("period-label").label(), Some(march.as_str()));
        window.press("cmd-[", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("period-label").label(), Some(february.as_str()));
        // February is the first period: moving back is clamped.
        window.press("cmd-[", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("period-label").label(), Some(february.as_str()));
        // The header's J button switches to the year containing February.
        window.click("gran-year", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("period-label").label(), Some(year.as_str()));
    })
    .unwrap();
}

#[gpui_kit::test]
fn dropping_a_non_excel_file_keeps_data_and_notifies(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);
    let not_excel = temp.path().join("notizen.txt");
    std::fs::write(&not_excel, "keine Tabelle").unwrap();
    let expected = fmt_euro(sample_dashboard().overview().total_amount);

    let position = Point::new(px(400.), px(400.));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let paths = ExternalPaths([not_excel.clone()].into_iter().collect());
        window.dispatch_event(FileDropEvent::Entered { position, paths }.to_platform_input(), cx);
        window.dispatch_event(FileDropEvent::Submit { position }.to_platform_input(), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1, "no error notification");
        assert_eq!(window.find("file-status").label(), Some(""));
        // The previously loaded week is still shown.
        assert_eq!(window.find("stat-amount").label(), Some(expected.as_str()));
    })
    .unwrap();
}
