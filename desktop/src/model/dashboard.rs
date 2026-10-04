//! Dashboard state and the queries the views render: selection, periods, overview, detail rows, P* summary, chart bars, tariff status (port of the `state` + render functions of `js/app.js`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;

use super::dates::{Granularity, Period, build_periods, fmt_day_full, to_fixed};
use super::import::Entry;
use super::tarif::{TarifMissing, TarifPeriod, fallback_period, resolve};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Date,
    Employee,
    Leistung,
    Menge,
    Price,
    Amount,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortDir {
    Asc,
    Desc,
}

/// Detailtabelle filter and sort state (`state.detail` in the web app).
#[derive(Clone, Debug, PartialEq)]
pub struct DetailFilter {
    pub amount_from: Option<f64>,
    pub amount_to: Option<f64>,
    pub search: String,
    pub sort_key: SortKey,
    pub sort_dir: SortDir,
}

impl Default for DetailFilter {
    fn default() -> Self {
        Self {
            amount_from: None,
            amount_to: None,
            search: String::new(),
            sort_key: SortKey::Date,
            sort_dir: SortDir::Asc,
        }
    }
}

pub struct Dashboard {
    pub entries: Vec<Entry>,
    /// Sorted unique employee names.
    pub employees: Vec<String>,
    pub selected: BTreeSet<String>,
    pub granularity: Granularity,
    pub periods: Vec<Period>,
    pub period_index: usize,
    pub tarif_periods: Vec<TarifPeriod>,
    pub detail: DetailFilter,
}

/// One Leistung of the current period with its resolved price.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub date: NaiveDate,
    pub employee: String,
    pub leistung: String,
    pub beschreibung: String,
    pub menge: f64,
    pub price: f64,
    pub amount: f64,
    pub missing: Option<TarifMissing>,
    pub period_label: Option<String>,
    /// Priced with the latest active version because no active table covers the date.
    pub fallback: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EmployeeStat {
    pub employee: String,
    pub count: usize,
    pub amount: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub total: usize,
    pub total_amount: f64,
    pub active: usize,
    /// `total / active` rounded like JS `toFixed(1)`, or `"0"` without active employees.
    pub avg: String,
    /// Sorted by amount, descending.
    pub rows: Vec<EmployeeStat>,
    pub max_amount: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeistungGroup {
    pub leistung: String,
    pub beschreibung: String,
    pub menge: f64,
    pub amount: f64,
}

#[derive(Clone, Debug)]
pub struct ChartBar {
    pub period: Period,
    pub short_label: String,
    /// Employee name ascending, amount > 0 only.
    pub per_employee: Vec<(String, f64)>,
    pub total: f64,
}

impl ChartBar {
    pub fn amount_for(&self, employee: &str) -> f64 {
        self.per_employee
            .iter()
            .find(|(name, _)| name == employee)
            .map_or(0.0, |(_, amount)| *amount)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TarifStatus {
    /// Unique `dd.mm.yyyy` dates without any active table, sorted as strings (like the web app).
    pub missing_period_dates: Vec<String>,
    /// Unique `dd.mm.yyyy` dates no active table covers, priced with `fallback_label`'s table instead; sorted
    /// as strings.
    pub fallback_dates: Vec<String>,
    /// Label of the version used for `fallback_dates`.
    pub fallback_label: Option<String>,
    /// Unique Leistungscodes absent from their table, sorted.
    pub unmatched_codes: Vec<String>,
}

impl Dashboard {
    pub fn new(tarif_periods: Vec<TarifPeriod>) -> Self {
        Self {
            entries: Vec::new(),
            employees: Vec::new(),
            selected: BTreeSet::new(),
            granularity: Granularity::Month,
            periods: Vec::new(),
            period_index: 0,
            tarif_periods,
            detail: DetailFilter::default(),
        }
    }

    pub fn is_loaded(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Replaces the data: all employees selected, last period current, detail filter reset.
    pub fn load_entries(&mut self, entries: Vec<Entry>) {
        self.employees = entries
            .iter()
            .map(|e| e.employee.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.selected = self.employees.iter().cloned().collect();
        self.entries = entries;
        self.periods = self.build_all_periods();
        self.period_index = self.periods.len().saturating_sub(1);
        self.detail = DetailFilter::default();
    }

    fn build_all_periods(&self) -> Vec<Period> {
        let min = self.entries.iter().map(|e| e.date).min();
        let max = self.entries.iter().map(|e| e.date).max();
        match (min, max) {
            (Some(min), Some(max)) => build_periods(self.granularity, min, max),
            _ => Vec::new(),
        }
    }

    /// Switches granularity and keeps the period containing the start of the previous one
    /// (`rebuildPeriodsKeepingDate`).
    pub fn set_granularity(&mut self, g: Granularity) {
        let anchor = self
            .current_period()
            .map(|p| p.start)
            .or_else(|| self.entries.first().map(|e| e.date));
        self.granularity = g;
        if self.entries.is_empty() {
            return;
        }
        self.periods = self.build_all_periods();
        let found = anchor.and_then(|a| self.periods.iter().position(|p| p.start <= a && a <= p.end));
        self.period_index = found.unwrap_or(self.periods.len().saturating_sub(1));
    }

    pub fn prev_period(&mut self) -> bool {
        if self.period_index > 0 {
            self.period_index -= 1;
            true
        } else {
            false
        }
    }

    pub fn next_period(&mut self) -> bool {
        if self.period_index + 1 < self.periods.len() {
            self.period_index += 1;
            true
        } else {
            false
        }
    }

    pub fn current_period(&self) -> Option<&Period> {
        self.periods.get(self.period_index)
    }

    pub fn set_selected(&mut self, employee: &str, on: bool) {
        if on {
            self.selected.insert(employee.to_string());
        } else {
            self.selected.remove(employee);
        }
    }

    pub fn select_all(&mut self) {
        self.selected = self.employees.iter().cloned().collect();
    }

    pub fn select_none(&mut self) {
        self.selected.clear();
    }

    /// Same key flips the direction, a new key starts ascending.
    pub fn set_sort(&mut self, key: SortKey) {
        if self.detail.sort_key == key {
            self.detail.sort_dir = match self.detail.sort_dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        } else {
            self.detail.sort_key = key;
            self.detail.sort_dir = SortDir::Asc;
        }
    }

    /// Price of `e` (0 on any tariff miss).
    fn price_of(&self, e: &Entry) -> f64 {
        resolve(&self.tarif_periods, &e.leistung, e.date)
            .tarif
            .map_or(0.0, |t| t.verguetung)
    }

    /// Entries inside `[start, end]` of the selected employees.
    fn selected_in<'a>(&'a self, start: NaiveDate, end: NaiveDate) -> impl Iterator<Item = &'a Entry> + 'a {
        self.entries
            .iter()
            .filter(move |e| start <= e.date && e.date <= end && self.selected.contains(&e.employee))
    }

    pub fn overview(&self) -> Overview {
        let mut total = 0usize;
        let mut order: Vec<EmployeeStat> = Vec::new();
        let mut index: HashMap<&str, usize> = HashMap::new();
        if let Some(p) = self.current_period() {
            for e in self.selected_in(p.start, p.end) {
                total += 1;
                let price = self.price_of(e);
                let ix = *index.entry(e.employee.as_str()).or_insert_with(|| {
                    order.push(EmployeeStat {
                        employee: e.employee.clone(),
                        count: 0,
                        amount: 0.0,
                    });
                    order.len() - 1
                });
                order[ix].count += 1;
                order[ix].amount += price * e.menge;
            }
        }
        let mut rows = order;
        rows.sort_by(|a, b| b.amount.partial_cmp(&a.amount).unwrap_or(Ordering::Equal));
        let total_amount: f64 = rows.iter().map(|r| r.amount).sum();
        let max_amount = rows.first().map_or(0.0, |r| r.amount);
        let active = rows.len();
        let avg = if active > 0 {
            to_fixed(total as f64 / active as f64, 1)
        } else {
            "0".to_string()
        };
        Overview {
            total,
            total_amount,
            active,
            avg,
            rows,
            max_amount,
        }
    }

    /// Current period ∩ selected employees ∩ amount range ∩ search, sorted by `detail`.
    pub fn detail_rows(&self) -> Vec<DetailRow> {
        let d = &self.detail;
        let needle = d.search.trim().to_lowercase();
        let period = self.current_period();
        let mut rows: Vec<DetailRow> = self
            .entries
            .iter()
            .filter(|e| self.selected.contains(&e.employee))
            .filter(|e| period.is_none_or(|p| p.start <= e.date && e.date <= p.end))
            .map(|e| {
                let r = resolve(&self.tarif_periods, &e.leistung, e.date);
                let price = r.tarif.map_or(0.0, |t| t.verguetung);
                DetailRow {
                    date: e.date,
                    employee: e.employee.clone(),
                    leistung: e.leistung.clone(),
                    beschreibung: r.tarif.map(|t| t.beschreibung.clone()).unwrap_or_default(),
                    menge: e.menge,
                    price,
                    amount: price * e.menge,
                    missing: r.missing,
                    period_label: r.period_label.map(str::to_string),
                    fallback: r.fallback,
                }
            })
            .filter(|r| d.amount_from.is_none_or(|from| r.amount >= from))
            .filter(|r| d.amount_to.is_none_or(|to| r.amount <= to))
            .filter(|r| {
                needle.is_empty()
                    || r.leistung.to_lowercase().contains(&needle)
                    || r.employee.to_lowercase().contains(&needle)
                    || r.beschreibung.to_lowercase().contains(&needle)
            })
            .collect();

        let f64_cmp = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or(Ordering::Equal);
        rows.sort_by(|a, b| {
            let ord = match d.sort_key {
                SortKey::Date => a.date.cmp(&b.date),
                SortKey::Employee => a.employee.cmp(&b.employee),
                SortKey::Leistung => a.leistung.cmp(&b.leistung),
                SortKey::Menge => f64_cmp(a.menge, b.menge),
                SortKey::Price => f64_cmp(a.price, b.price),
                SortKey::Amount => f64_cmp(a.amount, b.amount),
            };
            match d.sort_dir {
                SortDir::Asc => ord,
                SortDir::Desc => ord.reverse(),
            }
        });
        rows
    }

    /// Groups the `P*` Leistungen of `rows` by code, ordered numerically by code, then by raw code.
    pub fn leistung_summary(rows: &[DetailRow]) -> Vec<LeistungGroup> {
        let mut groups: Vec<LeistungGroup> = Vec::new();
        let mut index: HashMap<&str, usize> = HashMap::new();
        for r in rows.iter().filter(|r| r.leistung.starts_with(['P', 'p'])) {
            let ix = *index.entry(r.leistung.as_str()).or_insert_with(|| {
                groups.push(LeistungGroup {
                    leistung: r.leistung.clone(),
                    beschreibung: String::new(),
                    menge: 0.0,
                    amount: 0.0,
                });
                groups.len() - 1
            });
            let g = &mut groups[ix];
            g.menge += r.menge;
            g.amount += r.amount;
            if g.beschreibung.is_empty() && !r.beschreibung.is_empty() {
                g.beschreibung = r.beschreibung.clone();
            }
        }
        groups.sort_by(|a, b| {
            code_number(&a.leistung)
                .cmp(&code_number(&b.leistung))
                .then_with(|| a.leistung.cmp(&b.leistung))
        });
        groups
    }

    /// Sub-period bars of the current period (`renderChartView`); `None` without a current period
    /// or when the granularity has no sub-granularity (Tag). Woche shows daily bars like the web app.
    pub fn chart_bars(&self) -> Option<Vec<ChartBar>> {
        let period = self.current_period()?;
        let sub = self.granularity.chart_sub()?;
        let bars = build_periods(sub, period.start, period.end)
            .into_iter()
            .map(|sp| {
                let mut per: BTreeMap<&str, f64> = BTreeMap::new();
                for e in self.selected_in(sp.start, sp.end) {
                    *per.entry(e.employee.as_str()).or_insert(0.0) += self.price_of(e) * e.menge;
                }
                let total: f64 = per.values().sum();
                let per_employee = per
                    .into_iter()
                    .filter(|(_, amount)| *amount > 0.0)
                    .map(|(name, amount)| (name.to_string(), amount))
                    .collect();
                ChartBar {
                    short_label: sub.short(sp.start),
                    period: sp,
                    per_employee,
                    total,
                }
            })
            .collect();
        Some(bars)
    }

    /// Tariff misses and fallbacks over all entries, regardless of period or employee selection.
    pub fn tarif_status(&self) -> TarifStatus {
        let mut dates: BTreeSet<String> = BTreeSet::new();
        let mut fallback_dates: BTreeSet<String> = BTreeSet::new();
        let mut codes: BTreeSet<String> = BTreeSet::new();
        for e in &self.entries {
            let r = resolve(&self.tarif_periods, &e.leistung, e.date);
            if r.fallback {
                fallback_dates.insert(fmt_day_full(e.date));
            }
            match r.missing {
                None => {}
                Some(TarifMissing::Period) => {
                    dates.insert(fmt_day_full(e.date));
                }
                Some(TarifMissing::Code) => {
                    codes.insert(e.leistung.clone());
                }
            }
        }
        TarifStatus {
            missing_period_dates: dates.into_iter().collect(),
            fallback_label: (!fallback_dates.is_empty())
                .then(|| fallback_period(&self.tarif_periods).map(|p| p.label.clone()))
                .flatten(),
            fallback_dates: fallback_dates.into_iter().collect(),
            unmatched_codes: codes.into_iter().collect(),
        }
    }
}

/// Numeric part of a code like `P0114` (leading non-digits stripped); `u64::MAX` when not purely numeric.
fn code_number(code: &str) -> u64 {
    let digits = code.trim_start_matches(|c: char| !c.is_ascii_digit());
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return u64::MAX;
    }
    digits.parse().unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tarif::load_tarif_periods;

    const P0114: f64 = 144.99;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn entry(date: NaiveDate, employee: &str, leistung: &str, menge: f64) -> Entry {
        Entry {
            date,
            employee: employee.into(),
            leistung: leistung.into(),
            menge,
        }
    }

    /// Last week (Mon 2026-03-02..Sun 03-08): entries 3-6.
    fn sample_entries() -> Vec<Entry> {
        vec![
            entry(d(2026, 2, 10), "AB", "P0114", 1.0),
            entry(d(2026, 2, 17), "CD", "X999", 1.0),
            entry(d(2026, 3, 3), "AB", "P0114", 2.0),
            entry(d(2026, 3, 4), "CD", "P0114", 1.0),
            entry(d(2026, 3, 5), "AB", "X999", 1.0),
            entry(d(2026, 3, 6), "CD", "P0114", 3.0),
        ]
    }

    fn loaded() -> Dashboard {
        let mut dash = Dashboard::new(load_tarif_periods(None, &[]));
        dash.load_entries(sample_entries());
        dash
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn load_selects_everyone_and_last_month() {
        let dash = loaded();
        assert!(dash.is_loaded());
        assert_eq!(dash.employees, vec!["AB", "CD"]);
        assert_eq!(dash.selected.len(), 2);
        assert_eq!(dash.granularity, Granularity::Month);
        assert_eq!(dash.current_period().unwrap().start, d(2026, 3, 1));
    }

    #[test]
    fn overview_counts_and_amounts_for_last_period() {
        let o = loaded().overview();
        assert_eq!(o.total, 4);
        assert_eq!(o.active, 2);
        assert_eq!(o.avg, "2.0");
        assert_eq!(o.rows[0].employee, "CD");
        assert_eq!(o.rows[0].count, 2);
        assert!(close(o.rows[0].amount, 4.0 * P0114));
        assert_eq!(o.rows[1].employee, "AB");
        assert_eq!(o.rows[1].count, 2);
        assert!(close(o.rows[1].amount, 2.0 * P0114));
        assert!(close(o.total_amount, 6.0 * P0114));
        assert!(close(o.max_amount, 4.0 * P0114));
    }

    #[test]
    fn overview_avg_rounds_ties_up_like_js() {
        let mut dash = Dashboard::new(load_tarif_periods(None, &[]));
        let day = d(2026, 3, 3);
        // 26 Leistungen over 8 employees: 3.25 → "3.3" (Rust's `{:.1}` would give "3.2")
        let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
        let mut entries = Vec::new();
        for i in 0..26 {
            entries.push(entry(day, names[i % 8], "P0114", 1.0));
        }
        dash.load_entries(entries);
        let o = dash.overview();
        assert_eq!((o.total, o.active), (26, 8));
        assert_eq!(o.avg, "3.3");
    }

    #[test]
    fn overview_without_selection_is_empty() {
        let mut dash = loaded();
        dash.select_none();
        let o = dash.overview();
        assert_eq!((o.total, o.active, o.avg.as_str()), (0, 0, "0"));
        assert!(o.rows.is_empty());
        dash.set_selected("AB", true);
        assert_eq!(dash.overview().active, 1);
    }

    #[test]
    fn granularity_keeps_period_containing_anchor() {
        let mut dash = loaded();
        // March 1 (start of the default Monat) lies in the week of Feb 23.
        dash.set_granularity(Granularity::Week);
        assert_eq!(dash.current_period().unwrap().start, d(2026, 2, 23));
        dash.set_granularity(Granularity::Month);
        assert_eq!(dash.periods.len(), 2);
        assert_eq!(dash.current_period().unwrap().start, d(2026, 2, 1));
        assert_eq!(dash.current_period().unwrap().label, "Februar 2026");
    }

    #[test]
    fn period_navigation_clamps() {
        let mut dash = loaded();
        assert!(!dash.next_period());
        while dash.prev_period() {}
        assert_eq!(dash.period_index, 0);
        assert!(!dash.prev_period());
        assert!(dash.next_period());
    }

    #[test]
    fn search_for_unmatched_code_flags_code_missing() {
        let mut dash = loaded();
        dash.set_granularity(Granularity::Month);
        dash.detail.search = "x999".into();
        let rows = dash.detail_rows();
        assert_eq!(rows.len(), 1); // March only; the February X999 is outside the period
        assert!(rows.iter().all(|r| r.missing == Some(TarifMissing::Code)));
        assert!(rows.iter().all(|r| r.amount == 0.0 && r.price == 0.0));
        assert_eq!(rows[0].employee, "AB");
        assert!(rows[0].period_label.is_some());
    }

    #[test]
    fn detail_rows_amount_range_and_description_search() {
        let mut dash = loaded();
        dash.detail.amount_from = Some(1.0);
        assert_eq!(dash.detail_rows().len(), 3);
        dash.detail.amount_to = Some(P0114 + 1.0);
        assert_eq!(dash.detail_rows().len(), 1);
        dash.detail = DetailFilter::default();
        let desc = dash.detail_rows().iter().find(|r| r.leistung == "P0114").unwrap().beschreibung.clone();
        assert!(!desc.is_empty());
        dash.detail.search = format!("  {desc}  ");
        assert!(dash.detail_rows().iter().all(|r| r.leistung == "P0114"));
    }

    #[test]
    fn uncovered_date_falls_back_and_no_active_table_is_flagged() {
        let mut dash = Dashboard::new(load_tarif_periods(None, &[]));
        dash.load_entries(vec![entry(d(2025, 5, 5), "AB", "P0114", 1.0)]);
        let rows = dash.detail_rows();
        assert_eq!(rows[0].missing, None);
        assert!(rows[0].fallback);
        assert!(rows[0].amount > 0.0);
        assert_eq!(rows[0].period_label.as_deref(), Some("01.07.2026–31.12.2028"));
        let status = dash.tarif_status();
        assert_eq!(status.fallback_dates, vec!["05.05.2025"]);
        assert_eq!(status.fallback_label.as_deref(), Some("01.07.2026–31.12.2028"));
        assert!(status.missing_period_dates.is_empty());

        for period in &mut dash.tarif_periods {
            period.active = false;
        }
        let rows = dash.detail_rows();
        assert_eq!(rows[0].missing, Some(TarifMissing::Period));
        assert_eq!(rows[0].amount, 0.0);
        assert_eq!(rows[0].period_label, None);
        let status = dash.tarif_status();
        assert_eq!(status.missing_period_dates, vec!["05.05.2025"]);
        assert!(status.fallback_dates.is_empty());
        assert_eq!(status.fallback_label, None);
    }

    #[test]
    fn set_sort_toggles_direction() {
        let mut dash = loaded();
        dash.set_sort(SortKey::Amount);
        assert_eq!((dash.detail.sort_key, dash.detail.sort_dir), (SortKey::Amount, SortDir::Asc));
        let asc = dash.detail_rows();
        assert!(asc.windows(2).all(|w| w[0].amount <= w[1].amount));
        dash.set_sort(SortKey::Amount);
        assert_eq!(dash.detail.sort_dir, SortDir::Desc);
        let desc = dash.detail_rows();
        assert!(desc.windows(2).all(|w| w[0].amount >= w[1].amount));
        dash.set_sort(SortKey::Employee);
        assert_eq!(dash.detail.sort_dir, SortDir::Asc);
    }

    #[test]
    fn leistung_summary_groups_p_codes() {
        let dash = loaded();
        let rows = dash.detail_rows();
        let groups = Dashboard::leistung_summary(&rows);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].leistung, "P0114");
        assert_eq!(groups[0].menge, 6.0);
        assert!(close(groups[0].amount, 6.0 * P0114));
        assert!(!groups[0].beschreibung.is_empty());
    }

    #[test]
    fn leistung_summary_orders_numerically_and_ignores_non_p() {
        let row = |code: &str| DetailRow {
            date: d(2026, 3, 2),
            employee: "AB".into(),
            leistung: code.into(),
            beschreibung: String::new(),
            menge: 1.0,
            price: 0.0,
            amount: 0.0,
            missing: None,
            period_label: None,
            fallback: false,
        };
        let rows = [row("P170"), row("p20"), row("X1"), row("P0170"), row("PX")];
        let codes: Vec<_> = Dashboard::leistung_summary(&rows).into_iter().map(|g| g.leistung).collect();
        assert_eq!(codes, vec!["p20", "P0170", "P170", "PX"]);
    }

    #[test]
    fn chart_bars_daily_for_week_and_per_week_for_month() {
        let mut dash = loaded();
        dash.set_granularity(Granularity::Week);
        assert!(dash.next_period());
        let days = dash.chart_bars().unwrap();
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].period.start, d(2026, 3, 2));
        assert_eq!(days[0].short_label, "Mo 02.03.");
        assert_eq!(days[1].period.start, d(2026, 3, 3));
        assert!(close(days[1].total, 2.0 * P0114));
        assert!(close(days.iter().map(|b| b.total).sum::<f64>(), 6.0 * P0114));
        dash.set_granularity(Granularity::Day);
        assert!(dash.chart_bars().is_none());
        dash.set_granularity(Granularity::Month);
        let bars = dash.chart_bars().unwrap();
        let p = dash.current_period().unwrap();
        assert_eq!(bars.len(), build_periods(Granularity::Week, p.start, p.end).len());
        let march_total: f64 = bars.iter().map(|b| b.total).sum();
        assert!(close(march_total, 6.0 * P0114));
        let busy = bars.iter().find(|b| b.period.start == d(2026, 3, 2)).unwrap();
        assert_eq!(busy.short_label, "KW 10");
        assert_eq!(busy.per_employee.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), vec!["AB", "CD"]);
        assert!(close(busy.amount_for("CD"), 4.0 * P0114));
        assert_eq!(busy.amount_for("ZZ"), 0.0);
    }

    #[test]
    fn chart_bars_respect_selection() {
        let mut dash = loaded();
        dash.set_granularity(Granularity::Month);
        dash.set_selected("CD", false);
        let bars = dash.chart_bars().unwrap();
        assert!(bars.iter().all(|b| b.amount_for("CD") == 0.0));
        assert!(close(bars.iter().map(|b| b.total).sum::<f64>(), 2.0 * P0114));
    }

    #[test]
    fn tarif_status_lists_unmatched_codes_over_all_entries() {
        let mut dash = loaded();
        dash.select_none();
        let s = dash.tarif_status();
        assert_eq!(s.unmatched_codes, vec!["X999"]);
        assert!(s.missing_period_dates.is_empty());
    }
}
