//! Chart range resolution (split from `chart_read`).
//!
//! Resolves a chart series reference (`Sheet1!$A$2:$A$5`) against the imported
//! worksheet model into the numeric values and string labels the renderer needs.
//! [`resolve_values_checked`] also says whether the reference still resolves, so
//! a dangling series is reported instead of silently rendering an empty chart
//! (#3193).
//!
//! References may name another worksheet (quoted or not), use absolute markers,
//! repeat a sheet per area, or be a comma-separated union of non-contiguous
//! areas (`'Other Sheet'!$C$2:$C$5,'Other Sheet'!$E$2:$E$5`).

use crate::types::{CellData, Worksheet};

/// Whether a chart series reference still resolves against the workbook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RangeStatus {
    /// At least one cell resolved.
    Ok,
    /// The reference names a worksheet the model does not contain.
    MissingSheet,
    /// The reference names a sheet but the range itself is malformed.
    MissingRange,
    /// The range parses but no cell inside it carries a value (deleted data).
    Empty,
}

impl RangeStatus {
    pub(crate) fn is_dangling(self) -> bool {
        !matches!(self, Self::Ok)
    }
}

/// One series derived from a rectangular selection or a series reference.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedChartSeries {
    pub(crate) name: Option<String>,
    pub(crate) values: Vec<f64>,
    pub(crate) categories: Vec<String>,
    pub(crate) name_ref: Option<String>,
    pub(crate) categories_ref: Option<String>,
    pub(crate) values_ref: Option<String>,
    pub(crate) dangling: bool,
}

/// Labels plus named series resolved from a chart data range.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ResolvedChartData {
    pub(crate) labels: Vec<String>,
    pub(crate) series: Vec<ResolvedChartSeries>,
}

/// Resolves a chart range reference against the matching worksheet and
/// returns the cell strings in row-major order.
pub(crate) fn resolve_range_values(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Vec<f64> {
    resolve_values_checked(range, default_ws, worksheets).0
}

/// Like [`resolve_range_values`], also reporting why a reference is empty.
pub(crate) fn resolve_values_checked(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> (Vec<f64>, RangeStatus) {
    let areas = match resolve_areas(range, default_ws, worksheets) {
        Ok(areas) => areas,
        Err(status) => return (Vec::new(), status),
    };
    let mut out = Vec::new();
    for (ws_idx, r0, c0, r1, c1) in areas {
        let Some(worksheet) = worksheets.get(ws_idx) else {
            continue;
        };
        for r in r0..=r1 {
            for c in c0..=c1 {
                let key = format!("{r},{c}");
                if let Some(cell) = worksheet.data.get(&key) {
                    if let Some(num) = parse_number(cell) {
                        values.push(num);
                    }
                }
            }
        }
    }
    let status = if values.is_empty() {
        RangeStatus::Empty
    } else {
        RangeStatus::Ok
    };
    (values, status)
}

pub(crate) fn resolve_range_labels(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Vec<String> {
    let Ok(areas) = resolve_areas(range, default_ws, worksheets) else {
        return Vec::new();
    };
    let mut labels = Vec::new();
    for (ws_idx, r0, c0, r1, c1) in areas {
        let Some(worksheet) = worksheets.get(ws_idx) else {
            continue;
        };
        for r in r0..=r1 {
            for c in c0..=c1 {
                let key = format!("{r},{c}");
                if let Some(cell) = worksheet.data.get(&key) {
                    labels.push(cell.value.clone().unwrap_or_default());
                }
            }
        }
    }
    labels
}

/// Resolves a tabular chart selection into named series, category labels and
/// canonical sheet-qualified references that Excel can reopen.
pub(crate) fn resolve_single_cell(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Option<String> {
    let Ok(areas) = resolve_areas(range, default_ws, worksheets) else {
        return None;
    };
    let first = areas.first()?;
    let key = format!("{},{}", first.1, first.2);
    worksheets
        .get(first.0)?
        .data
        .get(&key)
        .and_then(|c| c.value.clone())
}

/// Resolves a reference (possibly several comma-separated areas) to normalized
/// worksheet/bounds tuples. `Err` reports which part of the reference failed.
pub(super) fn resolve_areas(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Result<Vec<(usize, u32, u32, u32, u32)>, RangeStatus> {
    let areas = split_top_level_areas(range);
    if areas.is_empty() {
        return Err(RangeStatus::MissingRange);
    }
    let mut resolved = Vec::new();
    for area in areas {
        let area = area.trim();
        if area.is_empty() {
            return Err(RangeStatus::MissingRange);
        }
        let Some((sheet_part, cell_part)) = split_sheet_prefix(area) else {
            return Err(RangeStatus::MissingRange);
        };
        let ws_idx = match sheet_part {
            Some(name) => match worksheets
                .iter()
                .position(|w| w.name.eq_ignore_ascii_case(name.as_str()))
            {
                Some(index) => index,
                None => return Err(RangeStatus::MissingSheet),
            },
            None => {
                if worksheets.get(default_ws).is_none() {
                    return Err(RangeStatus::MissingSheet);
                }
                default_ws
            }
        };
        let Some((r0, c0, r1, c1)) = parse_range_bounds(cell_part) else {
            return Err(RangeStatus::MissingRange);
        };
        resolved.push((ws_idx, r0, c0, r1, c1));
    }
    Ok(resolved)
}

fn split_top_level_areas(range: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let bytes = range.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes && i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                i += 2;
                continue;
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            out.push(&range[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    out.push(&range[start..]);
    out
}

/// Splits `'Other Sheet'!A1:B2` or `Other!A1:B2` or `A1:B2` into the optional
/// unescaped sheet name and the cell-range part.
fn split_sheet_prefix(area: &str) -> Option<(Option<String>, &str)> {
    let trimmed = area.trim();
    if trimmed.starts_with('\'') {
        let body = &trimmed[1..];
        let chars: Vec<char> = body.chars().collect();
        let mut name = String::new();
        let mut i = 0usize;
        let mut closed = None;
        while i < chars.len() {
            if chars[i] == '\'' {
                if i + 1 < chars.len() && chars[i + 1] == '\'' {
                    name.push('\'');
                    i += 2;
                    continue;
                }
                closed = Some(i);
                break;
            }
            name.push(chars[i]);
            i += 1;
        }
        let close = closed?;
        let rest: String = chars[close + 1..].iter().collect();
        let rest = rest.trim_start();
        let cell_part = rest.strip_prefix('!')?;
        return Some((Some(name), cell_part));
    }
    match trimmed.split_once('!') {
        Some((name, cell)) => Some((Some(name.trim().trim_matches('\'').to_string()), cell)),
        None => Some((None, trimmed)),
    }
}

fn parse_range_bounds(range: &str) -> Option<(u32, u32, u32, u32)> {
    let cell_part = range.split('!').next_back().unwrap_or(range);
    let cell_part = cell_part.replace('$', "");
    let parts: Vec<&str> = cell_part.split(':').collect();
    if parts.len() > 2 {
        return None;
    }
    let (r1, c1) = parse_cell_ref(parts[0].trim())?;
    let (r2, c2) = parts
        .get(1)
        .and_then(|p| parse_cell_ref(p.trim()))
        .unwrap_or((r1, c1));
    Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

fn parse_number(cell: &CellData) -> Option<f64> {
    if let Some(botsheet_core::engine::value::CellValue::Number(n)) = &cell.typed {
        return Some(*n);
    }
    cell.value
        .as_deref()
        .and_then(parse_number_text)
}

pub(super) fn parse_number_text(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok()
}

fn parse_cell_ref(cell_ref: &str) -> Option<(u32, u32)> {
    let mut col_str = String::new();
    let mut row_str = String::new();

    for c in cell_ref.chars() {
        if c.is_ascii_alphabetic() {
            col_str.push(c.to_ascii_uppercase());
        } else if c.is_ascii_digit() {
            row_str.push(c);
        } else if c != '$' && !c.is_whitespace() {
            return None;
        }
    }

    if col_str.is_empty() || row_str.is_empty() {
        return None;
    }

    let col = col_str
        .chars()
        .fold(0u32, |acc, c| acc * 26 + (c as u32 - 'A' as u32 + 1));

    let row: u32 = row_str.parse().ok()?;

    Some((row.saturating_sub(1), col.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::super::chart_table::resolve_chart_data;
    use super::*;
    use crate::types::Worksheet;
    use std::collections::HashMap;

    fn cell(value: &str) -> CellData {
        CellData {
            value: Some(value.to_string()),
            typed: None,
            formula: None,
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        }
    }

    fn sheet(name: &str, rows: &[(u32, u32, &str)]) -> Worksheet {
        let mut data = HashMap::new();
        for (row, col, value) in rows {
            data.insert(format!("{row},{col}"), cell(value));
        }
        Worksheet {
            name: name.to_string(),
            data,
            ..Worksheet::default()
        }
    }

    #[test]
    fn quoted_sheet_name_and_repeated_areas_resolve() {
        let worksheets = vec![
            sheet("Ativo", &[(0, 0, "10")]),
            sheet(
                "Other Sheet",
                &[(0, 0, "900"), (1, 0, "800"), (0, 1, "7"), (1, 1, "6")],
            ),
        ];
        let (values, status) =
            resolve_values_checked("'Other Sheet'!$A$1:$A$2", 0, &worksheets);
        assert_eq!(status, RangeStatus::Ok);
        assert_eq!(values, vec![900.0, 800.0]);

        let (union, status) = resolve_values_checked(
            "'Other Sheet'!$A$1:$A$2,'Other Sheet'!$B$1:$B$2",
            0,
            &worksheets,
        );
        assert_eq!(status, RangeStatus::Ok);
        assert_eq!(union, vec![900.0, 800.0, 7.0, 6.0]);
    }

    #[test]
    fn table_resolution_preserves_named_series_and_labels() {
        let worksheets = vec![sheet(
            "Plan1",
            &[
                (0, 0, "Month"),
                (0, 1, "Sales"),
                (0, 2, "Cost"),
                (1, 0, "Jan"),
                (1, 1, "-40"),
                (1, 2, "5"),
                (2, 0, "Feb"),
                (2, 1, "80"),
                (2, 2, "12"),
            ],
        )];
        let data = resolve_chart_data("A1:C3", None, 0, &worksheets);
        assert_eq!(data.labels, vec!["Jan", "Feb"]);
        assert_eq!(data.series.len(), 2);
        assert_eq!(data.series[0].name.as_deref(), Some("Sales"));
        assert_eq!(data.series[1].name.as_deref(), Some("Cost"));
        assert_eq!(data.series[0].values, vec![-40.0, 80.0]);
        assert_eq!(data.series[1].values, vec![5.0, 12.0]);
        assert_eq!(
            data.series[0].values_ref.as_deref(),
            Some("Plan1!$B$2:$B$3")
        );
        assert_eq!(
            data.series[0].categories_ref.as_deref(),
            Some("Plan1!$A$2:$A$3")
        );
    }

    #[test]
    fn explicit_sheet_and_non_contiguous_series_resolve() {
        let worksheets = vec![
            sheet("Ativo", &[(0, 0, "-40"), (1, 0, "80")]),
            sheet(
                "Other",
                &[
                    (0, 2, "900"),
                    (1, 2, "800"),
                    (0, 4, "1"),
                    (1, 4, "2"),
                ],
            ),
        ];
        let data = resolve_chart_data(
            "'Other'!$C$1:$C$2,'Other'!$E$1:$E$2",
            None,
            0,
            &worksheets,
        );
        assert_eq!(data.series.len(), 2);
        assert_eq!(data.series[0].values, vec![900.0, 800.0]);
        assert_eq!(data.series[1].values, vec![1.0, 2.0]);
        assert_eq!(
            data.series[0].values_ref.as_deref(),
            Some("Other!$C$1:$C$2")
        );
        assert_eq!(
            data.series[1].values_ref.as_deref(),
            Some("Other!$E$1:$E$2")
        );
    }
}

#[cfg(test)]
#[path = "chart_table_tests.rs"]
mod table_tests;
