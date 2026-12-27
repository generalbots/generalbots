//! #4842 — shared, deterministic planning for linked chart cache and embedded
//! workbook edits.
//!
//! This module is dependency-free so the exact same Rust function compiles for
//! the native server (`botslides`) and for `wasm32-unknown-unknown` in the
//! slides chart-binding worker. It maps changed series/point IDs to cache
//! positions and worksheet cells, verifies the current workbook values, detects
//! conflicting assignments to a shared cell, and reports unchanged, staged and
//! unsupported outcomes separately. Nothing here claims a save: the server
//! recomputes from the authoritative package and publishes only after both the
//! chart XML and workbook bytes reparse.

use std::collections::BTreeMap;

/// Maximum number of cells a single chart binding formula may expand to.
pub const MAX_BINDING_CELLS: usize = 10_000;
/// Highest zero-based column addressable by an A1 reference (XFD).
pub const MAX_COLUMN_INDEX: u32 = 16_383;
/// Highest zero-based row addressable by an A1 reference (row 1048576).
pub const MAX_ROW_INDEX: u32 = 1_048_575;

#[derive(Debug, Clone, PartialEq)]
pub struct ChartBindingSeries {
    pub series_index: usize,
    pub point_ids: Vec<usize>,
    pub cached_values: Vec<f64>,
    pub desired_values: Vec<f64>,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartBindingChart {
    pub chart_id: String,
    /// `Some(part)` for an embedded workbook, `None` for cache-only charts and
    /// external links (external workbooks are never fetched).
    pub workbook_part: Option<String>,
    pub series: Vec<ChartBindingSeries>,
}

/// Referenced workbook cells by sheet name. A present cell with `None` exists
/// in the worksheet but has no usable numeric value; a missing key means the
/// cell is absent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartBindingWorkbook {
    pub sheets: BTreeMap<String, BTreeMap<String, Option<f64>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartCacheEdit {
    pub chart_id: String,
    pub series_index: usize,
    pub point_id: usize,
    pub cached_value: f64,
    pub desired_value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartCellEdit {
    pub workbook_part: String,
    pub sheet: String,
    pub cell: String,
    pub expected_value: f64,
    pub desired_value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartVerifiedNoop {
    pub chart_id: String,
    pub series_index: usize,
    pub point_id: usize,
    pub workbook_part: String,
    pub sheet: String,
    pub cell: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartBindingPlan {
    pub cache_edits: Vec<ChartCacheEdit>,
    pub cell_edits: Vec<ChartCellEdit>,
    pub verified_noops: Vec<ChartVerifiedNoop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartBindingRefusalKind {
    UnsupportedBinding,
    MissingWorkbook,
    MissingDestination,
    UnverifiableCell,
    ValueMismatch,
    Conflict,
    InvalidSeries,
}

impl ChartBindingRefusalKind {
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedBinding => "unsupported_binding",
            Self::MissingWorkbook => "missing_workbook",
            Self::MissingDestination => "missing_destination",
            Self::UnverifiableCell => "unverifiable_cell",
            Self::ValueMismatch => "value_mismatch",
            Self::Conflict => "conflict",
            Self::InvalidSeries => "invalid_series",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartBindingRefusal {
    pub chart_id: String,
    pub series_index: Option<usize>,
    pub point_id: Option<usize>,
    pub kind: ChartBindingRefusalKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChartBindingOutcome {
    Unchanged,
    Staged(ChartBindingPlan),
    Unsupported(ChartBindingRefusal),
}

pub(crate) fn nearly_equal(left: f64, right: f64) -> bool {
    left.is_finite()
        && right.is_finite()
        && (left - right).abs() <= 1e-9
}

pub(crate) fn refuse(
    chart_id: &str,
    series_index: Option<usize>,
    point_id: Option<usize>,
    kind: ChartBindingRefusalKind,
    detail: impl Into<String>,
) -> ChartBindingOutcome {
    ChartBindingOutcome::Unsupported(ChartBindingRefusal {
        chart_id: chart_id.to_string(),
        series_index,
        point_id,
        kind,
        detail: detail.into(),
    })
}

/// Canonical uppercase A1 reference (`$b$3` -> `B3`) for a single cell.
pub fn canonical_cell_reference(raw: &str) -> Option<String> {
    let (row, col) = parse_cell(raw)?;
    Some(cell_reference(row, col))
}

fn parse_cell(raw: &str) -> Option<(u32, u32)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut letters = String::new();
    let mut digits = String::new();
    let mut saw_digit = false;
    for ch in trimmed.chars() {
        if ch == '$' {
            continue;
        }
        if ch.is_ascii_alphabetic() && !saw_digit {
            letters.push(ch.to_ascii_uppercase());
        } else if ch.is_ascii_digit() {
            saw_digit = true;
            digits.push(ch);
        } else {
            return None;
        }
    }
    if letters.is_empty() || digits.is_empty() || letters.len() > 3 {
        return None;
    }
    let mut col = 0u32;
    for ch in letters.chars() {
        col = col
            .checked_mul(26)?
            .checked_add(ch as u32 - 'A' as u32 + 1)?;
    }
    let col = col.checked_sub(1)?;
    if col > MAX_COLUMN_INDEX {
        return None;
    }
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    if row > MAX_ROW_INDEX {
        return None;
    }
    Some((row, col))
}

fn column_letters(mut col: u32) -> String {
    let mut letters = String::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        letters.insert(0, char::from(b'A' + remainder as u8));
        col = (col - 1) / 26;
    }
    letters
}

fn cell_reference(row: u32, col: u32) -> String {
    format!("{}{}", column_letters(col + 1), row + 1)
}

/// Parses a chart series formula (`Data!$B$2:$B$3`, `'Bob''s sheet'!C2`)
/// into sheet name plus canonical cell references in value order. Syntax
/// follows the portable A1 range parser in `botsheet-core::chart_data`;
/// non-contiguous names and two-dimensional rectangles are refused.
pub fn parse_chart_binding_formula(
    formula: &str,
) -> Result<(Option<String>, Vec<String>), String> {
    let expression = formula.trim().trim_start_matches('=').trim();
    if expression.is_empty() {
        return Err("empty formula".to_string());
    }
    let (sheet, range) = if let Some(after_quote) = expression.strip_prefix('\'') {
        let mut name = String::new();
        let mut chars = after_quote.chars();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            if ch == '\'' {
                if chars.clone().next() == Some('\'') {
                    name.push('\'');
                    chars.next();
                    continue;
                }
                closed = true;
                break;
            }
            name.push(ch);
        }
        if !closed {
            return Err("unterminated quoted sheet name".to_string());
        }
        let tail: String = chars.collect();
        let tail = tail.trim_start();
        let Some(rest) = tail.strip_prefix('!') else {
            return Err("quoted sheet name is not followed by !".to_string());
        };
        (Some(name), rest.trim().to_string())
    } else if let Some((sheet, range)) = expression.rsplit_once('!') {
        let sheet = sheet.trim();
        if sheet.is_empty() || sheet.contains('!') {
            return Err("invalid sheet prefix".to_string());
        }
        (Some(sheet.to_string()), range.trim().to_string())
    } else {
        (None, expression.to_string())
    };
    if range.is_empty() || range.contains('!') {
        return Err("binding range is not a contiguous A1 reference".to_string());
    }
    let mut parts = range.split(':');
    let Some(start) = parts.next() else {
        return Err("binding range is empty".to_string());
    };
    let end = parts.next().unwrap_or(start);
    if parts.next().is_some() {
        return Err("binding range has more than two endpoints".to_string());
    }
    let (row1, col1) = parse_cell(start).ok_or_else(|| "invalid range start".to_string())?;
    let (row2, col2) = parse_cell(end).ok_or_else(|| "invalid range end".to_string())?;
    let mut refs = Vec::new();
    if row1 == row2 && col1 == col2 {
        refs.push(cell_reference(row1, col1));
    } else if col1 == col2 {
        for row in row1.min(row2)..=row1.max(row2) {
            refs.push(cell_reference(row, col1));
            if refs.len() > MAX_BINDING_CELLS {
                return Err("binding range exceeds the cell limit".to_string());
            }
        }
    } else if row1 == row2 {
        for col in col1.min(col2)..=col1.max(col2) {
            refs.push(cell_reference(row1, col));
            if refs.len() > MAX_BINDING_CELLS {
                return Err("binding range exceeds the cell limit".to_string());
            }
        }
    } else {
        return Err("binding range must be one row or one column".to_string());
    }
    if refs.is_empty() {
        return Err("binding range has no cells".to_string());
    }
    Ok((sheet, refs))
}

pub(crate) fn resolve_sheet<'a>(
    workbook: &'a ChartBindingWorkbook,
    sheet: Option<&str>,
) -> Result<(&'a str, &'a BTreeMap<String, Option<f64>>), String> {
    match sheet {
        Some(name) => {
            if let Some((key, cells)) = workbook.sheets.get_key_value(name) {
                return Ok((key.as_str(), cells));
            }
            let mut found: Option<(&String, &BTreeMap<String, Option<f64>>)> = None;
            for (key, cells) in &workbook.sheets {
                if key.eq_ignore_ascii_case(name) {
                    if found.is_some() {
                        return Err(format!("worksheet '{name}' is ambiguous"));
                    }
                    found = Some((key, cells));
                }
            }
            match found {
                Some((key, cells)) => Ok((key.as_str(), cells)),
                None => Err(format!("worksheet '{name}' is missing")),
            }
        }
        None => {
            if workbook.sheets.len() != 1 {
                return Err("series formula has no sheet and workbook does not have exactly one worksheet".to_string());
            }
            match workbook.sheets.iter().next() {
                Some((key, cells)) => Ok((key.as_str(), cells)),
                None => Err("workbook has no worksheets".to_string()),
            }
        }
    }
}

