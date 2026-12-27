//! Pure row-sort planning shared by the native sheet handler and WASM (#4835).
//!
//! This module has no crate dependencies so the same source compiles for the
//! server and for `wasm32-unknown-unknown` in the sheet Web Worker. It owns the
//! stable sort key and the row permutation; the token-based formula rewrites
//! live in [`crate::sort_plan_refs`] and are shared by both targets too.

use std::cmp::Ordering;
use std::collections::HashMap;

pub use crate::sort_plan_refs::{rewrite_external_formula, translate_moving_formula};

const MAX_SORT_ROWS: u32 = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Address,
    FollowRecords,
}

impl SortMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "address" | "address-based" => Some(Self::Address),
            "follow" | "follow-records" | "follow_records" => Some(Self::FollowRecords),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::FollowRecords => "follow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SortClass {
    Number,
    NumericText,
    Text,
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortKey {
    pub class: SortClass,
    pub number: Option<f64>,
    pub text: String,
}

/// Accepts display text that is unambiguously numeric (optional sign, decimal
/// part and exponent); non-finite values and forms the JS client cannot mirror
/// (`inf`, hex, …) are deliberately not numeric text.
pub fn numeric_text(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let first = trimmed.as_bytes().first()?;
    if !(first.is_ascii_digit() || matches!(first, b'+' | b'-' | b'.')) {
        return None;
    }
    let value = trimmed.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

impl SortKey {
    /// Builds the total-order key from a typed number (if the cell held one)
    /// and its display text. Mirrors `sort_filter::sort_key` and the JS client.
    pub fn from_parts(typed_number: Option<f64>, text: &str) -> Self {
        let typed = typed_number.filter(|value| value.is_finite());
        if let Some(number) = typed {
            return Self {
                class: SortClass::Number,
                number: Some(number),
                text: text.to_string(),
            };
        }
        if let Some(number) = numeric_text(text) {
            return Self {
                class: SortClass::NumericText,
                number: Some(number),
                text: text.to_string(),
            };
        }
        if text.trim().is_empty() {
            return Self {
                class: SortClass::Empty,
                number: None,
                text: text.to_string(),
            };
        }
        Self {
            class: SortClass::Text,
            number: None,
            text: text.to_string(),
        }
    }

    pub fn compare(&self, other: &Self) -> Ordering {
        self.class
            .cmp(&other.class)
            .then_with(|| match (self.number, other.number) {
                (Some(left), Some(right)) => left.total_cmp(&right),
                _ => Ordering::Equal,
            })
            .then_with(|| self.text.cmp(&other.text))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortRowInput {
    pub row: u32,
    pub typed_number: Option<f64>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaCell {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub formula: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortPlanRequest {
    pub sheet_id: String,
    pub sheet_name: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub sort_col: u32,
    pub ascending: bool,
    pub mode: SortMode,
    pub rows: Vec<SortRowInput>,
    pub formulas: Vec<FormulaCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowMove {
    pub source_row: u32,
    pub dest_row: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortEdit {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub formula: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortPlan {
    /// Row moves ordered by destination row (the visual row order).
    pub permutation: Vec<RowMove>,
    /// Ordered formula edits: moved formulas and, in follow mode, external
    /// single-cell dependencies. Sorted by sheet, row, column.
    pub edits: Vec<SortEdit>,
}

impl SortPlan {
    pub fn destination_of(&self, source_row: u32) -> u32 {
        self.permutation
            .iter()
            .find(|row| row.source_row == source_row)
            .map(|row| row.dest_row)
            .unwrap_or(source_row)
    }

    /// Destination rows indexed by `source_row - start_row`, the shape used by
    /// the native and WASM parity fixtures.
    pub fn destinations_by_source(&self, start_row: u32, end_row: u32) -> Vec<u32> {
        (start_row..=end_row)
            .map(|row| self.destination_of(row))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortRefusal {
    InvalidRange(String),
    SortColumnOutsideRange,
    IncompleteRows,
    PartialRange(String),
}

impl SortRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRange(_) => "invalid-range",
            Self::SortColumnOutsideRange => "sort-column-outside-range",
            Self::IncompleteRows => "incomplete-selection",
            Self::PartialRange(_) => "partial-range",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::InvalidRange(message) => message.clone(),
            Self::SortColumnOutsideRange => {
                "Sort column is outside the selected range".to_string()
            }
            Self::IncompleteRows => {
                "The selection does not carry every row needed to plan the sort".to_string()
            }
            Self::PartialRange(reference) => format!(
                "Range {reference} partially overlaps the sorted rows; split it or sort the complete records"
            ),
        }
    }
}

/// Plans a row sort over a complete selection. Rows missing from `rows` are a
/// refusal, never a silent partial permutation.
pub fn plan_row_sort(request: &SortPlanRequest) -> Result<SortPlan, SortRefusal> {
    if request.start_row > request.end_row || request.start_col > request.end_col {
        return Err(SortRefusal::InvalidRange(
            "Sort range has reversed bounds".to_string(),
        ));
    }
    if request.sort_col < request.start_col || request.sort_col > request.end_col {
        return Err(SortRefusal::SortColumnOutsideRange);
    }
    let width = request
        .end_row
        .saturating_sub(request.start_row)
        .saturating_add(1);
    if width > MAX_SORT_ROWS {
        return Err(SortRefusal::InvalidRange(
            "Sort range is too large".to_string(),
        ));
    }
    let mut rows_by_source: HashMap<u32, &SortRowInput> =
        HashMap::with_capacity(usize::try_from(width).unwrap_or(0));
    for row in &request.rows {
        if row.row < request.start_row || row.row > request.end_row {
            return Err(SortRefusal::InvalidRange(format!(
                "Row {} is outside the sorted range",
                row.row
            )));
        }
        if rows_by_source.insert(row.row, row).is_some() {
            return Err(SortRefusal::InvalidRange(format!(
                "Row {} was supplied more than once",
                row.row
            )));
        }
    }
    if rows_by_source.len() != usize::try_from(width).unwrap_or(usize::MAX) {
        return Err(SortRefusal::IncompleteRows);
    }

    let mut ordered: Vec<&SortRowInput> = Vec::with_capacity(rows_by_source.len());
    for row in request.start_row..=request.end_row {
        let Some(input) = rows_by_source.get(&row) else {
            return Err(SortRefusal::IncompleteRows);
        };
        ordered.push(input);
    }
    let keys: HashMap<u32, SortKey> = ordered
        .iter()
        .map(|row| {
            (
                row.row,
                SortKey::from_parts(row.typed_number, row.text.as_str()),
            )
        })
        .collect();
    ordered.sort_by(|a, b| {
        let ordering = match (keys.get(&a.row), keys.get(&b.row)) {
            (Some(left), Some(right)) => left.compare(right),
            _ => Ordering::Equal,
        };
        let ordering = if request.ascending {
            ordering
        } else {
            ordering.reverse()
        };
        ordering.then_with(|| a.row.cmp(&b.row))
    });
    let permutation: Vec<RowMove> = ordered
        .iter()
        .enumerate()
        .map(|(offset, row)| RowMove {
            source_row: row.row,
            dest_row: request.start_row + offset as u32,
        })
        .collect();
    let destination_by_source: HashMap<u32, u32> = permutation
        .iter()
        .map(|row| (row.source_row, row.dest_row))
        .collect();

    let mut edits: Vec<SortEdit> = Vec::new();
    for cell in &request.formulas {
        let inside_sorted_sheet = cell.sheet.eq_ignore_ascii_case(request.sheet_name.as_str());
        let inside_rectangle = inside_sorted_sheet
            && cell.row >= request.start_row
            && cell.row <= request.end_row
            && cell.col >= request.start_col
            && cell.col <= request.end_col;
        if inside_rectangle {
            let dest_row = *destination_by_source.get(&cell.row).unwrap_or(&cell.row);
            let dr = i64::from(dest_row) - i64::from(cell.row);
            if dr != 0 {
                let translated = translate_moving_formula(&cell.formula, dr);
                if translated != cell.formula {
                    edits.push(SortEdit {
                        sheet: cell.sheet.clone(),
                        row: cell.row,
                        col: cell.col,
                        formula: translated,
                    });
                }
            }
            continue;
        }
        if request.mode == SortMode::FollowRecords {
            let rewritten = rewrite_external_formula(
                &cell.formula,
                cell.sheet.as_str(),
                request,
                &destination_by_source,
            )?;
            if rewritten != cell.formula {
                edits.push(SortEdit {
                    sheet: cell.sheet.clone(),
                    row: cell.row,
                    col: cell.col,
                    formula: rewritten,
                });
            }
        }
    }
    edits.sort_by(|a, b| {
        a.sheet
            .to_ascii_lowercase()
            .cmp(&b.sheet.to_ascii_lowercase())
            .then_with(|| a.sheet.cmp(&b.sheet))
            .then_with(|| a.row.cmp(&b.row))
            .then_with(|| a.col.cmp(&b.col))
    });
    edits.dedup_by(|a, b| {
        a.sheet.eq_ignore_ascii_case(b.sheet.as_str()) && a.row == b.row && a.col == b.col
    });

    Ok(SortPlan { permutation, edits })
}

#[cfg(test)]
#[path = "sort_plan_tests.rs"]
mod tests;
