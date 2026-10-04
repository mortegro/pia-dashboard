//! Übersicht tab (port of `renderDashboard` + `updateTarifStatus` in
//! `js/app.js`): tariff banners (no active table, fallback version, unmatched
//! codes), four stat cards and the per-employee table with share bars and a
//! Gesamt footer.

use gpui_annotations::AnnotateExt as _;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    alert::Alert,
    h_flex,
    progress::Progress,
    table::{Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow},
    v_flex,
};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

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

    let cards = h_flex()
        .flex_wrap()
        .gap_3()
        .child(stat_card(
            "stat-total",
            overview.total.to_string(),
            "Leistungen im Zeitraum",
            cx,
        ))
        .child(stat_card(
            "stat-amount",
            fmt_euro(overview.total_amount),
            "Vergütung im Zeitraum",
            cx,
        ))
        .child(stat_card(
            "stat-active",
            overview.active.to_string(),
            "Aktive Mitarbeiter",
            cx,
        ))
        .child(stat_card(
            "stat-avg",
            overview.avg.clone(),
            "Ø Leistungen / Mitarbeiter",
            cx,
        ));

    let table_card = v_flex()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border);

    let table_card = if overview.rows.is_empty() {
        table_card.child(
            div()
                .id("overview-empty")
                .test_support()
                .py_4()
                .text_center()
                .text_color(theme.muted_foreground)
                .child("Keine Daten für diesen Zeitraum / Filter."),
        )
    } else {
        let body_rows = overview.rows.iter().enumerate().map(|(i, r)| {
            let share = if overview.max_amount > 0.0 {
                (r.amount / overview.max_amount * 100.0) as f32
            } else {
                0.0
            };
            TableRow::new()
                .child(
                    TableCell::new().child(
                        div()
                            .id(SharedString::from(format!("row-emp-{i}")))
                            .aria_label(r.employee.clone())
                            .test_support()
                            .child(r.employee.clone()),
                    ),
                )
                .child(TableCell::new().text_right().child(r.count.to_string()))
                .child(TableCell::new().text_right().child(fmt_euro(r.amount)))
                .child(TableCell::new().child(Progress::new(("bar", i)).value(share)))
        });
        let total_count = overview.total.to_string();
        let total_amount = fmt_euro(overview.total_amount);
        table_card.child(
            Table::new()
                .child(
                    TableHeader::new().child(
                        TableRow::new()
                            .child(TableHead::new().child(div().w_full().min_w_0().child("Mitarbeiter")))
                            .child(
                                TableHead::new()
                                    .text_right()
                                    .child(div().w_full().min_w_0().text_right().child("Anzahl Leistungen")),
                            )
                            .child(
                                TableHead::new()
                                    .text_right()
                                    .child(div().w_full().min_w_0().text_right().child("Vergütung (€)")),
                            )
                            .child(TableHead::new()),
                    ),
                )
                .child(TableBody::new().children(body_rows))
                .child(
                    TableFooter::new().child(
                        TableRow::new()
                            .child(TableCell::new().font_semibold().child("Gesamt"))
                            .child(
                                TableCell::new().text_right().font_semibold().child(
                                    div()
                                        .id("total-count")
                                        .aria_label(total_count.clone())
                                        .test_support()
                                        .child(total_count),
                                ),
                            )
                            .child(
                                TableCell::new().text_right().font_semibold().child(
                                    div()
                                        .id("total-amount")
                                        .aria_label(total_amount.clone())
                                        .test_support()
                                        .child(total_amount),
                                ),
                            )
                            .child(TableCell::new().child("–")),
                    ),
                ),
        )
    };

    v_flex()
        .gap_4()
        .children(period_error)
        .children(fallback_info)
        .children(code_warning)
        .child(cards)
        .child(table_card)
        .annotation_scope("Workspace/Overview")
}

/// One headline number: large value, muted caption. `aria_label` carries the
/// value so tests (and annotations) can read it without parsing rendered text.
fn stat_card(id: &'static str, value: String, caption: &'static str, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let value = SharedString::from(value);
    v_flex()
        .id(id)
        .aria_label(value.clone())
        .test_support()
        .flex_1()
        .min_w(px(180.))
        .gap_1()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .child(div().text_2xl().font_semibold().child(value))
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(caption),
        )
}
