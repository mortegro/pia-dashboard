//! Vergütungstabellen: CSV parsing, dated tariff versions (embedded plus imported into a folder), their
//! activation, importing a table file, and code lookup with the "latest active version" fallback (port of
//! `js/app.js` tariff logic and `main.ts`).

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use chrono::NaiveDate;

use super::dates::fmt_day_full;

#[derive(Clone, Debug)]
pub struct Tarif {
    pub geb_nr: String,
    pub verguetung: f64,
    pub kategorie: String,
    pub minuten: String,
    pub beschreibung: String,
}

/// Where a tariff version comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TarifSource {
    /// Shipped in the binary (`pia-verträge/` at build time).
    Embedded,
    /// Read from the tariff folder (imported by the user or dropped there by hand).
    Imported,
}

/// One version of the Vergütungstabelle.
#[derive(Clone, Debug)]
pub struct TarifPeriod {
    /// `PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv`; identifies the version (activation is stored by name).
    pub file_name: String,
    pub source: TarifSource,
    /// Deactivated versions are listed but never used for pricing.
    pub active: bool,
    pub start: NaiveDate,
    /// Inclusive.
    pub end: NaiveDate,
    /// `dd.mm.yyyy–dd.mm.yyyy`
    pub label: String,
    pub map: HashMap<String, Tarif>,
}

#[derive(Debug)]
pub enum TarifError {
    Empty,
    UnknownFormat,
    NoRows,
}

impl fmt::Display for TarifError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TarifError::Empty => f.write_str("Vergütungstabelle ist leer."),
            TarifError::UnknownFormat => f.write_str(
                "Unbekanntes Format der Vergütungstabelle: Spalten 'Geb.Nr.' und 'Verguetung_EUR' wurden nicht gefunden.",
            ),
            TarifError::NoRows => f.write_str("Keine gültigen Zeilen in der Vergütungstabelle gefunden."),
        }
    }
}

impl std::error::Error for TarifError {}

/// Why [`import_tarif_file`] rejected a file.
#[derive(Debug)]
pub enum TarifImportError {
    /// The file name does not encode a validity period.
    FileName(String),
    Read(std::io::Error),
    Invalid(TarifError),
    Write(std::io::Error),
}

impl fmt::Display for TarifImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TarifImportError::FileName(name) => write!(
                f,
                "„{name}“: Dateiname muss PIA-Leistungen-Preise-JJJJMMTT-JJJJMMTT.csv lauten (Gültigkeitszeitraum)."
            ),
            TarifImportError::Read(err) => write!(f, "Datei konnte nicht gelesen werden: {err}"),
            TarifImportError::Invalid(err) => err.fmt(f),
            TarifImportError::Write(err) => write!(f, "Datei konnte nicht gespeichert werden: {err}"),
        }
    }
}

impl std::error::Error for TarifImportError {}

/// Parses a `;`-separated tariff table keyed by the exact `Geb.Nr.` string
/// (leading zeros distinguish Kinder- und Jugendpsychiatrie `0170` from Erwachsenenpsychiatrie `170`).
pub fn parse_tarif_csv(text: &str) -> Result<HashMap<String, Tarif>, TarifError> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header_line = lines.next().ok_or(TarifError::Empty)?;
    let header: Vec<&str> = header_line.split(';').map(str::trim).collect();
    let col = |name: &str| header.iter().position(|c| *c == name);

    let (Some(col_geb_nr), Some(col_verguetung)) = (col("Geb.Nr."), col("Verguetung_EUR")) else {
        return Err(TarifError::UnknownFormat);
    };
    let col_kategorie = col("Kategorie");
    let col_minuten = col("Minuten");
    let col_beschreibung = col("Leistungsbeschreibung");

    let mut map = HashMap::new();
    for line in lines {
        let cols: Vec<&str> = line.split(';').collect();
        let geb_nr = cols.get(col_geb_nr).map_or("", |c| c.trim());
        if geb_nr.is_empty() || !geb_nr.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let price_raw = cols
            .get(col_verguetung)
            .map_or(String::new(), |c| c.trim().replace('.', "").replacen(',', ".", 1));
        let Ok(verguetung) = price_raw.parse::<f64>() else {
            continue;
        };
        if !verguetung.is_finite() {
            continue;
        }
        let field = |ix: Option<usize>| ix.and_then(|i| cols.get(i)).map_or_else(String::new, |c| (*c).to_string());
        map.insert(
            geb_nr.to_string(),
            Tarif {
                geb_nr: geb_nr.to_string(),
                verguetung,
                kategorie: field(col_kategorie),
                minuten: field(col_minuten),
                beschreibung: col_beschreibung
                    .and_then(|i| cols.get(i..))
                    .map_or_else(String::new, |rest| rest.join(";")),
            },
        );
    }
    if map.is_empty() {
        return Err(TarifError::NoRows);
    }
    Ok(map)
}

/// `PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv` (exact name) to its inclusive period.
pub fn period_from_filename(name: &str) -> Option<(NaiveDate, NaiveDate)> {
    let stem = name
        .strip_prefix("PIA-Leistungen-Preise-")?
        .strip_suffix(".csv")?;
    let (start, end) = stem.split_once('-')?;
    Some((parse_yyyymmdd(start)?, parse_yyyymmdd(end)?))
}

fn parse_yyyymmdd(s: &str) -> Option<NaiveDate> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    NaiveDate::from_ymd_opt(s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?)
}

/// Tariff tables shipped with the app: `(file name, contents)`.
pub const EMBEDDED: &[(&str, &str)] = &[
    (
        "PIA-Leistungen-Preise-20260101-20260630.csv",
        include_str!("../../../pia-verträge/PIA-Leistungen-Preise-20260101-20260630.csv"),
    ),
    (
        "PIA-Leistungen-Preise-20260701-20281231.csv",
        include_str!("../../../pia-verträge/PIA-Leistungen-Preise-20260701-20281231.csv"),
    ),
];

fn build_period(file_name: &str, source: TarifSource, active: bool, text: &str) -> Result<TarifPeriod, TarifError> {
    // Callers only pass names `period_from_filename` already accepted.
    let (start, end) = period_from_filename(file_name).ok_or(TarifError::UnknownFormat)?;
    Ok(TarifPeriod {
        file_name: file_name.to_string(),
        source,
        active,
        start,
        end,
        label: format!("{}–{}", fmt_day_full(start), fmt_day_full(end)),
        map: parse_tarif_csv(text)?,
    })
}

/// Validates `src` (name encodes the period, contents parse) and copies it into `dir`, replacing a version of
/// the same name. Returns the stored file name.
pub fn import_tarif_file(src: &Path, dir: &Path) -> Result<String, TarifImportError> {
    let name = src.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if period_from_filename(&name).is_none() {
        return Err(TarifImportError::FileName(name));
    }
    let text = std::fs::read_to_string(src).map_err(TarifImportError::Read)?;
    parse_tarif_csv(&text).map_err(TarifImportError::Invalid)?;
    std::fs::create_dir_all(dir).map_err(TarifImportError::Write)?;
    // Write the read text rather than `fs::copy`: importing a file from the tariff folder onto itself must
    // not truncate it.
    std::fs::write(dir.join(&name), text).map_err(TarifImportError::Write)?;
    Ok(name)
}

fn periods_from_dir(dir: &Path, disabled: &[String]) -> Vec<TarifPeriod> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut periods = Vec::new();
    for entry in read_dir.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if period_from_filename(name).is_none() {
            continue;
        }
        let active = !disabled.iter().any(|d| d == name);
        let parsed = std::fs::read_to_string(entry.path())
            .map_err(|e| e.to_string())
            .and_then(|text| build_period(name, TarifSource::Imported, active, &text).map_err(|e| e.to_string()));
        match parsed {
            Ok(period) => periods.push(period),
            Err(err) => tracing::warn!(file = name, %err, "skipping tariff table"),
        }
    }
    periods
}

/// All tariff versions: the embedded tables plus the correctly named tables in `dir`, a folder table replacing
/// the embedded one of the same name. Names in `disabled` come back inactive. Sorted by start, end, name.
pub fn load_tarif_periods(dir: Option<&Path>, disabled: &[String]) -> Vec<TarifPeriod> {
    let mut periods: Vec<TarifPeriod> = EMBEDDED
        .iter()
        .filter_map(|(name, text)| {
            let active = !disabled.iter().any(|d| d == name);
            match build_period(name, TarifSource::Embedded, active, text) {
                Ok(period) => Some(period),
                Err(err) => {
                    tracing::error!(file = *name, %err, "embedded tariff table is invalid");
                    None
                }
            }
        })
        .collect();
    if let Some(dir) = dir {
        let imported = periods_from_dir(dir, disabled);
        tracing::info!(dir = %dir.display(), count = imported.len(), "loaded tariff tables from folder");
        periods.retain(|p| !imported.iter().any(|i| i.file_name == p.file_name));
        periods.extend(imported);
    }
    periods.sort_by(|a, b| (a.start, a.end, &a.file_name).cmp(&(b.start, b.end, &b.file_name)));
    periods
}

/// The version used when no active table covers a date: the active one with the latest start (then end).
pub fn fallback_period(periods: &[TarifPeriod]) -> Option<&TarifPeriod> {
    periods.iter().filter(|p| p.active).max_by_key(|p| (p.start, p.end))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TarifMissing {
    /// No Vergütungstabelle is active at all.
    Period,
    /// The table used for the date does not contain the Leistungscode.
    Code,
}

#[derive(Debug)]
pub struct Resolved<'a> {
    pub tarif: Option<&'a Tarif>,
    pub missing: Option<TarifMissing>,
    /// Label of the table that was checked, if any is active.
    pub period_label: Option<&'a str>,
    /// No active table covers the date, so the latest active version ([`fallback_period`]) was used.
    pub fallback: bool,
}

/// Looks `code` up in the active table covering `date` (the latest-starting one if several overlap), else in
/// the latest active version.
pub fn resolve<'a>(periods: &'a [TarifPeriod], code: &str, date: NaiveDate) -> Resolved<'a> {
    let covering = periods
        .iter()
        .filter(|p| p.active && p.start <= date && date <= p.end)
        .max_by_key(|p| (p.start, p.end));
    let (period, fallback) = match covering {
        Some(period) => (period, false),
        None => match fallback_period(periods) {
            Some(period) => (period, true),
            None => {
                return Resolved {
                    tarif: None,
                    missing: Some(TarifMissing::Period),
                    period_label: None,
                    fallback: false,
                };
            }
        },
    };
    let tarif = lookup(&period.map, code);
    Resolved {
        tarif,
        missing: if tarif.is_some() { None } else { Some(TarifMissing::Code) },
        period_label: Some(period.label.as_str()),
        fallback,
    }
}

/// Strips leading non-digits (e.g. the `P` of `P0114`); the rest must be all digits.
fn lookup<'a>(map: &'a HashMap<String, Tarif>, code: &str) -> Option<&'a Tarif> {
    let digits = code.trim().trim_start_matches(|c: char| !c.is_ascii_digit());
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    map.get(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "Bereich;Kategorie;Entgeltschluessel;Geb.Nr.;Minuten;Verguetung_EUR;Leistungsbeschreibung";

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn parses_csv_keeping_leading_zeros() {
        let text = format!("{HEADER}\nKJP;Kat;1;0170;30;12,34;A;B\nEP;Kat;2;170;45;1.234,50;C\n");
        let map = parse_tarif_csv(&text).unwrap();
        assert_eq!(map.len(), 2);
        let kjp = &map["0170"];
        assert_eq!(kjp.verguetung, 12.34);
        assert_eq!(kjp.beschreibung, "A;B");
        assert_eq!(kjp.kategorie, "Kat");
        assert_eq!(kjp.minuten, "30");
        let ep = &map["170"];
        assert_eq!(ep.verguetung, 1234.5);
        assert_eq!(ep.beschreibung, "C");
    }

    #[test]
    fn csv_errors_and_skipped_rows() {
        assert!(matches!(parse_tarif_csv(" \n\r\n"), Err(TarifError::Empty)));
        assert!(matches!(parse_tarif_csv("a;b\n1;2"), Err(TarifError::UnknownFormat)));
        let junk = format!("{HEADER}\nX;Y;1;abc;1;1,00;D\nX;Y;1;5;1;n/a;D");
        assert!(matches!(parse_tarif_csv(&junk), Err(TarifError::NoRows)));
        assert_eq!(
            TarifError::NoRows.to_string(),
            "Keine gültigen Zeilen in der Vergütungstabelle gefunden."
        );
    }

    #[test]
    fn filename_periods() {
        assert_eq!(
            period_from_filename("PIA-Leistungen-Preise-20260701-20281231.csv"),
            Some((d(2026, 7, 1), d(2028, 12, 31)))
        );
        assert_eq!(period_from_filename("PIA-Leistungen-Preise-20260701.csv"), None);
        assert_eq!(period_from_filename("PIA-Leistungen-Preise-20260701-20281231.csv.bak"), None);
        assert_eq!(period_from_filename("other-20260701-20281231.csv"), None);
        assert_eq!(period_from_filename("PIA-Leistungen-Preise-2026070-120281231.csv"), None);
    }

    const FIRST: &str = "PIA-Leistungen-Preise-20260101-20260630.csv";
    const SECOND: &str = "PIA-Leistungen-Preise-20260701-20281231.csv";

    #[test]
    fn embedded_tables_resolve() {
        let periods = load_tarif_periods(None, &[]);
        assert_eq!(periods.len(), 2);
        assert_eq!(periods[0].start, d(2026, 1, 1));
        assert_eq!(periods[0].label, "01.01.2026–30.06.2026");
        assert!(periods.iter().all(|p| p.active && p.source == TarifSource::Embedded));

        let found = resolve(&periods, "P0114", d(2026, 2, 19));
        assert_eq!(found.missing, None);
        assert_eq!(found.tarif.unwrap().verguetung, 144.99);
        assert_eq!(found.period_label, Some("01.01.2026–30.06.2026"));
        assert!(!found.fallback);

        let code = resolve(&periods, "X999", d(2026, 2, 19));
        assert!(code.tarif.is_none());
        assert_eq!(code.missing, Some(TarifMissing::Code));
        assert!(code.period_label.is_some());
    }

    #[test]
    fn uncovered_dates_fall_back_to_the_latest_active_version() {
        let periods = load_tarif_periods(None, &[]);
        for date in [d(2030, 1, 1), d(2025, 5, 5)] {
            let r = resolve(&periods, "P0114", date);
            assert!(r.fallback, "{date}");
            assert_eq!(r.period_label, Some("01.07.2026–31.12.2028"));
            assert!(r.tarif.is_some());
        }

        // Deactivating the covering version also falls back, to the latest *active* one.
        let without_second = load_tarif_periods(None, &[SECOND.to_string()]);
        assert!(!without_second[1].active);
        let r = resolve(&without_second, "P0114", d(2027, 1, 1));
        assert!(r.fallback);
        assert_eq!(r.period_label, Some("01.01.2026–30.06.2026"));
        assert_eq!(r.tarif.unwrap().verguetung, 144.99);

        let none_active = load_tarif_periods(None, &[FIRST.to_string(), SECOND.to_string()]);
        assert_eq!(none_active.len(), 2, "deactivated versions stay listed");
        let r = resolve(&none_active, "P0114", d(2026, 2, 19));
        assert_eq!(r.missing, Some(TarifMissing::Period));
        assert!(r.period_label.is_none());
        assert!(!r.fallback);
    }

    #[test]
    fn folder_tables_merge_with_embedded_and_replace_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let table = format!("{HEADER}\nEP;Kat;2;170;45;1.234,50;C\n");
        std::fs::write(dir.path().join("PIA-Leistungen-Preise-20250101-20251231.csv"), &table).unwrap();
        std::fs::write(dir.path().join(FIRST), &table).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();

        let periods = load_tarif_periods(Some(dir.path()), &[]);
        let names: Vec<_> = periods.iter().map(|p| (p.file_name.as_str(), p.source)).collect();
        assert_eq!(
            names,
            [
                ("PIA-Leistungen-Preise-20250101-20251231.csv", TarifSource::Imported),
                (FIRST, TarifSource::Imported),
                (SECOND, TarifSource::Embedded),
            ]
        );
        assert_eq!(resolve(&periods, "170", d(2025, 6, 1)).tarif.unwrap().verguetung, 1234.5);
        // The folder copy of FIRST replaced the embedded one, which priced P0114.
        assert_eq!(resolve(&periods, "P0114", d(2026, 2, 19)).missing, Some(TarifMissing::Code));

        assert_eq!(load_tarif_periods(Some(Path::new("/nonexistent-tarif-dir")), &[]).len(), 2);
    }

    #[test]
    fn overlapping_active_versions_use_the_latest_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("PIA-Leistungen-Preise-20260401-20261231.csv"),
            format!("{HEADER}\nEP;Kat;2;0114;45;1,00;C\n"),
        )
        .unwrap();
        let periods = load_tarif_periods(Some(dir.path()), &[]);
        assert_eq!(resolve(&periods, "P0114", d(2026, 3, 1)).tarif.unwrap().verguetung, 144.99);
        let r = resolve(&periods, "P0114", d(2026, 5, 1));
        assert_eq!((r.tarif.unwrap().verguetung, r.fallback), (1.0, false));
    }

    #[test]
    fn import_validates_name_and_contents() {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let dest_dir = dest.path().join("tarife");
        let table = format!("{HEADER}\nEP;Kat;2;170;45;1.234,50;C\n");

        let misnamed = src.path().join("preise.csv");
        std::fs::write(&misnamed, &table).unwrap();
        assert!(matches!(import_tarif_file(&misnamed, &dest_dir), Err(TarifImportError::FileName(_))));

        let broken = src.path().join("PIA-Leistungen-Preise-20290101-20291231.csv");
        std::fs::write(&broken, "a;b\n1;2").unwrap();
        assert!(matches!(
            import_tarif_file(&broken, &dest_dir),
            Err(TarifImportError::Invalid(TarifError::UnknownFormat))
        ));
        assert!(!dest_dir.exists(), "rejected files must not create the folder");

        std::fs::write(&broken, &table).unwrap();
        let name = import_tarif_file(&broken, &dest_dir).unwrap();
        assert_eq!(name, "PIA-Leistungen-Preise-20290101-20291231.csv");
        // Re-importing the stored copy onto itself keeps its contents.
        import_tarif_file(&dest_dir.join(&name), &dest_dir).unwrap();
        let periods = load_tarif_periods(Some(&dest_dir), &[]);
        assert_eq!(periods.len(), 3);
        assert_eq!(resolve(&periods, "170", d(2029, 6, 1)).tarif.unwrap().verguetung, 1234.5);
    }
}
