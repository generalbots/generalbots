//! Port of the parsing/range/static assertions in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js.
//! The stale boundsOf regex from the JS file was updated to the shipped
//! helper-based boundsOf in 31_charting_data.js (documented gap).

use super::support::{read, require_match, require_text};

const DATA_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/31_charting_data.js";

#[derive(Clone, Debug, PartialEq)]
pub struct CellRef {
    pub col: i64,
    pub row: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetRange {
    pub sheet: Option<String>,
    pub start: CellRef,
    pub end: CellRef,
}

pub fn parse_ref(input: &str) -> Option<CellRef> {
    let cleaned = input.replace('$', "");
    let cleaned = cleaned.trim();
    let mut letters = String::new();
    let mut digits = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_alphabetic() && digits.is_empty() {
            letters.push(ch.to_ascii_uppercase());
        } else if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            return None;
        }
    }
    if letters.is_empty() || letters.len() > 3 || digits.is_empty() {
        return None;
    }
    let mut col = 0i64;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    let row = match digits.parse::<i64>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if row < 1 || col > 16384 {
        return None;
    }
    Some(CellRef {
        col: col - 1,
        row: row - 1,
    })
}

pub fn parse_range(text: &str) -> Option<SheetRange> {
    let raw = text.trim();
    let (sheet, reference) = match raw.find('!') {
        Some(bang) => {
            let prefix = raw[..bang].trim();
            let sheet = if prefix.is_empty() { None } else { Some(prefix.to_string()) };
            (sheet, raw[bang + 1..].to_string())
        }
        None => (None, raw.to_string()),
    };
    let parts: Vec<&str> = reference.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let start = match parse_ref(parts[0]) {
        Some(value) => value,
        None => return None,
    };
    let end = match parse_ref(parts[1]) {
        Some(value) => value,
        None => return None,
    };
    Some(SheetRange {
        sheet,
        start: CellRef {
            col: start.col.min(end.col),
            row: start.row.min(end.row),
        },
        end: CellRef {
            col: start.col.max(end.col),
            row: start.row.max(end.row),
        },
    })
}

pub fn clamp(value: f64, low: f64, high: f64) -> f64 {
    let mut out = value;
    if low.is_finite() && out < low {
        out = low;
    }
    if high.is_finite() && out > high {
        out = high;
    }
    out
}

pub fn bound_value(raw: Option<&str>) -> Option<f64> {
    let text = raw?;
    if text.trim().is_empty() {
        return None;
    }
    match text.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Some(number),
        _ => None,
    }
}

#[test]
fn chart_data_static_contracts_match_shipped_module() {
    let src = read(DATA_REL);
    for token in [
        "function parseRef(ref) {",
        "function parseRange(text) {",
        "function clamp(value, low, high) {",
        "function bindRange(text, options) {",
        "function stats(values) {",
        "function fiveNumber(values) {",
        "function regression(values) {",
        "function exponential(values) {",
        "function movingAverage(values, period) {",
        "window.SheetChartingData = {",
        "parseRef: parseRef,",
        "bindRange: bindRange,",
        "movingAverage: movingAverage,",
    ] {
        require_text(&src, token, "chart data export");
    }
    require_text(&src, "function boundsOf(options) {", "boundsOf not found");
    require_text(&src, "function bound(raw) {", "bound helper not found");
    require_text(&src, "if (raw == null) return NaN;", "null min/max handling changed");
    require_text(
        &src,
        "if (typeof raw === \"string\" && raw.trim() === \"\") return NaN;",
        "blank min/max handling changed",
    );
    require_match(
        &src,
        r"Number\.isFinite\(numeric\) \? numeric : NaN",
        "bounds finite coercion changed",
    );
    require_text(
        &src,
        "// Keep source values immutable (#4212); options.min/max only bound",
        "source immutability contract",
    );
    require_text(&src, "function isNumeric(value) {", "isNumeric not found");
    require_text(
        &src,
        "value === \"\" || value === null || typeof value === \"boolean\"",
        "isNumeric reject list changed",
    );
    require_match(&src, r"Number\.isFinite\(Number\(value\)\)", "isNumeric coercion changed");
    require_text(&src, "function numbers(values) {", "numbers not found");
    require_text(
        &src,
        "Number.isFinite(numeric) ? numeric : null",
        "null mapping changed",
    );
    require_text(&src, "function quantile(sorted, probability) {", "quantile not found");
    require_match(
        &src,
        r"Math\.max\(0, Math\.min\(1, probability\)\)",
        "probability not clamped",
    );
    require_text(
        &src,
        "sorted[lower] + (sorted[upper] - sorted[lower]) * (position - lower)",
        "quantile interpolation changed",
    );
}

#[test]
fn chart_data_refs_and_ranges_match_js() {
    assert_eq!(parse_ref("B3"), Some(CellRef { col: 1, row: 2 }));
    assert_eq!(parse_ref("b3"), parse_ref("B3"));
    assert_eq!(parse_ref(" $B$3 "), Some(CellRef { col: 1, row: 2 }));
    assert_eq!(parse_ref("AA1"), Some(CellRef { col: 26, row: 0 }));
    assert_eq!(parse_ref(""), None);
    assert_eq!(parse_ref("A"), None);
    assert_eq!(parse_ref("42"), None);

    assert_eq!(
        parse_range("A1:C2"),
        Some(SheetRange {
            sheet: None,
            start: CellRef { col: 0, row: 0 },
            end: CellRef { col: 2, row: 1 },
        })
    );
    assert_eq!(
        parse_range("Data!C2:A1"),
        Some(SheetRange {
            sheet: Some("Data".to_string()),
            start: CellRef { col: 0, row: 0 },
            end: CellRef { col: 2, row: 1 },
        })
    );
    assert_eq!(parse_range("A1"), None);
    assert_eq!(parse_range("A1:zz"), None);
}

#[test]
fn chart_data_clamp_and_bounds_match_js() {
    assert_eq!(clamp(5.0, 0.0, 3.0), 3.0);
    assert_eq!(clamp(-1.0, 0.0, 3.0), 0.0);
    assert_eq!(clamp(2.0, 0.0, 3.0), 2.0);
    assert_eq!(clamp(5.0, f64::NAN, 3.0), 3.0);
    assert_eq!(clamp(-5.0, 0.0, f64::NAN), 0.0);
    assert_eq!(bound_value(Some("")), None);
    assert_eq!(bound_value(None), None);
    assert_eq!(bound_value(Some("5")), Some(5.0));
    assert_eq!(bound_value(Some("text")), None);
}
