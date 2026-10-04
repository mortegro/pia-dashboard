//! Date granularities, period building and German date/money formatting (port of `js/app.js` date helpers).

use chrono::{Datelike, Duration, NaiveDate};

const MONTHS: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];

/// Indexed by days from Sunday, like JS `Date#getDay`.
const WEEKDAYS: [&str; 7] = ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"];

/// Upper bound of periods produced by [`build_periods`] (guards against absurd date ranges).
const MAX_PERIODS: i64 = 3000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Granularity {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

/// First day of the month `months` after the month of `d` (negative goes back).
fn first_of_month_offset(d: NaiveDate, months: i64) -> NaiveDate {
    let total = i64::from(d.year()) * 12 + i64::from(d.month0()) + months;
    let year = total.div_euclid(12);
    let month0 = total.rem_euclid(12);
    i32::try_from(year)
        .ok()
        .and_then(|y| NaiveDate::from_ymd_opt(y, month0 as u32 + 1, 1))
        .unwrap_or(d)
}

fn weekday_abbr(d: NaiveDate) -> &'static str {
    WEEKDAYS[d.weekday().num_days_from_sunday() as usize]
}

fn month_name(d: NaiveDate) -> &'static str {
    MONTHS[d.month0() as usize]
}

fn quarter_number(d: NaiveDate) -> u32 {
    d.month0() / 3 + 1
}

impl Granularity {
    /// Start of the period containing `d`.
    pub fn floor(self, d: NaiveDate) -> NaiveDate {
        match self {
            Granularity::Day => d,
            Granularity::Week => d - Duration::days(i64::from(d.weekday().num_days_from_monday())),
            Granularity::Month => first_of_month_offset(d, 0),
            Granularity::Quarter => first_of_month_offset(d, -i64::from(d.month0() % 3)),
            Granularity::Year => first_of_month_offset(d, -i64::from(d.month0())),
        }
    }

    /// Start of the period `n` units after (before, if negative) the period starting at `start`.
    pub fn add(self, start: NaiveDate, n: i64) -> NaiveDate {
        match self {
            Granularity::Day => start + Duration::days(n),
            Granularity::Week => start + Duration::days(7 * n),
            Granularity::Month => first_of_month_offset(start, n),
            Granularity::Quarter => first_of_month_offset(self.floor(start), 3 * n),
            Granularity::Year => first_of_month_offset(self.floor(start), 12 * n),
        }
    }

    /// Inclusive last day of the period starting at `start`.
    pub fn end(self, start: NaiveDate) -> NaiveDate {
        match self {
            Granularity::Day => start,
            Granularity::Week => start + Duration::days(6),
            Granularity::Month => first_of_month_offset(start, 1) - Duration::days(1),
            Granularity::Quarter => first_of_month_offset(start, 3) - Duration::days(1),
            Granularity::Year => first_of_month_offset(start, 12) - Duration::days(1),
        }
    }

    pub fn label(self, start: NaiveDate, end: NaiveDate) -> String {
        match self {
            Granularity::Day => format!("{}, {}", weekday_abbr(start), fmt_day_full(start)),
            Granularity::Week => format!(
                "KW {} · {}–{}{}",
                start.iso_week().week(),
                fmt_day(start),
                fmt_day(end),
                end.year()
            ),
            Granularity::Month => format!("{} {}", month_name(start), start.year()),
            Granularity::Quarter => format!("Q{} {}", quarter_number(start), start.year()),
            Granularity::Year => format!("{}", start.year()),
        }
    }

    pub fn short(self, start: NaiveDate) -> String {
        match self {
            Granularity::Day => format!("{} {}", weekday_abbr(start), fmt_day(start)),
            Granularity::Week => format!("KW {}", start.iso_week().week()),
            Granularity::Month => month_name(start).chars().take(3).collect(),
            Granularity::Quarter => format!("Q{}", quarter_number(start)),
            Granularity::Year => format!("{}", start.year()),
        }
    }

    /// Bar unit of the "Verlauf" chart for a main granularity (`js/app.js:97`).
    pub fn chart_sub(self) -> Option<Granularity> {
        match self {
            Granularity::Day => None,
            Granularity::Week => Some(Granularity::Day),
            Granularity::Month => Some(Granularity::Week),
            Granularity::Quarter | Granularity::Year => Some(Granularity::Month),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Period {
    pub start: NaiveDate,
    /// Inclusive.
    pub end: NaiveDate,
    pub label: String,
}

/// All periods of granularity `g` covering `[min, max]`.
pub fn build_periods(g: Granularity, min: NaiveDate, max: NaiveDate) -> Vec<Period> {
    let first_start = g.floor(min);
    let last_start = g.floor(max);
    let mut periods = Vec::new();
    let mut i: i64 = 0;
    let mut cursor = first_start;
    while cursor <= last_start && i < MAX_PERIODS {
        let end = g.end(cursor);
        periods.push(Period {
            start: cursor,
            end,
            label: g.label(cursor, end),
        });
        i += 1;
        cursor = g.add(first_start, i);
    }
    periods
}

/// `dd.mm.`
pub fn fmt_day(d: NaiveDate) -> String {
    format!("{:02}.{:02}.", d.day(), d.month())
}

/// `dd.mm.yyyy`
pub fn fmt_day_full(d: NaiveDate) -> String {
    format!("{:02}.{:02}.{}", d.day(), d.month(), d.year())
}

/// JS `Number#toFixed` / ICU `halfExpand` rounding: the exact binary value is rounded to `decimals`
/// fractional digits, exact ties go away from zero (Rust's `{:.N}` rounds exact ties to even).
pub fn to_fixed(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let abs = x.abs();
    // An exact tie needs an exact expansion of at most `decimals + 1` fractional digits, i.e.
    // abs * 2^(decimals + 1) is an integer (power-of-two scaling is exact in f64).
    let scaled = abs * 2f64.powi(decimals as i32 + 1);
    let is_tie = scaled.fract() == 0.0 && format!("{:.*}", decimals + 1, abs).ends_with('5');
    // The next float above a tie lies strictly above it, so ordinary rounding goes up.
    let rounded = if is_tie { f64::from_bits(abs.to_bits() + 1) } else { abs };
    let body = format!("{rounded:.decimals$}");
    if x < 0.0 { format!("-{body}") } else { body }
}

/// German money format: `1.234,56 €`.
pub fn fmt_euro(v: f64) -> String {
    let fixed = to_fixed(v.abs(), 2);
    let (int_part, frac_part) = fixed.split_once('.').unwrap_or((fixed.as_str(), "00"));
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    let sign = if v < 0.0 { "-" } else { "" };
    format!("{sign}{grouped},{frac_part} €")
}

/// Excel 1900 date system serial to date: 1899-12-30 + floor(serial) days.
pub fn excel_serial_to_date(serial: f64) -> NaiveDate {
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30).expect("valid constant date");
    // `as` saturates for out-of-range floats; `checked_add_signed` then falls back to the epoch.
    Duration::try_days(serial.floor() as i64)
        .and_then(|delta| epoch.checked_add_signed(delta))
        .unwrap_or(epoch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn euro_formatting() {
        assert_eq!(fmt_euro(1234.5), "1.234,50 €");
        assert_eq!(fmt_euro(1234.56), "1.234,56 €");
        assert_eq!(fmt_euro(0.0), "0,00 €");
        assert_eq!(fmt_euro(1_234_567.891), "1.234.567,89 €");
        assert_eq!(fmt_euro(-12.3), "-12,30 €");
        assert_eq!(fmt_euro(999.999), "1.000,00 €");
    }

    #[test]
    fn week_label_and_short() {
        let g = Granularity::Week;
        let start = d(2026, 3, 2);
        let end = g.end(start);
        assert_eq!(end, d(2026, 3, 8));
        assert_eq!(g.label(start, end), "KW 10 · 02.03.–08.03.2026");
        assert_eq!(g.short(start), "KW 10");
    }

    #[test]
    fn floors_ends_and_labels() {
        assert_eq!(Granularity::Week.floor(d(2026, 3, 8)), d(2026, 3, 2));
        assert_eq!(Granularity::Quarter.floor(d(2026, 5, 17)), d(2026, 4, 1));
        assert_eq!(Granularity::Quarter.end(d(2026, 4, 1)), d(2026, 6, 30));
        assert_eq!(Granularity::Quarter.add(d(2026, 11, 3), 1), d(2027, 1, 1));
        assert_eq!(Granularity::Month.end(d(2026, 2, 1)), d(2026, 2, 28));
        assert_eq!(Granularity::Month.add(d(2026, 11, 1), 3), d(2027, 2, 1));
        assert_eq!(Granularity::Year.floor(d(2026, 8, 9)), d(2026, 1, 1));
        assert_eq!(Granularity::Year.end(d(2026, 1, 1)), d(2026, 12, 31));
        assert_eq!(Granularity::Day.label(d(2026, 2, 19), d(2026, 2, 19)), "Do, 19.02.2026");
        assert_eq!(Granularity::Day.short(d(2026, 2, 19)), "Do 19.02.");
        assert_eq!(Granularity::Month.short(d(2026, 3, 1)), "Mär");
        assert_eq!(Granularity::Quarter.label(d(2026, 4, 1), d(2026, 6, 30)), "Q2 2026");
        assert_eq!(Granularity::Year.label(d(2026, 1, 1), d(2026, 12, 31)), "2026");
        assert_eq!(Granularity::Week.chart_sub(), Some(Granularity::Day));
        assert_eq!(Granularity::Day.chart_sub(), None);
    }

    #[test]
    fn month_periods() {
        let periods = build_periods(Granularity::Month, d(2026, 1, 15), d(2026, 3, 2));
        let labels: Vec<_> = periods.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["Januar 2026", "Februar 2026", "März 2026"]);
        assert_eq!(periods[0].start, d(2026, 1, 1));
        assert_eq!(periods[0].end, d(2026, 1, 31));
        assert_eq!(periods[2].end, d(2026, 3, 31));
    }

    #[test]
    fn day_formats() {
        assert_eq!(fmt_day(d(2026, 2, 9)), "09.02.");
        assert_eq!(fmt_day_full(d(2026, 2, 9)), "09.02.2026");
    }

    #[test]
    fn excel_serials() {
        assert_eq!(excel_serial_to_date(46072.0), d(2026, 2, 19));
        assert_eq!(excel_serial_to_date(46072.75), d(2026, 2, 19));
    }

    #[test]
    fn to_fixed_rounds_like_js() {
        assert_eq!(to_fixed(3.25, 1), "3.3");
        assert_eq!(to_fixed(1.15, 1), "1.1");
        assert_eq!(to_fixed(-2.5, 0), "-3");
        assert_eq!(to_fixed(0.125, 2), "0.13");
        assert_eq!(to_fixed(0.5, 0), "1");
        assert_eq!(to_fixed(2.0, 1), "2.0");
        assert_eq!(to_fixed(0.0, 2), "0.00");
        assert_eq!(to_fixed(-0.04, 1), "-0.0");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(fmt_euro(0.125), "0,13 €");
        assert_eq!(fmt_euro(-0.125), "-0,13 €");
        assert_eq!(fmt_euro(1234.565), "1.234,57 €");
    }
}
