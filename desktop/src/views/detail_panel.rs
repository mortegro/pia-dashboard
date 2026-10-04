//! Detailtabelle tab: amount/search filters, a virtualised, cell-selectable `DataTable` of the current
//! period's Leistungen, the "P*" summary and CSV export. Port of `renderDetailTable` /
//! `renderLeistungSummary` in `js/app.js`; pagination is replaced by the table's virtual scrolling.

use gpui_annotations::AnnotateExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    notification::Notification,
    table::{
        Column, ColumnSort, DataTable, Table, TableBody, TableCell, TableDelegate, TableFooter,
        TableHead, TableHeader, TableRow, TableState,
    },
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, px,
};

use crate::model::dashboard::{Dashboard, DetailRow, SortDir, SortKey};
use crate::model::dates::{fmt_day_full, fmt_euro};
use crate::model::tarif::TarifMissing;

const COLS: usize = 7;

/// Fixed widths of the P* summary's Leistung / Anzahl / Summe columns; Beschreibung takes the rest and truncates.
const W_LEISTUNG: f32 = 110.;
const W_MENGE: f32 = 170.;
const W_AMOUNT: f32 = 150.;

/// The sort the table shows when no header is active (`DetailFilter::default()`).
const DEFAULT_SORT: (SortKey, SortDir) = (SortKey::Date, SortDir::Asc);

/// Maps a table column to the `SortKey` it sorts by; the Beschreibung column (3) is not sortable.
fn sort_key(col_ix: usize) -> Option<SortKey> {
    match col_ix {
        0 => Some(SortKey::Date),
        1 => Some(SortKey::Employee),
        2 => Some(SortKey::Leistung),
        4 => Some(SortKey::Menge),
        5 => Some(SortKey::Price),
        6 => Some(SortKey::Amount),
        _ => None,
    }
}

/// Web tooltip (`tr.title`) of a row, shown on the Leistung cell.
fn tooltip_text(row: &DetailRow) -> Option<String> {
    let fallback = if row.fallback {
        " (Fallback: keine aktive Tabelle deckt das Leistungsdatum ab)"
    } else {
        ""
    };
    match (row.missing, row.period_label.as_deref()) {
        (None, Some(label)) => Some(format!("Vergütungstabelle: {label}{fallback}")),
        (Some(TarifMissing::Period), _) => Some(
            "Keine Vergütungstabelle aktiv (Vergütung = 0 €)".to_string(),
        ),
        (Some(TarifMissing::Code), label) => Some(format!(
            "Vergütungstabelle: {}{fallback} — kein Tarif für diesen Leistungscode gefunden (Vergütung = 0 €)",
            label.unwrap_or("–")
        )),
        (None, None) => None,
    }
}

/// Parses an amount-filter input: `,` is the decimal separator; empty or unparsable means "no bound".
fn parse_amount(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn format_amount(value: Option<f64>) -> String {
    value.map_or_else(String::new, |v| v.to_string().replace('.', ","))
}

/// Excel-friendly CSV: UTF-8 BOM, `;` separators, CRLF line ends; a field containing `;`, `"`, CR or LF
/// is quoted with `"` doubled.
pub fn csv_text(headers: &[String], rows: &[Vec<String>]) -> String {
    fn line(cells: &[String]) -> String {
        cells
            .iter()
            .map(|cell| {
                if cell.contains([';', '"', '\r', '\n']) {
                    format!("\"{}\"", cell.replace('"', "\"\""))
                } else {
                    cell.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(";")
    }
    let text = std::iter::once(line(headers))
        .chain(rows.iter().map(|row| line(row)))
        .collect::<Vec<_>>()
        .join("\r\n");
    format!("\u{FEFF}{text}")
}

/// Drives the Detailtabelle `DataTable`. `rows` mirrors `Dashboard::detail_rows` (already filtered and
/// sorted); the panel re-syncs it whenever the dashboard changes.
struct DetailDelegate {
    rows: Vec<DetailRow>,
    dashboard: Entity<Dashboard>,
    /// The sort the headers currently display. Tracked here so a header click (which the table already
    /// reflects itself) does not trigger `TableState::refresh`, which would reset column widths.
    sort: (SortKey, SortDir),
}

impl DetailDelegate {
    /// Text of one cell; shared by `render_td` and `cell_text` so the CSV export equals what is shown.
    fn cell_string(&self, row_ix: usize, col_ix: usize) -> String {
        let Some(row) = self.rows.get(row_ix) else {
            return String::new();
        };
        match col_ix {
            0 => fmt_day_full(row.date),
            1 => row.employee.clone(),
            2 => row.leistung.clone(),
            3 if row.beschreibung.is_empty() => "–".to_string(),
            3 => row.beschreibung.clone(),
            4 => row.menge.to_string(),
            5 => fmt_euro(row.price),
            _ => fmt_euro(row.amount),
        }
    }
}

impl TableDelegate for DetailDelegate {
    fn columns_count(&self, _: &App) -> usize {
        COLS
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let column = match col_ix {
            0 => Column::new("date", "Datum").width(px(120.)),
            1 => Column::new("employee", "Mitarbeiter").width(px(100.)),
            2 => Column::new("leistung", "Leistung").width(px(90.)),
            3 => Column::new("beschreibung", "Beschreibung").width(px(160.)),
            4 => Column::new("menge", "Menge").text_right().width(px(70.)),
            5 => Column::new("price", "Einzelpreis (€)")
                .text_right()
                .width(px(120.)),
            _ => Column::new("amount", "Vergütung (€)")
                .text_right()
                .width(px(120.)),
        };
        let Some(key) = sort_key(col_ix) else {
            return column;
        };
        let state = match self.sort {
            sort if sort == DEFAULT_SORT => ColumnSort::Default,
            (active, SortDir::Asc) if active == key => ColumnSort::Ascending,
            (active, SortDir::Desc) if active == key => ColumnSort::Descending,
            _ => ColumnSort::Default,
        };
        column.sort(state)
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(key) = sort_key(col_ix) else {
            return;
        };
        // The third header click clears the sort: fall back to the web default (Datum, aufsteigend).
        self.sort = match sort {
            ColumnSort::Default => DEFAULT_SORT,
            ColumnSort::Ascending => (key, SortDir::Asc),
            ColumnSort::Descending => (key, SortDir::Desc),
        };
        let (key, dir) = self.sort;
        // The panel observes the dashboard and re-reads the sorted rows from there.
        self.dashboard.update(cx, |dashboard, cx| {
            dashboard.detail.sort_key = key;
            dashboard.detail.sort_dir = dir;
            cx.notify();
        });
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let row = div().id(("detail-row", row_ix));
        match self.rows.get(row_ix).and_then(|r| r.missing) {
            Some(TarifMissing::Period) => row.bg(theme.danger.opacity(0.15)),
            Some(TarifMissing::Code) => row.bg(theme.warning.opacity(0.2)),
            None => row,
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let mut cell = div()
            .id(("detail-cell", row_ix * COLS + col_ix))
            .w_full()
            .truncate()
            .child(self.cell_string(row_ix, col_ix));
        if col_ix >= 4 {
            cell = cell.text_right();
        }
        if col_ix == 2
            && let Some(text) = self.rows.get(row_ix).and_then(tooltip_text)
        {
            let text = SharedString::from(text);
            cell = cell.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx));
        }
        cell
    }

    fn cell_text(&self, row_ix: usize, col_ix: usize, _: &App) -> String {
        self.cell_string(row_ix, col_ix)
    }
}

pub struct DetailPanel {
    dashboard: Entity<Dashboard>,
    table: Entity<TableState<DetailDelegate>>,
    amount_from: Entity<InputState>,
    amount_to: Entity<InputState>,
    search: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl DetailPanel {
    pub fn new(dashboard: Entity<Dashboard>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let delegate = {
            let state = dashboard.read(cx);
            DetailDelegate {
                rows: state.detail_rows(),
                dashboard: dashboard.clone(),
                sort: (state.detail.sort_key, state.detail.sort_dir),
            }
        };
        let table = cx.new(|cx| {
            TableState::new(delegate, window, cx)
                .cell_selectable(true)
                .row_header(true)
                .col_resizable(true)
                .sortable(true)
                .col_movable(false)
        });
        let amount_from = cx.new(|cx| InputState::new(window, cx).placeholder("min"));
        let amount_to = cx.new(|cx| InputState::new(window, cx).placeholder("max"));
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Suche Leistungscode / Beschreibung…")
        });

        let mut subscriptions = vec![cx.observe_in(&dashboard, window, |this, _, window, cx| {
            this.sync(window, cx);
        })];
        for input in [&amount_from, &amount_to, &search] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.push_filters(cx);
                    }
                },
            ));
        }

        Self {
            dashboard,
            table,
            amount_from,
            amount_to,
            search,
            _subscriptions: subscriptions,
        }
    }

    /// Copies the inputs into `dashboard.detail`; a no-op (no notify) when nothing changed.
    fn push_filters(&mut self, cx: &mut Context<Self>) {
        let from = parse_amount(&self.amount_from.read(cx).value());
        let to = parse_amount(&self.amount_to.read(cx).value());
        let search = self.search.read(cx).value().to_string();
        self.dashboard.update(cx, |dashboard, cx| {
            let filter = &mut dashboard.detail;
            if filter.amount_from == from && filter.amount_to == to && filter.search == search {
                return;
            }
            filter.amount_from = from;
            filter.amount_to = to;
            filter.search = search;
            cx.notify();
        });
    }

    /// Clears the price and search filters (not the sort), like `detailResetFilters`.
    fn reset_filters(&mut self, cx: &mut Context<Self>) {
        self.dashboard.update(cx, |dashboard, cx| {
            dashboard.detail.amount_from = None;
            dashboard.detail.amount_to = None;
            dashboard.detail.search.clear();
            cx.notify();
        });
    }

    /// Re-reads rows and filter state after any dashboard change: refreshes the table rows, drops the
    /// stale cell selection and brings the inputs in line when the filter changed from outside
    /// (new file loaded, reset button).
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (rows, filter) = {
            let dashboard = self.dashboard.read(cx);
            (dashboard.detail_rows(), dashboard.detail.clone())
        };

        if parse_amount(&self.amount_from.read(cx).value()) != filter.amount_from {
            let text = format_amount(filter.amount_from);
            self.amount_from
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if parse_amount(&self.amount_to.read(cx).value()) != filter.amount_to {
            let text = format_amount(filter.amount_to);
            self.amount_to
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if *self.search.read(cx).value() != *filter.search {
            let text = filter.search.clone();
            self.search
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }

        let sort = (filter.sort_key, filter.sort_dir);
        self.table.update(cx, |table, cx| {
            let sort_changed = table.delegate().sort != sort;
            let delegate = table.delegate_mut();
            delegate.rows = rows;
            delegate.sort = sort;
            if sort_changed {
                // Sort changed from outside the headers (e.g. a new file reset it): redraw the arrows.
                table.refresh(cx);
            }
            table.clear_selection(cx);
            cx.notify();
        });
        cx.notify();
    }

    /// Asks for a target file and writes the table, as displayed, as CSV.
    pub fn export_csv(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("leistungen.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        let (headers, rows) = self.table.read(cx).dump(cx);
        match std::fs::write(&path, csv_text(&headers, &rows)) {
            Ok(()) => window.push_notification(
                Notification::success(format!(
                    "{} Zeilen exportiert nach {}",
                    rows.len(),
                    path.display()
                )),
                cx,
            ),
            Err(err) => window.push_notification(Notification::error(err.to_string()), cx),
        }
    }
}

impl Render for DetailPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, radius) = (theme.border, theme.muted_foreground, theme.radius);

        let (count, total, groups) = {
            let rows = &self.table.read(cx).delegate().rows;
            (
                rows.len(),
                rows.iter().map(|r| r.amount).sum::<f64>(),
                Dashboard::leistung_summary(rows),
            )
        };
        let summary_text =
            SharedString::from(format!("{count} Einträge · Summe Vergütung: {}", fmt_euro(total)));

        let card = || {
            v_flex()
                .gap_3()
                .p_4()
                .border_1()
                .border_color(border)
                .rounded(radius)
        };
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);

        let filters = h_flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .p_4()
            .border_1()
            .border_color(border)
            .rounded(radius)
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(label("Vergütung € von"))
                    .child(
                        div()
                            .w(px(100.))
                            .child(Input::new(&self.amount_from).id("detail-amount-from")),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(label("bis"))
                    .child(
                        div()
                            .w(px(100.))
                            .child(Input::new(&self.amount_to).id("detail-amount-to")),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .child(Input::new(&self.search).id("detail-search")),
            )
            .child(
                Button::new("detail-reset")
                    .outline()
                    .small()
                    .label("Preis-/Suchfilter zurücksetzen")
                    .on_click(cx.listener(|this, _, _, cx| this.reset_filters(cx))),
            )
            .child(
                Button::new("export-csv")
                    .outline()
                    .small()
                    .icon(IconName::Download)
                    .label("Als CSV exportieren")
                    .on_click(cx.listener(|this, _, window, cx| this.export_csv(window, cx))),
            );

        let table = if count == 0 {
            div()
                .id("detail-empty")
                .test_support()
                .py_4()
                .text_center()
                .text_color(muted)
                .child("Keine Einträge für diese Filter.")
                .into_any_element()
        } else {
            div()
                .h(px(560.))
                .child(DataTable::new(&self.table).bordered(true))
                .into_any_element()
        };

        let leistungen = if groups.is_empty() {
            div()
                .id("leistung-summary-empty")
                .test_support()
                .py_3()
                .text_center()
                .text_color(muted)
                .child("Keine P-Leistungen für diese Filter.")
                .into_any_element()
        } else {
            let total_menge = SharedString::from(
                groups
                    .iter()
                    .map(|g| g.menge)
                    .sum::<f64>()
                    .to_string(),
            );
            let total_amount =
                SharedString::from(fmt_euro(groups.iter().map(|g| g.amount).sum::<f64>()));
            div()
                .id("leistung-summary")
                .test_support()
                .child(
                    Table::new()
                        .small()
                        .child(
                            TableHeader::new().child(
                                TableRow::new()
                                    .child(TableHead::new().w(px(W_LEISTUNG)).flex_shrink_0().child("Leistung"))
                                    .child(TableHead::new().min_w(px(0.)).child("Beschreibung"))
                                    .child(
                                        TableHead::new()
                                            .text_right()
                                            .w(px(W_MENGE))
                                            .flex_shrink_0()
                                            .child("Anzahl (Summe Mengen)"),
                                    )
                                    .child(
                                        TableHead::new()
                                            .text_right()
                                            .w(px(W_AMOUNT))
                                            .flex_shrink_0()
                                            .child("Summe Erlöse (€)"),
                                    ),
                            ),
                        )
                        .child(TableBody::new().children(groups.iter().map(|g| {
                            let beschreibung = if g.beschreibung.is_empty() {
                                "–".to_string()
                            } else {
                                g.beschreibung.clone()
                            };
                            TableRow::new()
                                .child(
                                    TableCell::new()
                                        .w(px(W_LEISTUNG))
                                        .flex_shrink_0()
                                        .child(g.leistung.clone()),
                                )
                                .child(
                                    TableCell::new().min_w(px(0.)).overflow_hidden().child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(beschreibung),
                                    ),
                                )
                                .child(
                                    TableCell::new()
                                        .text_right()
                                        .w(px(W_MENGE))
                                        .flex_shrink_0()
                                        .child(g.menge.to_string()),
                                )
                                .child(
                                    TableCell::new()
                                        .text_right()
                                        .w(px(W_AMOUNT))
                                        .flex_shrink_0()
                                        .child(fmt_euro(g.amount)),
                                )
                        })))
                        .child(
                            TableFooter::new().child(
                                TableRow::new()
                                    .child(
                                        TableCell::new()
                                            .w(px(W_LEISTUNG))
                                            .flex_shrink_0()
                                            .child(div().font_semibold().child("Gesamt")),
                                    )
                                    .child(TableCell::new().min_w(px(0.)))
                                    .child(
                                        TableCell::new()
                                            .text_right()
                                            .w(px(W_MENGE))
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .id("leistung-summary-total-menge")
                                                    .test_support()
                                                    .aria_label(total_menge.clone())
                                                    .font_semibold()
                                                    .child(total_menge),
                                            ),
                                    )
                                    .child(
                                        TableCell::new()
                                            .text_right()
                                            .w(px(W_AMOUNT))
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .id("leistung-summary-total-amount")
                                                    .test_support()
                                                    .aria_label(total_amount.clone())
                                                    .font_semibold()
                                                    .child(total_amount),
                                            ),
                                    ),
                            ),
                        ),
                )
                .into_any_element()
        };

        v_flex()
            .id("detail-panel")
            .test_support()
            .gap_4()
            .p_4()
            .child(filters)
            .child(
                card().child(table).child(
                    div()
                        .id("detail-summary")
                        .test_support()
                        .aria_label(summary_text.clone())
                        .text_sm()
                        .text_color(muted)
                        .child(summary_text),
                ),
            )
            .child(
                card()
                    .child(
                        div()
                            .font_semibold()
                            .child("Zusammenfassung Leistungen P*"),
                    )
                    .child(leistungen),
            )
            .annotation_scope("Workspace/Detail")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn csv_text_has_bom_crlf_and_quotes_special_fields() {
        let headers = strings(&["Datum", "Beschreibung"]);
        let rows = vec![
            strings(&["19.02.2026", "a;b"]),
            strings(&["20.02.2026", "say \"hi\""]),
            strings(&["21.02.2026", "zwei\nZeilen"]),
        ];
        let text = csv_text(&headers, &rows);
        assert_eq!(
            text,
            "\u{FEFF}Datum;Beschreibung\r\n19.02.2026;\"a;b\"\r\n20.02.2026;\"say \"\"hi\"\"\"\r\n21.02.2026;\"zwei\nZeilen\""
        );
    }

    #[test]
    fn parse_amount_accepts_comma_and_rejects_garbage() {
        assert_eq!(parse_amount("12,5"), Some(12.5));
        assert_eq!(parse_amount(" 3.25 "), Some(3.25));
        assert_eq!(parse_amount(""), None);
        assert_eq!(parse_amount("abc"), None);
    }
}
