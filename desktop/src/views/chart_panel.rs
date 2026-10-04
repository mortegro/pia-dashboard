//! Verlauf tab: one stacked column per sub-period (a segment per employee) and a legend.
//! Port of `renderChartView` in `js/app.js`.

use std::collections::BTreeSet;

use gpui_annotations::AnnotateExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    TestSupportExt as _, div, px,
};

use super::series_color;
use super::stacked_bar_chart::StackedBarChart;
use crate::model::dashboard::{ChartBar, Dashboard};

const CHART_HEIGHT: f32 = 320.;

/// Renders the Verlauf tab for the dashboard's current period and selection.
pub fn render(dashboard: &Dashboard, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let hint = |id: &'static str, text: &'static str| {
        div()
            .id(id)
            .test_support()
            .py_4()
            .text_center()
            .text_color(theme.muted_foreground)
            .child(text)
    };

    let body = match dashboard.chart_bars() {
        None => hint(
            "chart-unsupported",
            "Der Verlauf ist für die Wochenansicht nicht verfügbar – bitte Monat, Quartal oder Jahr auswählen.",
        )
        .into_any_element(),
        Some(bars) if bars.iter().all(|b| b.total <= 0.0) => {
            hint("chart-empty", "Keine Daten für diesen Zeitraum / Filter.").into_any_element()
        }
        Some(bars) => charts(&bars, &dashboard.employees, cx).into_any_element(),
    };

    v_flex()
        .id("chart-view")
        .test_support()
        .p_4()
        .child(
            div()
                .p_4()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .child(body),
        )
        .annotation_scope("Workspace/Chart")
}

fn charts(bars: &[ChartBar], all_employees: &[String], cx: &App) -> impl IntoElement + use<> {
    // Employees that contribute to at least one bar, as (index in the full sorted list, name):
    // the index is the color index, so an employee keeps its color when others are deselected.
    let present: BTreeSet<&str> = bars
        .iter()
        .flat_map(|b| b.per_employee.iter().map(|(name, _)| name.as_str()))
        .collect();
    let employees: Vec<(usize, String)> = all_employees
        .iter()
        .enumerate()
        .filter(|(_, name)| present.contains(name.as_str()))
        .map(|(ix, name)| (ix, name.clone()))
        .collect();

    let chart = StackedBarChart::new(
        bars.to_vec(),
        employees
            .iter()
            .map(|(ix, name)| (name.clone(), series_color(*ix, cx)))
            .collect(),
    );

    let legend = h_flex()
        .id("chart-legend")
        .test_support()
        .flex_wrap()
        .gap_3()
        .mt_3()
        .children(employees.iter().map(|(ix, employee)| {
            h_flex()
                .id(SharedString::from(format!("chart-legend-{ix}")))
                .test_support()
                .gap_2()
                .items_center()
                .text_sm()
                .child(
                    div()
                        .size(px(12.))
                        .rounded_sm()
                        .bg(series_color(*ix, cx)),
                )
                .child(employee.clone())
        }));

    v_flex()
        .gap_4()
        .child(
            div()
                .id("chart-stacked")
                .test_support()
                .w_full()
                .h(px(CHART_HEIGHT))
                .child(chart),
        )
        .child(legend)
}
