# PIA — Dashboard desktop migration

**Stack:** `gpui-kit` 0.7.0 (= `gpui-pre` 0.3.7 + `gpui-component` 0.7.0 + `gpui-base` 0.7.0), `calamine` 0.36.1 (`dates`), `rfd` 0.17, `chrono` 0.4, `serde`/`toml`/`dirs`/`tracing`, `gpui-annotations` (path dep). All signatures below were read from `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/…` unless marked `[UNVERIFIED]`.

## Context

The repo is a Deno + Bootstrap + SheetJS browser dashboard ("Leistungen je Mitarbeiter"): load an `.xls`/`.xlsx` export, match every Leistung row against dated Vergütungstabellen CSVs in `pia-verträge/`, show an Übersicht (stat cards + per-employee table), a Detailtabelle (filter/sort/paginate rows, P* summary) and a Verlauf chart, with a right-hand Zeitraum & Mitarbeiter filter drawer. The ask: migrate it to a native gpui-kit desktop app in a new `desktop/` crate, using gpui-component's chart module for the Verlauf tab and its `DataTable` (virtualized, cell-selectable, CSV export) for the Detailtabelle, and record the chart-library survey (incl. "why not upstream gpui") in the rust-gpui skill. The web app stays untouched and keeps working.

End state: `cd desktop && cargo run` opens "PIA Dashboard"; every behaviour of `js/app.js` is reproduced (same German strings, same numbers for the same file), `cargo test` passes model + UI tests, and `~/.agents/skills/rust-gpui/setup.md` names the rejected chart crates.

## Global decisions

- **Location:** new crate at `desktop/` (`[package] name = "pia-dashboard"`, edition 2024, binary `pia-dashboard`). No Cargo workspace. Nothing under the repo root except `desktop/` and `.gitignore` (`desktop/target/`) changes. Web files (`index.html`, `js/`, `css/`, `vendor/`, `main.ts`, `deno.json`, Docker files) are NOT edited.
- **Dates:** `chrono::NaiveDate`, periods are inclusive `[start, end]` (the JS uses end-of-day timestamps; with day precision inclusive end is identical).
- **Money:** `f64`; `fmt_euro(v) -> String` renders `1.234,56 €` (German thousands `.`, decimal `,`, 2 decimals, NBSP-free plain space). Hand-rolled in `model/dates.rs`; no locale crate (none needed for one format).
- **Menge:** `f64` (JS `Number`); displayed with `{}` (prints `2` for `2.0`).
- **Strings:** every user-visible German string is copied from `index.html` / `js/app.js`, except the ASCII fallbacks `fuer`→`für`, `Eintraege`→`Einträge`, `Naechster`→`Nächster` (desktop UI is full Unicode).
- **Ids:** every interactive or asserted element has a stable kebab `.id("…")` (custom `div`s add `.test_support()`), listed per step below. Each view root ends with `.annotation_scope("…")`.
- **Colors:** only `cx.theme()` colors. Employee series color = `[chart_1..chart_5][ix % 5]` (theme has 5 chart colors; the web's 10 literals are dropped). Row tints: `theme.danger.opacity(0.15)` (no tariff period), `theme.warning.opacity(0.2)` (code not in table).
- **Env/path precedence** (skill invariant): `PIA_CONFIG_DIR` → `dirs::config_dir()/pia-dashboard` for `settings.toml`; `PIA_TARIF_DIR` → `settings.tarif_dir` → embedded CSVs for tariffs.
- **Threads:** everything (calamine, CSV parse, `rfd`, CSV export) runs synchronously on the main thread inside the click/action handler; files are ≤ a few MB. No Tokio.
- **Errors:** `ImportError` / `TarifError` enums whose `Display` is the German user text; UI shows them via `window.push_notification(Notification::error(msg), cx)` (`gpui_component::WindowExt::push_notification`, `window_ext.rs:66`).
- **Not supported:** `.xml` (SpreadsheetML 2003) input — calamine has no XML 2003 reader; the file picker filter omits it. Pagination (50/page) is replaced by `DataTable` virtual scrolling.

## Explicitly not adding

| crate | reason |
|---|---|
| `gpui-charts` 0.1.0 | depends on upstream `gpui ^0.2.2` (crates.io deps API); type-incompatible with `gpui-pre` 0.3.7 (`Window`/`App`/`Element` are different types). Also only baseline `BarPlot`/`LinePlot`/`PointsPlot`, no stacking. 1 release, 28 downloads. |
| `gpui-d3rs` 0.5.10 / `gpui-px` 0.5.10 | depend on upstream `gpui ^0.2` + `gpui-ui-kit`, pull `wgpu 25`, `reqwest`, `tokio`, `autoeq`; docs.rs build of 0.5.10 failed. Same type incompatibility. |
| upstream `gpui` 0.2.2 instead of gpui-kit | last upstream release 2025-10-22 (11 months behind `gpui-pre` 0.3.7 = zed@1a28cff, 2026-09-28). `gpui-component` ≥ 0.6.0 pins `gpui-pre =0.3.7`; only ≤ 0.5.1 (2026-02-05) builds on upstream `gpui`. Switching would lose `DataTable`, the chart module, `#[gpui_kit::test]` + `TestWindowExt`, and `gpui-annotations`, to gain `gpui-charts` which cannot stack bars either. Decision: stay on gpui-kit. |
| `plotters` | bitmap backend only → would need an `img()` bridge, no hover tooltips, blurry at HiDPI. |
| `rusqlite`, `keyring`, `genai`, `tokio` | no persistence beyond settings, no secrets, no AI in this app. |
| `rust_xlsxwriter` (dev) | not needed: parser tests build `calamine::Range<Data>` in memory (`Range::new` + `set_value`, `calamine-0.36.1/src/lib.rs:728,1016`). |

## Approach

Steps are ordered so the crate builds and `cargo test` passes after each. Steps 2, 3 are independent of each other; 4 depends on 2+3; 5–8 depend on 4; 9 depends on 5–8; 10 is independent of all code steps.

### Step 1 — Crate skeleton, settings, actions, empty window, UI test harness

`desktop/Cargo.toml`:

```toml
[package]
name = "pia-dashboard"
version = "0.1.0"
edition = "2024"

[dependencies]
gpui-kit = "0.7.0"
gpui-pre-platform = { version = "=0.3.7", features = ["runtime_shaders"] }
gpui-annotations = { path = "/Users/matthias/devBench/gpui-local/crates/gpui-annotations" }
calamine = { version = "0.36.1", features = ["dates"] }
rfd = "0.17"
chrono = "0.4"
serde = { version = "1", features = ["derive"] }
toml = "1"
dirs = "7"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }

[dev-dependencies]
gpui-kit = { version = "0.7.0", features = ["test-support"] }
tempfile = "3"
parking_lot = "0.12"

[profile.dev.package."*"]
opt-level = 2
```

Files (each opens with a `//!` line saying what it owns):

- `src/main.rs` — copy the boot order of `gpui-local/src/main.rs` verbatim, substituting: `EnvFilter::new("pia_dashboard=info")`, `AnnotationConfig::new("PIA", env!("CARGO_MANIFEST_DIR"))`, window title `"PIA Dashboard"`, size `size(px(1200.), px(800.))`, root `cx.new(|cx| Workspace::new(window, cx))`.
- `src/lib.rs` — `pub mod actions; pub mod assets; pub mod settings; pub mod model; pub mod views;`
- `src/assets.rs` — `icon_assets!(AppIcons, [FolderOpen, PanelRight, Download, ChevronLeft, ChevronRight, Close])` + the `AssetSource` fallback to `gpui_kit::assets::Assets` exactly as `gpui-local/src/assets.rs`. (Icon names: use the `IconName` variants that exist in `gpui_kit::assets`; if a listed name does not exist, pick the closest existing one and keep the id names below unchanged.)
- `src/settings.rs` — copy `gpui-local/src/settings.rs` structure (AppSettings / `Settings(Entity<AppSettings>)` global / `get` / `update` / `load` never fails / `save` creates dir), with:

```rust
#[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct AppSettings {
    #[serde(default)] pub tarif_dir: Option<PathBuf>,
    #[serde(default)] pub theme_mode: Option<String>,
}
impl AppSettings {
    pub fn config_path() -> PathBuf        // $PIA_CONFIG_DIR/settings.toml else dirs::config_dir()/pia-dashboard/settings.toml
    pub fn resolved_tarif_dir(&self) -> Option<PathBuf>  // $PIA_TARIF_DIR, else self.tarif_dir, else None
}
```
  Drop the keychain helpers and AI fields. Unit test (copy pattern from `gpui-local/src/settings.rs:243-275`, with `ENV_LOCK`): round-trip `tarif_dir` through a tempdir `PIA_CONFIG_DIR`.
- `src/actions.rs`:

```rust
actions!(pia_dashboard, [OpenFile, ToggleFilters, ExportCsv, ShowOverview, ShowDetail, ShowChart, PrevPeriod, NextPeriod]);
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-o", OpenFile, Some("Workspace")),
        KeyBinding::new("cmd-shift-f", ToggleFilters, Some("Workspace")),
        KeyBinding::new("cmd-e", ExportCsv, Some("Workspace")),
        KeyBinding::new("cmd-1", ShowOverview, Some("Workspace")),
        KeyBinding::new("cmd-2", ShowDetail, Some("Workspace")),
        KeyBinding::new("cmd-3", ShowChart, Some("Workspace")),
        KeyBinding::new("cmd-[", PrevPeriod, Some("Workspace")),
        KeyBinding::new("cmd-]", NextPeriod, Some("Workspace")),
    ]);
}
```
- `src/model/mod.rs` — `pub mod dates; pub mod import; pub mod tarif; pub mod dashboard;` (files added in steps 2–4; create empty modules now).
- `src/views/mod.rs` — `pub mod workspace; pub use workspace::Workspace;` plus `pub fn apply_theme(mode: Option<&str>, window, cx)` copied from `gpui-local/src/views/mod.rs`, and `pub fn series_color(ix: usize, cx: &App) -> Hsla` (cycles `cx.theme().chart_1..chart_5`, like `gpui-local/src/views/timeline.rs:90-101`).
- `src/views/workspace.rs` — `Workspace { focus_handle: FocusHandle, _subscriptions: Vec<Subscription> }` for now; `render`: `v_flex().size_full().key_context("Workspace").track_focus(&self.focus_handle)` containing a header `h_flex().id("header")` with `div().id("app-title").test_support().child("Leistungen je Mitarbeiter")`, and a body `div().id("empty-state").test_support()` with text "Lade eine konsolidierte Leistungen-Tabelle, um das Dashboard zu befüllen."; `.annotation_scope("Workspace")` last. `new()` focuses `focus_handle` (`window.focus(&handle)`) so bindings work from the first frame.
- `tests/ui.rs` — copy the harness head of `gpui-local/tests/ui.rs:1-52`: `static ENV_LOCK`, `open_workspace(cx) -> (AnyWindowHandle, Entity<Workspace>, TempDir)` which sets `PIA_CONFIG_DIR` to the tempdir and `PIA_TARIF_DIR` to `/nonexistent-tarif-dir` under the lock; one test `window_opens_with_empty_state`: `cx.update(gpui_kit::init); cx.update(pia_dashboard::actions::init); open_workspace; render_frame; assert!(window.find("empty-state").visible())`.

Acceptance: `cd desktop && cargo check --all-targets` clean; `cargo run` opens a window titled "PIA Dashboard" showing the empty-state text; `cargo test` passes 2 tests.

### Step 2 — Date helpers and tariff model (`model/dates.rs`, `model/tarif.rs`)

`src/model/dates.rs` (pure functions, port of `js/app.js:31-121,629-631`):

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Granularity { Day, Week, Month, Quarter, Year }
impl Granularity {
    pub fn floor(self, d: NaiveDate) -> NaiveDate;           // Day: d; Week: Monday; Month: 1st; Quarter: 1st of Jan/Apr/Jul/Oct; Year: Jan 1
    pub fn add(self, start: NaiveDate, n: i64) -> NaiveDate; // n units after the floored start (JS GRAN.add)
    pub fn end(self, start: NaiveDate) -> NaiveDate;         // inclusive last day: Day→start; Week→start+6; Month→last day; Quarter→last day of 3rd month; Year→Dec 31
    pub fn label(self, start: NaiveDate, end: NaiveDate) -> String;
        // Day: "{Wd}, dd.mm.yyyy" (Wd ∈ So Mo Di Mi Do Fr Sa); Week: "KW {iso} · dd.mm.–dd.mm.yyyy" (end's year);
        // Month: "{Monat} yyyy" (Januar…Dezember); Quarter: "Q{n} yyyy"; Year: "yyyy"
    pub fn short(self, start: NaiveDate) -> String;           // Day: "{Wd} dd.mm."; Week: "KW {iso}"; Month: first 3 chars of month name; Quarter: "Q{n}"; Year: "yyyy"
    pub fn chart_sub(self) -> Option<Granularity>;            // Week→Day, Month→Week, Quarter→Month, Year→Month, Day→None  (js/app.js:97)
}
#[derive(Clone, PartialEq, Debug)]
pub struct Period { pub start: NaiveDate, pub end: NaiveDate, pub label: String }
pub fn build_periods(g: Granularity, min: NaiveDate, max: NaiveDate) -> Vec<Period>; // cursor = g.add(first_floor, i) while cursor <= g.floor(max) && i < 3000
pub fn fmt_day(d: NaiveDate) -> String;       // "dd.mm."
pub fn fmt_day_full(d: NaiveDate) -> String;  // "dd.mm.yyyy"
pub fn fmt_euro(v: f64) -> String;            // "1.234,56 €"; negative values keep a leading "-"
pub fn excel_serial_to_date(serial: f64) -> NaiveDate; // NaiveDate(1899-12-30) + floor(serial) days (== JS excelSerialToDate)
```
ISO week via `d.iso_week().week()`.

Unit tests (`#[cfg(test)]` in the file): `fmt_euro(1234.5) == "1.234,56 €"`, `fmt_euro(0.0) == "0,00 €"`; `Week.label(2026-03-02, 2026-03-08) == "KW 10 · 02.03.–08.03.2026"`; `build_periods(Month, 2026-01-15, 2026-03-02)` has 3 periods Jan/Feb/Mär with labels "Januar 2026"…; `excel_serial_to_date(46072.0) == 2026-02-19`.

`src/model/tarif.rs` (port of `js/app.js:198-254` and `main.ts`):

```rust
pub struct Tarif { pub geb_nr: String, pub verguetung: f64, pub kategorie: String, pub minuten: String, pub beschreibung: String }
pub struct TarifPeriod { pub start: NaiveDate, pub end: NaiveDate, pub label: String /* "dd.mm.yyyy–dd.mm.yyyy" */, pub map: HashMap<String, Tarif> }
#[derive(Debug)]
pub enum TarifError { Empty, UnknownFormat, NoRows }
impl Display for TarifError  // Empty: "Vergütungstabelle ist leer."; UnknownFormat: "Unbekanntes Format der Vergütungstabelle: Spalten 'Geb.Nr.' und 'Verguetung_EUR' wurden nicht gefunden."; NoRows: "Keine gültigen Zeilen in der Vergütungstabelle gefunden."
pub fn parse_tarif_csv(text: &str) -> Result<HashMap<String, Tarif>, TarifError>;
    // ';'-separated; header row gives column indexes; rows whose Geb.Nr. is not all-digits are skipped; price: remove '.', ',' → '.', parse f64 (skip NaN); beschreibung = cols[idx..].join(";"); key = exact Geb.Nr. string (leading zeros matter: "0170" ≠ "170")
pub fn period_from_filename(name: &str) -> Option<(NaiveDate, NaiveDate)>;
    // "PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv" exactly (prefix/suffix strip + two 8-digit groups), else None
pub const EMBEDDED: &[(&str, &str)] = &[
    ("PIA-Leistungen-Preise-20260101-20260630.csv", include_str!("../../../pia-verträge/PIA-Leistungen-Preise-20260101-20260630.csv")),
    ("PIA-Leistungen-Preise-20260701-20281231.csv", include_str!("../../../pia-verträge/PIA-Leistungen-Preise-20260701-20281231.csv")),
];
pub fn load_tarif_periods(dir: Option<&Path>) -> Vec<TarifPeriod>;
    // if dir is Some and read_dir yields ≥1 file matching period_from_filename → parse those (log warn + skip a file that fails to parse); otherwise (None, unreadable, or no matching file) → parse EMBEDDED (log info "using embedded tariff tables"). Sort by start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TarifMissing { Period, Code }
pub struct Resolved<'a> { pub tarif: Option<&'a Tarif>, pub missing: Option<TarifMissing>, pub period_label: Option<&'a str> }
pub fn resolve<'a>(periods: &'a [TarifPeriod], code: &str, date: NaiveDate) -> Resolved<'a>;
    // period = first with start <= date <= end; none → missing Period. lookup: strip leading non-digits from code; must be all digits; map.get → tarif or missing Code
```

Unit tests: `parse_tarif_csv` on a 3-line inline CSV (`Bereich;Kategorie;Entgeltschluessel;Geb.Nr.;Minuten;Verguetung_EUR;Leistungsbeschreibung` + rows `…;0170;…;12,34;A;B` and `…;170;…;1.234,50;C`) → keys "0170" and "170", verguetung 12.34 / 1234.5, beschreibung "A;B"; `period_from_filename("PIA-Leistungen-Preise-20260701-20281231.csv") == Some((2026-07-01, 2028-12-31))`, `None` for other names; `load_tarif_periods(None).len() == 2` and resolve("P0114", 2026-02-19) finds a tarif from the first embedded table; `load_tarif_periods(Some(tempdir with one valid csv))` returns 1 period; `load_tarif_periods(Some(empty tempdir))` falls back to 2 embedded.

Acceptance: `cargo test model::` passes the listed tests.

### Step 3 — Workbook import (`model/import.rs`)

Port of `js/app.js:123-196,777-803`.

```rust
#[derive(Clone, PartialEq, Debug)]
pub struct Entry { pub date: NaiveDate, pub employee: String, pub leistung: String, pub menge: f64 }
#[derive(Debug)]
pub enum ImportError { Open(String), NoSheet, UnknownFormat, NoRows }
impl Display for ImportError
    // Open(e): "Datei konnte nicht gelesen werden: {e}"; NoSheet: "Die Datei enthält kein Tabellenblatt.";
    // UnknownFormat: "Unbekanntes Dateiformat: Spalten 'Datum', 'Arzt' und 'Leistung' wurden nicht gefunden."; NoRows: "Keine Leistungszeilen in der Datei gefunden."
pub fn read_entries(path: &Path) -> Result<Vec<Entry>, ImportError>;
    // calamine::open_workbook_auto(path) (auto.rs:35) → .worksheet_range_at(0) (lib.rs:370) → extract_entries; empty Vec → NoRows
pub fn extract_entries(range: &calamine::Range<calamine::Data>) -> Result<Vec<Entry>, ImportError>;
    // header row = first row whose trimmed string cells contain "Datum", "Arzt", "Leistung" (column indexes taken from that row; "Menge" optional);
    // data rows after it: skip when Leistung cell is empty/blank, when date cell unparsable, when Arzt empty; menge = numeric > 0 else 1.0
fn parse_date_cell(cell: &calamine::Data) -> Option<NaiveDate>;
    // Data::DateTime(dt) → dt.as_datetime()?.date() (datatype.rs:791); Data::Float(f)|Int(i) → excel_serial_to_date; Data::String(s) → "dd.mm.yyyy" or "dd.mm.yy" (yy → 20yy) prefix; else None
fn cell_string(cell: &Data) -> String  // String → trimmed; Int/Float → formatted ("{}"); others → ""
```

Unit tests build a `Range<Data>` with `Range::new((0,0),(6,12))` + `set_value`: a title row, the header row at row 2 with `Datum` col 0, `Arzt` col 4, `Leistung` col 5, `Menge` col 11 (mirrors the real export), a "Patient : …" row, two data rows (one `Data::Float(46072.0)` date, one `Data::DateTime`), a "Summe:" row → exactly 2 entries with dates 2026-02-19 / …, menge 2.0 and 1.0; a range without the header → `UnknownFormat`; `read_entries(Path::new("/nonexistent.xls"))` → `Open(_)`.

Acceptance: `cargo test model::import` passes; a throwaway `examples/dump.rs` run once against the real export (`cargo run --example dump -- "../Leistungen je Anforderer-Erbringer (BOLZ, 01.10.2026 14-09).xls"`) prints entry count > 1000 and the first entry; delete the example afterwards (the file contains patient names — never commit output).

### Step 4 — Dashboard state and queries (`model/dashboard.rs`)

Pure struct (no GPUI types) holding what `state` holds in `js/app.js:11-29` and answering the four render functions as data.

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum SortKey { Date, Employee, Leistung, Menge, Price, Amount }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum SortDir { Asc, Desc }
#[derive(Clone, Debug, PartialEq)]
pub struct DetailFilter { pub amount_from: Option<f64>, pub amount_to: Option<f64>, pub search: String, pub sort_key: SortKey, pub sort_dir: SortDir }
impl Default for DetailFilter  // sort_key Date, Asc

pub struct Dashboard {
    pub entries: Vec<Entry>,
    pub employees: Vec<String>,            // sorted unique
    pub selected: BTreeSet<String>,
    pub granularity: Granularity,          // default Week
    pub periods: Vec<Period>,
    pub period_index: usize,
    pub tarif_periods: Vec<TarifPeriod>,
    pub detail: DetailFilter,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow { pub date: NaiveDate, pub employee: String, pub leistung: String, pub beschreibung: String, pub menge: f64, pub price: f64, pub amount: f64, pub missing: Option<TarifMissing>, pub period_label: Option<String> }
pub struct EmployeeStat { pub employee: String, pub count: usize, pub amount: f64 }
pub struct Overview { pub total: usize, pub total_amount: f64, pub active: usize, pub avg: String /* format!("{:.1}") or "0" */, pub rows: Vec<EmployeeStat> /* amount desc */, pub max_amount: f64 }
pub struct LeistungGroup { pub leistung: String, pub beschreibung: String, pub menge: f64, pub amount: f64 }
pub struct ChartBar { pub period: Period, pub short_label: String, pub per_employee: Vec<(String, f64)> /* name asc, amount > 0 only */, pub total: f64 }
impl ChartBar { pub fn amount_for(&self, employee: &str) -> f64 }
pub struct TarifStatus { pub missing_period_dates: Vec<String> /* unique "dd.mm.yyyy", sorted */, pub unmatched_codes: Vec<String> /* unique, sorted */ }

impl Dashboard {
    pub fn new(tarif_periods: Vec<TarifPeriod>) -> Self;
    pub fn is_loaded(&self) -> bool;                      // !entries.is_empty()
    pub fn load_entries(&mut self, entries: Vec<Entry>);  // employees, selected=all, periods=build_periods(granularity, min, max), period_index=last, detail=Default
    pub fn set_granularity(&mut self, g: Granularity);    // js rebuildPeriodsKeepingDate: anchor = current period start (or entries[0].date), find period containing anchor else last
    pub fn prev_period(&mut self) -> bool; pub fn next_period(&mut self) -> bool;  // clamp; return whether changed
    pub fn current_period(&self) -> Option<&Period>;
    pub fn set_selected(&mut self, employee: &str, on: bool); pub fn select_all(&mut self); pub fn select_none(&mut self);
    pub fn set_sort(&mut self, key: SortKey);             // same key → flip dir; new key → Asc
    pub fn overview(&self) -> Overview;                   // js renderDashboard: current period ∩ selected; per-employee count/amount; sorted amount desc
    pub fn detail_rows(&self) -> Vec<DetailRow>;          // js getDetailFiltered + sortDetailRows; search needle lowercase against leistung/employee/beschreibung
    pub fn leistung_summary(rows: &[DetailRow]) -> Vec<LeistungGroup>; // rows whose leistung starts with 'P'/'p'; first non-empty beschreibung wins; sort key (digits-only part parsed as u64 else u64::MAX, raw code)
    pub fn chart_bars(&self) -> Option<Vec<ChartBar>>;    // None when no current period or granularity.chart_sub() is None; bars = build_periods(sub, p.start, p.end) each summed per selected employee
    pub fn tarif_status(&self) -> TarifStatus;            // over ALL entries (not filtered), js updateTarifStatus
}
```
`amount = price * menge`, price = 0 when tariff missing (both kinds). Period filter: `period.start <= e.date && e.date <= period.end`.

Unit tests with a 6-entry fixture `fn sample_entries() -> Vec<Entry>` (two employees "AB"/"CD", codes "P0114" (in embedded table) and "X999" (not), dates spanning Feb–Mar 2026) and `load_tarif_periods(None)`: `overview()` counts/amounts for the last Week period; `set_granularity(Month)` keeps the period containing the previous anchor; `detail_rows()` with `search = "x999"` returns only those rows with `missing == Some(Code)` and amount 0; `set_sort(Amount)` twice → Desc; `leistung_summary` groups "P0114" with summed menge; `chart_bars()` is `None` under `Week` and `Some` with one bar per week under `Month`; `tarif_status().unmatched_codes == ["X999"]`.

Expose `pub fn sample_entries()` under `#[cfg(any(test, feature = "test-fixtures"))]`? No: put it in `tests/common/mod.rs` (`tests/ui.rs` does `mod common;`) and duplicate nothing in unit tests — unit tests define their own tiny fixture inline. (Two fixtures is acceptable; sharing would require a public test-only API.)

Acceptance: `cargo test model::dashboard` passes.

### Step 5 — Workspace wiring: load file, header, tabs, filter column, Übersicht

Depends on 1–4. Files: `views/workspace.rs`, new `views/overview.rs`, new `views/filter_panel.rs`.

`Workspace` fields become:
```rust
pub struct Workspace {
    dashboard: Entity<Dashboard>,
    view: View,                      // views::View { Overview, Detail, Chart }, default Overview
    filters_open: bool,              // false until first load, then true (js initFromEntries shows the drawer)
    file_status: SharedString,       // "" | "Lade …" | "{file name} · {n} Leistungen"
    detail: Option<Entity<DetailPanel>>,   // created in Step 6; None until then
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,     // cx.observe(&dashboard) → cx.notify()
}
impl Workspace {
    pub fn new(window, cx) -> Self   // tarifs = load_tarif_periods(Settings::get(cx).read(cx).resolved_tarif_dir().as_deref()); dashboard = cx.new(|_| Dashboard::new(tarifs)); set annotation context provider returning BTreeMap {"view", "period", "selected_employees"}
    pub fn dashboard(&self) -> &Entity<Dashboard>
    pub fn load_entries(&mut self, entries: Vec<Entry>, file_name: &str, window, cx)  // public for tests: dashboard.update(load_entries); file_status; filters_open = true; view stays; cx.notify()
    fn load_path(&mut self, path: &Path, window, cx)   // file_status = "Lade …"; match read_entries(path) { Ok(e) => load_entries(e, file name), Err(err) => { file_status = ""; window.push_notification(Notification::error(format!("Fehler beim Einlesen der Datei:\n{err}")), cx) } }
    fn open_file(&mut self, _: &OpenFile, window, cx)   // rfd::FileDialog::new().add_filter("Excel", &["xls","xlsx","xlsm","xlsb","ods"]).pick_file() → load_path
    fn toggle_filters / show_overview / show_detail / show_chart / prev_period / next_period  (action handlers; period handlers call dashboard.update)
}
```
Render tree (all inside `v_flex().size_full().key_context("Workspace").track_focus(..).on_action(cx.listener(..))×8`):
- Header `h_flex().id("header")`: title `app-title`; center `div().id("file-status").test_support().aria_label(file_status)`; right: `Button::new("open-file").label(if loaded {"Andere Datei laden"} else {"Datei laden (.xls / .xlsx)"}).on_click(OpenFile action)`, `Button::new("toggle-filters").icon(IconName::PanelRight)` visible only when loaded.
- Not loaded: `empty-state` block (Step 1) plus `Button::new("open-file-empty").primary().large().label("Datei laden (.xls / .xlsx)")`.
- Loaded: `h_flex().flex_1().min_h_0()` with
  - main column `v_flex().flex_1().min_w_0()`: `TabBar::new("view-tabs").selected_index(view as usize).on_click(set view).children([Tab::new().label("Übersicht"), Tab::new().label("Detailtabelle (Prüfung)"), Tab::new().label("Verlauf")])` (`tab_bar.rs:59,145,157,171`), then a `div().flex_1().min_h_0().overflow_y_scroll().id("view-body")` containing the active view.
  - when `filters_open`: `filter_panel::render(&dashboard, cx)` (below).
- External file drop on the root: `.drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))` and `.on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| if let Some(p) = paths.paths().first() { this.load_path(p, window, cx) }))` (`gpui-pre-0.3.7/src/elements/div.rs:1185,1223`; `ExternalPaths` at `interactive.rs:694` — accessor name `[UNVERIFIED]`: read the struct, use its public field/`paths()`).

`views/overview.rs` — `pub fn render(dashboard: &Dashboard, cx: &App) -> impl IntoElement` (port of `renderDashboard` + `updateTarifStatus` banners):
- `status = dashboard.tarif_status()`; if `missing_period_dates` non-empty → `Alert::error("tarif-period-error", text)` with text `format!("Fehler: Für {n} Leistungsdatum/-daten liegt keine Vergütungstabelle vor (Vergütung = 0 €): {first 20 joined ", "}{" …" if more}")`; if `unmatched_codes` non-empty → `Alert::warning("tarif-warning", format!("Achtung: {n} Leistungscode(s) ohne Zuordnung in der Vergütungstabelle (Vergütung = 0 €): {joined ", "}"))` (`alert.rs:104,111`).
- 4 stat cards in a `h_flex().gap_3()`: ids `stat-total` (value `total`, label "Leistungen im Zeitraum"), `stat-amount` (`fmt_euro(total_amount)`, "Vergütung im Zeitraum"), `stat-active` (`active`, "Aktive Mitarbeiter"), `stat-avg` (`avg`, "Ø Leistungen / Mitarbeiter"). Each card `div().id(..).test_support().aria_label(value)`.
- Table: when `rows` empty → `div().id("overview-empty").test_support()` "Keine Daten für diesen Zeitraum / Filter."; else `gpui_component::Table` (stateless, `table/table.rs:44`) with header Mitarbeiter | Anzahl Leistungen | Vergütung (€) | (bar), one row per `EmployeeStat` (`row-emp-{i}`), bar cell `Progress::new(("bar", i)).value((amount / max_amount * 100.) as f32)` (`progress/progress.rs:26,56`), footer row `Gesamt | total-count | total-amount | –`. (If the stateless `Table` has no footer concept, render the footer as a bold `h_flex` under the table with the same ids.)
- Root `.annotation_scope("Workspace/Overview")`.

`views/filter_panel.rs` — `pub fn render(dashboard: &Entity<Dashboard>, cx: &mut Context<Workspace>) -> impl IntoElement` (port of `index.html:147-180` + handlers), right column `v_flex().id("filter-panel").w(px(300.)).border_l_1().border_color(cx.theme().border)`:
- head: "Zeitraum & Mitarbeiter", `Button::new("filters-close").ghost().icon(IconName::Close)` → `filters_open = false`.
- "Zeitraum": `ButtonGroup::new("granularity").outline().compact().children([...])` (`button_group.rs:44,67,87,95`) with `Button::new("gran-week").label("Woche").selected(g == Week)`, `gran-month` "Monat", `gran-quarter` "Quartal", `gran-year` "Jahr"; click → `dashboard.update(|d, cx| { d.set_granularity(g); cx.notify() })`.
- row: `Button::new("prev-period").icon(ChevronLeft).disabled(index == 0)`, `div().id("period-label").test_support().aria_label(label)` ("–" when none), `Button::new("next-period").icon(ChevronRight).disabled(last)`.
- "Mitarbeiter" + `div().id("employee-count").test_support().aria_label(format!("({sel}/{total})"))`; `Button::new("select-all").label("Alle")`, `Button::new("select-none").label("Keine")`; scroll list `div().id("employee-list").flex_1().min_h_0().overflow_y_scroll()` of `Checkbox::new(("emp", i)).label(name).checked(selected).on_change(..)` (`checkbox.rs:30-140`). Checkbox ids must be addressable in tests as `emp-0`… — if tuple ids don't resolve by that string, use `SharedString::from(format!("emp-{i}"))`.
- Root `.annotation_scope("Workspace/Filters")`.

UI tests (append to `tests/ui.rs`, fixture `common::sample_entries()` = the Step 4 shape, loaded via `workspace.update(cx, |w, cx| w.load_entries(entries, "test.xls", window, cx))` inside `cx.update_window`):
1. `loading_entries_shows_overview_and_filters`: after load, `file-status` label == `"test.xls · 6 Leistungen"`, `stat-total` label == expected count for the last week, `filter-panel` visible, `employee-count` == `"(2/2)"`.
2. `deselecting_an_employee_updates_overview`: click `emp-0` → `employee-count` == `"(1/2)"`, `stat-active` == `"1"`.
3. `granularity_and_period_navigation`: click `gran-month` → `period-label` == `"März 2026"` (fixture-dependent; assert the label computed by `Granularity::Month.label`), press `cmd-[` → previous month label.

Acceptance: `cargo run`, ⌘O, pick the real export → header shows `… · 1xxx Leistungen`, Übersicht numbers match the web app for the same week; drag-dropping the file onto the window loads it; `cargo test --test ui` passes.

### Step 6 — Detailtabelle: `DataTable` with cell selection, filters, P* summary, CSV export

Depends on 5. New `views/detail_panel.rs`; `Workspace.detail` becomes `Entity<DetailPanel>` created in `Workspace::new`.

```rust
pub struct DetailPanel {
    dashboard: Entity<Dashboard>,
    table: Entity<TableState<DetailDelegate>>,
    amount_from: Entity<InputState>, amount_to: Entity<InputState>, search: Entity<InputState>,  // gpui_component::input
    _subscriptions: Vec<Subscription>,  // observe(dashboard) → refresh(); subscribe input Change events → push filter into dashboard.detail
}
struct DetailDelegate { rows: Vec<DetailRow>, dashboard: Entity<Dashboard> }
```
- `TableState::new(delegate, window, cx)` (`table/state.rs`), then set `cell_selectable = true`, `row_header = true`, `col_resizable = true`, `sortable = true`, `col_movable = false`.
- `TableDelegate` (`table/delegate.rs`): 7 columns via `Column::new(key, name)` (`column.rs:88`): `("date","Datum").sortable().width(px(100.))`, `("employee","Mitarbeiter").sortable().width(px(110.))`, `("leistung","Leistung").sortable().width(px(90.))`, `("beschreibung","Beschreibung").width(px(360.))`, `("menge","Menge").sortable().text_right().width(px(70.))`, `("price","Einzelpreis (€)").sortable().text_right().width(px(120.))`, `("amount","Vergütung (€)").sortable().text_right().width(px(120.))`. `rows_count = rows.len()`.
- `perform_sort(col_ix, sort, ..)`: map col → `SortKey` (col 3 is not sortable), `dashboard.update(|d, cx| { d.detail.sort_key = key; d.detail.sort_dir = match sort { Ascending|Default => Asc, Descending => Desc }; cx.notify() })` — the observe callback refreshes rows.
- `render_td`: text per column (`fmt_day_full`, employee, leistung, beschreibung or "–", menge `{}`, `fmt_euro(price)`, `fmt_euro(amount)`); the whole cell `div()` gets `bg(theme.danger.opacity(0.15))` when `missing == Some(Period)`, `bg(theme.warning.opacity(0.2))` when `Some(Code)`; cell 2 (Leistung) gets `.tooltip(..)` with the web's title text: found → `"Vergütungstabelle: {label}"`, Period → `"Keine Vergütungstabelle für dieses Leistungsdatum vorhanden (Vergütung = 0 €)"`, Code → `"Vergütungstabelle: {label} — kein Tarif für diesen Leistungscode gefunden (Vergütung = 0 €)"`.
- `cell_text(row, col)` returns the same strings as `render_td` (used by `TableState::dump`, `state.rs:654`).
- `refresh(window, cx)`: `delegate.rows = dashboard.read(cx).detail_rows()`; `table.update(cx, |t, cx| t.refresh(window, cx))`.
- Panel render (`.annotation_scope("Workspace/Detail")`):
  - filter card `h_flex().gap_3()`: label "Vergütung € von" + `Input::new(&amount_from).id("detail-amount-from").placeholder("min")`, "bis" + `detail-amount-to` ("max"), `detail-search` (placeholder "Suche Leistungscode / Beschreibung…", flex_1), `Button::new("detail-reset").label("Preis-/Suchfilter zurücksetzen")`, `Button::new("export-csv").icon(Download).label("Als CSV exportieren")`. Amount inputs parse with `str::parse::<f64>()` after replacing `,` with `.`; unparsable or empty → `None`.
  - table card: when rows empty → `div().id("detail-empty").test_support()` "Keine Einträge für diese Filter."; else `DataTable::new(&self.table).stripe(true).bordered(true)` (`data_table.rs:46-65`) inside `div().h(px(560.))`. Below: `div().id("detail-summary").test_support().aria_label(format!("{n} Einträge · Summe Vergütung: {fmt_euro(sum)}"))`.
  - summary card "Zusammenfassung Leistungen P*": `leistung_summary(&rows)`; empty → `leistung-summary-empty` "Keine P-Leistungen für diese Filter."; else stateless `Table` id `leistung-summary` with Leistung | Beschreibung | Anzahl (Summe Mengen) | Summe Erlöse (€) and a bold footer row "Gesamt" (`leistung-summary-total-menge`, `leistung-summary-total-amount`).
- Export (`ExportCsv` action and `export-csv` button): `rfd::FileDialog::new().set_file_name("leistungen.csv").add_filter("CSV", &["csv"]).save_file()`; on `Some(path)`: `(headers, rows) = table.read(cx).dump(cx)`; write `"\u{FEFF}"` + lines joined by `\r\n`, fields joined by `;`, a field is quoted (`"` doubled) when it contains `;`, `"`, `\r` or `\n`. Success → `push_notification(Notification::success(format!("{n} Zeilen exportiert nach {path}")))`; io error → `Notification::error(err.to_string())`. Pure helper `pub fn csv_text(headers: &[String], rows: &[Vec<String>]) -> String` in `detail_panel.rs` with a unit test (`a;b` quoted, BOM present, CRLF).
- Workspace: `ShowDetail`/tab 1 renders `self.detail.clone()`.

UI test `detail_search_filters_rows_and_summary`: load fixture, click `view-tabs` tab 1 (use `window.within("view-tabs").click(1, cx)`; if `TabBar` children are not addressable that way, press `cmd-2`), `detail-summary` label == `"6 Einträge · Summe Vergütung: …"` (expected sum computed in the test from the fixture via `Dashboard`), click `detail-search`, input `"x999"`, assert `detail-summary` starts with `"2 Einträge"` and `leistung-summary-empty` visible.

Acceptance: `cargo run` with the real export → Detailtabelle scrolls 1 000+ rows smoothly, clicking "Vergütung (€)" header sorts desc on second click, clicking a cell highlights it, ⌘E writes a CSV that opens in Excel with `;` columns.

### Step 7 — Verlauf: gpui-component `BarChart` + per-employee `AreaChart`

Depends on 5. New `views/chart_panel.rs`, `pub fn render(dashboard: &Dashboard, cx: &App) -> impl IntoElement`, root `.annotation_scope("Workspace/Chart")`.

- `match dashboard.chart_bars()`: `None` → `div().id("chart-unsupported").test_support()` "Der Verlauf ist für die Wochenansicht nicht verfügbar – bitte Monat, Quartal oder Jahr auswählen."; `Some(bars)` with `max total == 0.0` → `chart-empty` "Keine Daten für diesen Zeitraum / Filter.".
- Totals: `div().id("chart-totals").h(px(260.)).child(BarChart::new(bars.clone()).band(|b| b.short_label.clone()).value(|b| b.total).label(|b| fmt_euro(b.total)).y_tick_format(fmt_euro).tooltip_title(|b| b.period.label.clone().into()).tooltip_value(|b, v| fmt_euro(v).into()).fill({let c = cx.theme().chart_1; move |_, _, _, _| c}))` (`bar_chart.rs:41-292`; `fill` closure signature `Fn(&T, Bounds<f32>, Bounds<f32>, BarAlignment) -> impl Into<Background>`). Width: parent `w_full()`; `max_band_width(px(48.))`.
- Per employee: `employees = bars.iter().flat_map(per_employee names).unique sorted`; build `let mut chart = AreaChart::new(bars.clone()).x(|b| b.short_label.clone()).tooltip_title(|b| b.period.label.clone().into()).tooltip_value(|_, _, v| fmt_euro(v).into());` then `for (ix, emp) in employees.iter().enumerate() { let e = emp.clone(); let c = series_color(ix, cx); chart = chart.y(move |b| b.amount_for(&e)).name(emp.clone()).stroke(c).fill(c.opacity(0.15)).linear(); }` (`area_chart.rs:39-109`: `y()` may be called repeatedly, `stroke/fill/name/linear` apply to the last series). Put it in `div().id("chart-employees").h(px(260.))`.
- Legend `h_flex().id("chart-legend").flex_wrap().gap_3()`: per employee a 12×12 swatch `bg(series_color)` + name.
- Both charts take `ChartBar: Clone` (derive `Clone` in Step 4).

UI test `chart_tab_is_unsupported_for_week_and_renders_for_month`: load fixture, `cmd-3` → `chart-unsupported` visible; click `gran-month` → `chart-totals` and `chart-legend` visible, `chart-unsupported` absent.

Acceptance: `cargo run`, real export, Monat → bars per KW with € labels, hovering a bar shows the period label + total; the area chart shows one colored series per selected employee; deselecting an employee removes its series.

### Step 8 — Theme sync and settings page (minimal)

Depends on 5. `views/apply_theme` + `window.observe_window_appearance` wiring in `main.rs` copied from `gpui-local/src/main.rs:27-50` (already placed in Step 1; this step only verifies dark mode renders the tints readably — adjust opacities if unreadable). No settings UI: `tarif_dir` is file/env only (the web app had none either). Record in README section (Step 10) how to set `PIA_TARIF_DIR`.

Acceptance: `cargo run` under macOS dark appearance → readable table tints and chart colors.

### Step 9 — Annotation mode and polish

Depends on 5–7. `Workspace::new` sets `gpui_annotations::set_context_provider` (copy from `gpui-local/src/views/workspace.rs:318-321`) returning `{"view": …, "period": label, "selected": "{sel}/{total}", "file": file_status}`. Command for toggling annotation mode: `actions.rs` adds `KeyBinding::new("cmd-shift-a", gpui_annotations::ToggleAnnotationMode, Some("Workspace"))` guarded by `gpui_annotations::is_available()` `[UNVERIFIED — read crates/gpui-annotations/README.md for the exact action name]`.

Acceptance: debug `cargo run`, ⌘⇧A, click `stat-total`, type a note → `desktop/.annotations/` receives it with scope `Workspace/Overview` and element id `stat-total`.

### Step 10 — Skill update and README (independent)

- Read `skill://writing-for-agents` first. Edit `~/.agents/skills/rust-gpui/setup.md`: under "Before adding a crate…" add a subsection `### Charts` with: "Use `gpui_component::chart` (Line/Area/Bar/Pie/Radar/Candlestick/Sankey; no stacked bars — compose a `BarChart` of totals with a multi-series `AreaChart`). Rejected: `gpui-charts`, `gpui-d3rs`, `gpui-px` — all depend on upstream `gpui ^0.2`, whose last release (0.2.2) is 2025-10-22; `gpui-component` ≥ 0.6 pins `gpui-pre =0.3.7`, so mixing them fails to type-check (same as `gpui-tokio-bridge`). Upstream `gpui` is not an option while gpui-component tracks `gpui-pre`." Keep it ≤ 8 lines, same voice as the existing paragraph.
- Edit `~/.agents/skills/rust-gpui/ui-library.md`: add a "Charts" row/paragraph with the two signatures used (`BarChart::new(data).band(..).value(..)`, `AreaChart::new(data).x(..).y(..)` repeated per series) and the `DataTable` "Excel-like" recipe (`cell_selectable`, `row_header`, `dump()` → CSV). Reference this plan's crate as a second example app: `/Users/matthias/devBench/pia-dashboard/desktop`.
- `README.md` (repo root): add a `## Desktop app (gpui)` section: `cd desktop && cargo run`, env vars `PIA_CONFIG_DIR`, `PIA_TARIF_DIR`, test command. Web sections unchanged.

Acceptance: both skill files read back with the new content; `README.md` mentions `desktop/`.

## Critical files & anchors

| path | anchor | why |
|---|---|---|
| `js/app.js` | `extractEntries` (145–196), `parseTarifCSV` (199–234), `getDetailFiltered`/`sortDetailRows` (339–392), `renderDashboard` (544–627), `renderChartView` (636–723) | the behaviour spec being ported; every number/string comes from here |
| `/Users/matthias/devBench/gpui-local/src/views/building_panel.rs` | `RoomsTableDelegate` 83–275 | the `TableDelegate` + `TableState` pattern to copy for `DetailDelegate` |
| `/Users/matthias/devBench/gpui-local/tests/ui.rs` | 1–52, 131–150 | UI harness (`ENV_LOCK`, `open_workspace`, `find/click/input/press`) |
| `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-component-0.7.0/src/chart/area_chart.rs` | 39–109 | multi-series builder order: `y()` then `stroke/fill/name/linear` per series |
| `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-component-0.7.0/src/table/state.rs` | 260–320 (`cell_selectable`, `row_header`), 625–680 (`dump`) | Excel-like flags and CSV export source |

## Verification

All commands from `desktop/`.

1. `cargo check --all-targets` — clean after every step.
2. `cargo test` — model tests (dates, tarif, import, dashboard, csv_text, settings) + `tests/ui.rs` (5 tests from Steps 1, 5, 6, 7).
3. Parity smoke (Step 5–7, manual): run the web app (`deno task dev` at repo root) and `cargo run`; load `../Leistungen je Anforderer-Erbringer (BOLZ, 01.10.2026 14-09).xls` in both; with granularity Monat, same month, all employees: `stat-total`, `stat-amount`, Gesamt row, the Detailtabelle summary line, and the P* summary totals must be identical in both; the web warning banner's code list must equal `tarif-warning`'s.
4. Import edge: open a non-Excel file via ⌘O → notification "Fehler beim Einlesen der Datei: …", header status cleared, previous data still shown.
5. Tariff override: `PIA_TARIF_DIR=/tmp/empty cargo run` → log line "using embedded tariff tables", same numbers as 3; `PIA_TARIF_DIR=../pia-verträge cargo run` → no such log line, same numbers.
6. CSV export: ⌘E → file starts with BOM, header `Datum;Mitarbeiter;Leistung;Beschreibung;Menge;Einzelpreis (€);Vergütung (€)`, row count equals the summary line's count.
7. `RUST_LOG=pia_dashboard=debug cargo run` prints the load span with entry count.

## Assumptions & contingencies

- Chart route = gpui-component `BarChart` (totals) + multi-series `AreaChart` (per employee), chosen over hand-rolled stacked bars. If `AreaChart` cannot take a dynamic number of `.y()` series (compile error on the loop), fall back to one `LineChart` per employee stacked vertically in a `v_flex`, each 120 px high, same ids/legend.
- Tariff tables are embedded with folder override (`PIA_TARIF_DIR` → settings → embedded). If `include_str!` with the umlaut path fails on the implementer's toolchain, copy the two CSVs to `desktop/assets/tarife/` and include from there (keep `pia-verträge/` as the source of truth, note the duplication in README).
- Web app stays; crate lives in `desktop/`. `.xml` input is dropped (calamine limitation); if the user needs it, the only route is a separate SpreadsheetML parser — out of this plan.
- Fixture for UI tests is synthetic (`tests/common/mod.rs`); the real export is never used in tests (contains patient names).
- If `window.within("view-tabs").click(1, cx)` cannot address `TabBar` children, tests switch tabs via `cmd-2`/`cmd-3`; if `ExternalPaths` drop does not fire in the test harness, drag-and-drop is verified manually only (Step 5 acceptance).

## Ticket breakdown

| # | ticket | scope (tracer bullet) | Blocked-by |
|---|---|---|---|
| 1 | `i-pia-skeleton` | Step 1: crate, settings, actions, empty window, harness + first UI test | – |
| 2 | `i-pia-dates-tarif` | Step 2: `dates.rs`, `tarif.rs`, embedded CSVs, unit tests | 1 |
| 3 | `i-pia-import` | Step 3: calamine import + in-memory Range tests + one-off dump against the real file | 1 |
| 4 | `i-pia-dashboard-model` | Step 4: `Dashboard` queries + unit tests | 2, 3 |
| 5 | `i-pia-workspace-overview` | Step 5: file open/drop, header, tabs, filter column, Übersicht, 3 UI tests | 4 |
| 6 | `i-pia-detail-table` | Step 6: `DataTable` delegate, filters, P* summary, CSV export, UI test | 5 |
| 7 | `i-pia-chart` | Step 7: BarChart + AreaChart + legend, UI test | 5 |
| 8 | `i-pia-theme-annotations` | Steps 8–9: dark-mode check, annotation context + toggle | 5, 6, 7 |
| 9 | `i-pia-skill-readme` | Step 10: skill files + README | – |

Conflict-risk: 6 and 7 both edit `views/workspace.rs` render (tab bodies) without depending on each other — land 6 first, rebase 7; or have 5 leave a `match self.view { Detail => …, Chart => … }` stub with placeholder `div()`s so 6 and 7 touch only their own arms.

```mermaid
flowchart LR
  1 --> 2 --> 4 --> 5 --> 6 --> 8
  1 --> 3 --> 4
  5 --> 7 --> 8
  9
```

Published tickets (local, `.scratch/pia-desktop/issues/`; breakdown approved 2026-10-04), in order:

1. `i-pia-skeleton` — blocked by: none
2. `i-pia-dates-tarif` — blocked by: `i-pia-skeleton`
3. `i-pia-import` — blocked by: `i-pia-skeleton`
4. `i-pia-dashboard-model` — blocked by: `i-pia-dates-tarif`, `i-pia-import`
5. `i-pia-workspace-overview` — blocked by: `i-pia-dashboard-model`
6. `i-pia-detail-table` — blocked by: `i-pia-workspace-overview`
7. `i-pia-chart` — blocked by: `i-pia-workspace-overview`
8. `i-pia-theme-annotations` — blocked by: `i-pia-workspace-overview`, `i-pia-detail-table`, `i-pia-chart`
9. `i-pia-skill-readme` — blocked by: none
