//! Übersicht tab (port of `renderDashboard` + `updateTarifStatus` in
//! `js/app.js`): tariff banners (no active table, fallback version, unmatched
//! codes), the period's Vergütung as headline sum, the Verlauf chart
//! (`chart_panel`) and one compact panel per employee with a share bar, four
//! per row.

use gpui_annotations::AnnotateExt as _;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, alert::Alert, h_flex, progress::Progress, v_flex,
};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::{chart_panel, series_color};

use crate::model::dashboard::Dashboard;
use crate::model::dates::fmt_euro;

/// How many dates a tariff banner lists before ending in " …".
const MAX_LISTED_DATES: usize = 20;

fn listed_dates(dates: &[String]) -> String {
    let more = if dates.len() > MAX_LISTED_DATES { " …" } else { "" };
    format!("{}{more}", dates[..dates.len().min(MAX_LISTED_DATES)].join(", "))
}

pub fn render(dashboard: &Dashboard, cx: &App) -> impl IntoElement + use<> {
    let overview = dashboard.overview();
    let status = dashboard.tarif_status();
    let theme = cx.theme();

    let period_error = (!status.missing_period_dates.is_empty()).then(|| {
        let dates = &status.missing_period_dates;
        let text = format!(
            "Fehler: Für {} Leistungsdatum/-daten ist keine Vergütungstabelle aktiv (Vergütung = 0 €): {}",
            dates.len(),
            listed_dates(dates),
        );
        // `Alert` itself is not observed by the test harness, so the banner
        // sits in an addressable wrapper.
        div()
            .id("tarif-period-error")
            .aria_label(text.clone())
            .test_support()
            .child(Alert::error("tarif-period-error-alert", text))
    });

    let fallback_info = (!status.fallback_dates.is_empty()).then(|| {
        let dates = &status.fallback_dates;
        let text = format!(
            "Hinweis: Für {} Leistungsdatum/-daten gilt keine aktive Vergütungstabelle; berechnet mit der zuletzt \
             beginnenden aktiven Tabelle {}: {}",
            dates.len(),
            status.fallback_label.as_deref().unwrap_or("–"),
            listed_dates(dates),
        );
        div()
            .id("tarif-fallback-info")
            .aria_label(text.clone())
            .test_support()
            .child(Alert::info("tarif-fallback-info-alert", text))
    });

    let code_warning = (!status.unmatched_codes.is_empty()).then(|| {
        let text = format!(
            "Achtung: {} Leistungscode(s) ohne Zuordnung in der Vergütungstabelle (Vergütung = 0 €): {}",
            status.unmatched_codes.len(),
            status.unmatched_codes.join(", "),
        );
        div()
            .id("tarif-warning")
            .aria_label(text.clone())
            .test_support()
            .child(Alert::warning("tarif-warning-alert", text))
    });

    // `aria_label` carries the value so tests (and annotations) can read it without parsing rendered text.
    let amount = SharedString::from(fmt_euro(overview.total_amount));
    let sum = v_flex()
        .id("stat-amount")
        .aria_label(amount.clone())
        .test_support()
        .gap_1()
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("Vergütung im Zeitraum"),
        )
        .child(div().text_3xl().font_bold().child(amount));

    // Four columns keep the list short; the swatch matches the employee's chart color.
    let panels = (!overview.rows.is_empty()).then(|| {
        div()
            .id("employee-panels")
            .test_support()
            .grid()
            .grid_cols(4)
            .gap_3()
            .children(overview.rows.iter().enumerate().map(|(i, r)| {
                let share = if overview.max_amount > 0.0 {
                    (r.amount / overview.max_amount * 100.0) as f32
                } else {
                    0.0
                };
                let color_ix = dashboard
                    .employees
                    .iter()
                    .position(|e| *e == r.employee)
                    .unwrap_or(i);
                v_flex()
                    .id(SharedString::from(format!("row-emp-{i}")))
                    .aria_label(r.employee.clone())
                    .test_support()
                    .min_w_0()
                    .gap_1()
                    .px_2()
                    .py_1p5()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(8.))
                                    .rounded_sm()
                                    .bg(series_color(color_ix, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_semibold()
                                    .child(r.employee.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .justify_between()
                            .child(div().flex_shrink_0().text_sm().font_semibold().child(fmt_euro(r.amount)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{} Leistungen", r.count)),
                            ),
                    )
                    .child(Progress::new(("bar", i)).value(share))
            }))
    });

    v_flex()
        .gap_4()
        .children(period_error)
        .children(fallback_info)
        .children(code_warning)
        .child(sum)
        .child(chart_panel::render(dashboard, cx))
        .children(panels)
        .annotation_scope("Workspace/Overview")
}
