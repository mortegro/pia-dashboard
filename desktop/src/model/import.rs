//! Owns workbook import: reads the first sheet of an Excel/ODS export into dated service `Entry` rows (port of `extractEntries` in js/app.js).

use std::fmt;
use std::path::Path;

use calamine::{Data, Range, Reader, open_workbook_auto};
use chrono::NaiveDate;

use crate::model::dates::excel_serial_to_date;

/// One Leistung row of the export.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub date: NaiveDate,
    pub employee: String,
    pub leistung: String,
    pub menge: f64,
}

#[derive(Debug)]
pub enum ImportError {
    Open(String),
    NoSheet,
    UnknownFormat,
    NoRows,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Open(e) => write!(f, "Datei konnte nicht gelesen werden: {e}"),
            ImportError::NoSheet => f.write_str("Die Datei enthält kein Tabellenblatt."),
            ImportError::UnknownFormat => f.write_str(
                "Unbekanntes Dateiformat: Spalten 'Datum', 'Arzt' und 'Leistung' wurden nicht gefunden.",
            ),
            ImportError::NoRows => f.write_str("Keine Leistungszeilen in der Datei gefunden."),
        }
    }
}

impl std::error::Error for ImportError {}

/// Reads the first worksheet of `path` (format detected by calamine) into entries.
pub fn read_entries(path: &Path) -> Result<Vec<Entry>, ImportError> {
    let mut workbook = open_workbook_auto(path).map_err(|e| ImportError::Open(e.to_string()))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or(ImportError::NoSheet)?
        .map_err(|e| ImportError::Open(e.to_string()))?;
    let entries = extract_entries(&range)?;
    if entries.is_empty() {
        return Err(ImportError::NoRows);
    }
    tracing::debug!(count = entries.len(), "imported entries");
    Ok(entries)
}

/// Finds the header row (`Datum`, `Arzt`, `Leistung`, optional `Menge`) and collects all data rows below it.
pub fn extract_entries(range: &Range<Data>) -> Result<Vec<Entry>, ImportError> {
    let mut header: Option<(usize, usize, usize, Option<usize>)> = None;
    let mut rows = range.rows();
    for row in rows.by_ref() {
        let find = |name: &str| {
            row.iter()
                .position(|c| matches!(c, Data::String(s) if s.trim() == name))
        };
        if let (Some(datum), Some(arzt), Some(leistung)) =
            (find("Datum"), find("Arzt"), find("Leistung"))
        {
            header = Some((datum, arzt, leistung, find("Menge")));
            break;
        }
    }
    let (col_datum, col_arzt, col_leistung, col_menge) = header.ok_or(ImportError::UnknownFormat)?;

    let mut entries = Vec::new();
    // `rows` continues after the header row.
    for row in rows {
        // Rows without a Leistungsnummer are headers, "Patient: ...", "Summe:" etc.
        let leistung = row.get(col_leistung).map(cell_string).unwrap_or_default();
        if leistung.is_empty() {
            continue;
        }
        let Some(date) = row.get(col_datum).and_then(parse_date_cell) else {
            continue;
        };
        let employee = row.get(col_arzt).map(cell_string).unwrap_or_default();
        if employee.is_empty() {
            continue;
        }
        let menge = col_menge
            .and_then(|c| row.get(c))
            .and_then(cell_number)
            .filter(|m| *m > 0.0)
            .unwrap_or(1.0);
        entries.push(Entry {
            date,
            employee,
            leistung,
            menge,
        });
    }
    Ok(entries)
}

fn parse_date_cell(cell: &Data) -> Option<NaiveDate> {
    match cell {
        Data::DateTime(dt) => Some(dt.as_datetime()?.date()),
        Data::Float(f) => serial_cell(*f),
        Data::Int(i) => serial_cell(*i as f64),
        Data::String(s) => parse_german_date(s),
        Data::DateTimeIso(s) => NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok(),
        _ => None,
    }
}

/// Guards `excel_serial_to_date` against non-finite/absurd values from non-date numeric cells.
fn serial_cell(serial: f64) -> Option<NaiveDate> {
    (serial.is_finite() && serial.abs() < 1.0e6).then(|| excel_serial_to_date(serial))
}

/// Parses a leading `d.m.yy` / `dd.mm.yyyy` (two-digit years become 20yy), like the JS regex `^(\d{1,2})\.(\d{1,2})\.(\d{2,4})`.
fn parse_german_date(s: &str) -> Option<NaiveDate> {
    fn digits(s: &str, min: usize, max: usize) -> Option<(u32, &str)> {
        let n = s.bytes().take(max).take_while(u8::is_ascii_digit).count();
        if n < min {
            return None;
        }
        Some((s[..n].parse().ok()?, &s[n..]))
    }
    let (day, rest) = digits(s.trim(), 1, 2)?;
    let (month, rest) = digits(rest.strip_prefix('.')?, 1, 2)?;
    let rest = rest.strip_prefix('.')?;
    let year_len = rest.bytes().take(4).take_while(u8::is_ascii_digit).count();
    let (year, _) = digits(rest, 2, 4)?;
    let year = if year_len == 2 { 2000 + year } else { year };
    NaiveDate::from_ymd_opt(year as i32, month, day)
}

fn cell_string(cell: &Data) -> String {
    match cell {
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => f.to_string(),
        _ => String::new(),
    }
}

fn cell_number(cell: &Data) -> Option<f64> {
    match cell {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{ExcelDateTime, ExcelDateTimeType};

    fn s(v: &str) -> Data {
        Data::String(v.to_string())
    }

    fn export_range() -> Range<Data> {
        let mut r = Range::new((0, 0), (6, 12));
        r.set_value((0, 0), s("Leistungen je Anforderer-Erbringer"));
        r.set_value((2, 0), s("Datum"));
        r.set_value((2, 4), s(" Arzt "));
        r.set_value((2, 5), s("Leistung"));
        r.set_value((2, 11), s("Menge"));
        r.set_value((3, 0), s("Patient : Mustermann, Max"));
        r.set_value((4, 0), Data::Float(46072.0));
        r.set_value((4, 4), s("AB"));
        r.set_value((4, 5), s("P0114"));
        r.set_value((4, 11), Data::Float(2.0));
        r.set_value(
            (5, 0),
            Data::DateTime(ExcelDateTime::new(46073.75, ExcelDateTimeType::DateTime, false)),
        );
        r.set_value((5, 4), s("CD"));
        r.set_value((5, 5), s("X999"));
        r.set_value((6, 0), s("Summe:"));
        r
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn extracts_only_service_rows() {
        let entries = extract_entries(&export_range()).unwrap();
        assert_eq!(
            entries,
            vec![
                Entry {
                    date: d(2026, 2, 19),
                    employee: "AB".into(),
                    leistung: "P0114".into(),
                    menge: 2.0
                },
                Entry {
                    date: d(2026, 2, 20),
                    employee: "CD".into(),
                    leistung: "X999".into(),
                    menge: 1.0
                },
            ]
        );
    }

    #[test]
    fn missing_header_is_unknown_format() {
        let mut r = Range::new((0, 0), (2, 3));
        r.set_value((0, 0), s("Datum"));
        r.set_value((1, 1), s("Arzt"));
        assert!(matches!(
            extract_entries(&r),
            Err(ImportError::UnknownFormat)
        ));
    }

    #[test]
    fn nonexistent_file_is_open_error() {
        assert!(matches!(
            read_entries(Path::new("/nonexistent.xls")),
            Err(ImportError::Open(_))
        ));
    }

    #[test]
    fn string_dates_and_menge_fallback() {
        assert_eq!(parse_german_date("19.02.2026 08:00"), Some(d(2026, 2, 19)));
        assert_eq!(parse_german_date(" 1.2.26"), Some(d(2026, 2, 1)));
        assert_eq!(parse_german_date("2026-02-19"), None);
        assert_eq!(parse_german_date("32.01.2026"), None);
        assert_eq!(cell_number(&Data::Float(0.0)).filter(|m| *m > 0.0), None);
    }

    #[test]
    fn display_texts_are_german() {
        assert_eq!(
            ImportError::NoRows.to_string(),
            "Keine Leistungszeilen in der Datei gefunden."
        );
        assert_eq!(
            ImportError::Open("x".into()).to_string(),
            "Datei konnte nicht gelesen werden: x"
        );
    }
}
