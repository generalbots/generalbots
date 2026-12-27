//! Typed pivot cache planning shared by native XLSX emission and preview (#4838).
//!
//! A pivot cache must keep a text identifier such as `001` distinct from the
//! number `1`, keep missing cells distinct from empty text, and reference one
//! stable per-field shared-item dictionary. This module is pure Rust: it has no
//! I/O, locale, clock or server dependency, so the same planner can be compiled
//! for the native service and for `wasm32-unknown-unknown`.

use std::collections::HashMap;
use std::fmt;

use crate::engine::value::{canonical_error_literal, CellValue};

/// One typed cell value carried into a pivot cache record.
#[derive(Debug, Clone, PartialEq)]
pub enum PivotCacheValue {
    /// The cell is absent or explicitly empty; the record emits `<m/>`.
    Blank,
    /// Text, including the empty string `""` (distinct from [`Self::Blank`]).
    Text(String),
    /// A finite numeric value.
    Number(f64),
    Bool(bool),
    Error(String),
}

impl PivotCacheValue {
    /// Classifies a model cell. The typed value is authoritative; untyped cells
    /// keep the spreadsheet text-identifier rule (`001` stays text) and parse
    /// only finite numbers, booleans and canonical error literals.
    pub fn from_cell(typed: Option<&CellValue>, display: Option<&str>) -> Self {
        if let Some(value) = typed {
            return match value {
                CellValue::Empty => Self::Blank,
                CellValue::Number(number) => canonical_number(*number)
                    .map(Self::Number)
                    .unwrap_or_else(|| Self::Error("#NUM!".to_string())),
                CellValue::Text(text) => Self::Text(text.clone()),
                CellValue::Bool(flag) => Self::Bool(*flag),
                CellValue::Error(error) => Self::Error(error.clone()),
            };
        }
        match display {
            Some(text) => Self::from_untyped_text(text),
            None => Self::Blank,
        }
    }

    fn from_untyped_text(text: &str) -> Self {
        if looks_like_text_identifier(text) {
            return Self::Text(text.to_string());
        }
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            if let Ok(number) = trimmed.parse::<f64>() {
                if let Some(number) = canonical_number(number) {
                    return Self::Number(number);
                }
            }
            if trimmed.eq_ignore_ascii_case("true") {
                return Self::Bool(true);
            }
            if trimmed.eq_ignore_ascii_case("false") {
                return Self::Bool(false);
            }
            if let Some(code) = canonical_error_literal(trimmed) {
                return Self::Error(code.to_string());
            }
        }
        Self::Text(text.to_string())
    }

    /// True only for a missing/blank cell; empty text is not blank.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Blank)
    }

    /// Stable type-inclusive identity key used for dictionary deduplication.
    fn item_key(&self) -> Option<ItemKey> {
        match self {
            Self::Blank => None,
            Self::Text(text) => Some(ItemKey::Text(text.clone())),
            Self::Number(number) => canonical_number(*number)
                .map(|number| ItemKey::Number(number.to_bits())),
            Self::Bool(flag) => Some(ItemKey::Bool(*flag)),
            Self::Error(error) => Some(ItemKey::Error(error.clone())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ItemKey {
    Text(String),
    Number(u64),
    Bool(bool),
    Error(String),
}

/// Per-field shared item dictionary and type metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct PivotCacheFieldPlan {
    /// Unique non-blank items in first-seen row order.
    pub shared_items: Vec<PivotCacheValue>,
    pub contains_blank: bool,
    pub contains_string: bool,
    pub contains_number: bool,
    pub contains_integer: bool,
    pub contains_boolean: bool,
    pub contains_error: bool,
    pub contains_mixed_types: bool,
}

impl Default for PivotCacheFieldPlan {
    fn default() -> Self {
        Self {
            shared_items: Vec::new(),
            contains_blank: false,
            contains_string: false,
            contains_number: false,
            contains_integer: false,
            contains_boolean: false,
            contains_error: false,
            contains_mixed_types: false,
        }
    }
}

impl PivotCacheFieldPlan {
    fn refresh_metadata(&mut self) {
        self.contains_string = false;
        self.contains_number = false;
        self.contains_integer = false;
        self.contains_boolean = false;
        self.contains_error = false;
        let mut kinds = 0u8;
        let mut all_integers = true;
        for item in &self.shared_items {
            match item {
                PivotCacheValue::Blank => {}
                PivotCacheValue::Text(_) => {
                    if !self.contains_string {
                        self.contains_string = true;
                        kinds += 1;
                    }
                }
                PivotCacheValue::Number(number) => {
                    if !self.contains_number {
                        self.contains_number = true;
                        kinds += 1;
                    }
                    if !number.is_finite() || number.fract() != 0.0 {
                        all_integers = false;
                    }
                }
                PivotCacheValue::Bool(_) => {
                    if !self.contains_boolean {
                        self.contains_boolean = true;
                        kinds += 1;
                    }
                }
                PivotCacheValue::Error(_) => {
                    if !self.contains_error {
                        self.contains_error = true;
                        kinds += 1;
                    }
                }
            }
        }
        self.contains_integer = self.contains_number && all_integers;
        self.contains_mixed_types = kinds > 1;
    }
}

/// One cache record: `None` is a missing/blank cell, `Some(index)` references
/// the field's [`PivotCacheFieldPlan::shared_items`] entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PivotCacheRecord {
    pub cells: Vec<Option<u32>>,
}

/// Deterministic plan for a cache definition, records and pivot field items.
#[derive(Debug, Clone, PartialEq)]
pub struct PivotCachePlan {
    pub columns: usize,
    pub fields: Vec<PivotCacheFieldPlan>,
    pub records: Vec<PivotCacheRecord>,
}

impl PivotCachePlan {
    /// Rejects unresolved indexes, wrong widths, duplicate items, blanks in the
    /// shared dictionary and non-finite numbers. Writers call this before
    /// serializing any XML.
    pub fn validate(&self) -> Result<(), PivotCacheError> {
        if self.fields.len() != self.columns {
            return Err(PivotCacheError::FieldCountMismatch {
                expected: self.columns,
                actual: self.fields.len(),
            });
        }
        for (column, field) in self.fields.iter().enumerate() {
            let mut seen: HashMap<ItemKey, usize> = HashMap::with_capacity(field.shared_items.len());
            for (position, item) in field.shared_items.iter().enumerate() {
                if matches!(item, PivotCacheValue::Number(number) if !number.is_finite()) {
                    return Err(PivotCacheError::NonFiniteNumber {
                        column,
                        position,
                    });
                }
                let Some(key) = item.item_key() else {
                    return Err(PivotCacheError::BlankSharedItem {
                        column,
                        position,
                    });
                };
                if seen.insert(key, position).is_some() {
                    return Err(PivotCacheError::DuplicateSharedItem {
                        column,
                        position,
                    });
                }
            }
        }
        for (record_index, record) in self.records.iter().enumerate() {
            if record.cells.len() != self.columns {
                return Err(PivotCacheError::RecordWidthMismatch {
                    record: record_index,
                    expected: self.columns,
                    actual: record.cells.len(),
                });
            }
            for (column, cell) in record.cells.iter().enumerate() {
                let Some(index) = cell else {
                    continue;
                };
                let count = self
                    .fields
                    .get(column)
                    .map(|field| field.shared_items.len())
                    .unwrap_or(0);
                if (*index as usize) >= count {
                    return Err(PivotCacheError::UnresolvedItemIndex {
                        column,
                        record: record_index,
                        index: *index,
                        count,
                    });
                }
            }
        }
        Ok(())
    }

    /// Resolves one record cell to its shared item, or `None` when it is blank
    /// or the index is unresolved.
    #[must_use]
    pub fn resolve(&self, column: usize, index: u32) -> Option<&PivotCacheValue> {
        self.fields
            .get(column)
            .and_then(|field| field.shared_items.get(index as usize))
    }
}

/// Validation / planning failure for pivot cache records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PivotCacheError {
    WidthMismatch {
        row: usize,
        expected: usize,
        actual: usize,
    },
    FieldCountMismatch {
        expected: usize,
        actual: usize,
    },
    RecordWidthMismatch {
        record: usize,
        expected: usize,
        actual: usize,
    },
    UnresolvedItemIndex {
        column: usize,
        record: usize,
        index: u32,
        count: usize,
    },
    TooManyItems {
        column: usize,
    },
    BlankSharedItem {
        column: usize,
        position: usize,
    },
    NonFiniteNumber {
        column: usize,
        position: usize,
    },
    NonFiniteInput {
        column: usize,
        row: usize,
    },
    DuplicateSharedItem {
        column: usize,
        position: usize,
    },
}

impl fmt::Display for PivotCacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WidthMismatch {
                row,
                expected,
                actual,
            } => write!(
                f,
                "pivot cache row {row} has {actual} cells; expected {expected}"
            ),
            Self::FieldCountMismatch { expected, actual } => write!(
                f,
                "pivot cache has {actual} fields; expected {expected}"
            ),
            Self::RecordWidthMismatch {
                record,
                expected,
                actual,
            } => write!(
                f,
                "pivot cache record {record} has {actual} cells; expected {expected}"
            ),
            Self::UnresolvedItemIndex {
                column,
                record,
                index,
                count,
            } => write!(
                f,
                "pivot cache record {record} column {column} references unresolved shared item {index} (count {count})"
            ),
            Self::TooManyItems { column } => {
                write!(f, "pivot cache column {column} exceeds the item index range")
            }
            Self::BlankSharedItem { column, position } => write!(
                f,
                "pivot cache column {column} shared item {position} is blank"
            ),
            Self::NonFiniteNumber { column, position } => write!(
                f,
                "pivot cache column {column} shared item {position} is not finite"
            ),
            Self::NonFiniteInput { column, row } => write!(
                f,
                "pivot cache column {column} row {row} is not a finite number"
            ),
            Self::DuplicateSharedItem { column, position } => write!(
                f,
                "pivot cache column {column} shared item {position} duplicates an earlier item"
            ),
        }
    }
}

/// Builds the per-field shared-item dictionary and record indexes once.
///
/// Rows whose cells are all [`PivotCacheValue::Blank`] are skipped. Item order
/// is deterministic (first appearance in row/column order), and identity
/// includes the value type (`Text("1")`, `Number(1.0)` and `Bool(true)` are
/// different items; empty text and missing cells are different too).
pub fn plan_pivot_items(
    columns: usize,
    rows: &[Vec<PivotCacheValue>],
) -> Result<PivotCachePlan, PivotCacheError> {
    let mut fields = vec![PivotCacheFieldPlan::default(); columns];
    let mut lookups: Vec<HashMap<ItemKey, u32>> =
        (0..columns).map(|_| HashMap::new()).collect();
    let mut records = Vec::new();
    for (row_index, row) in rows.iter().enumerate() {
        if row.len() != columns {
            return Err(PivotCacheError::WidthMismatch {
                row: row_index,
                expected: columns,
                actual: row.len(),
            });
        }
        if row.iter().all(PivotCacheValue::is_blank) {
            continue;
        }
        let mut cells = vec![None; columns];
        for (column, value) in row.iter().enumerate() {
            if value.is_blank() {
                fields[column].contains_blank = true;
                continue;
            }
            if matches!(value, PivotCacheValue::Number(number) if !number.is_finite()) {
                return Err(PivotCacheError::NonFiniteInput {
                    column,
                    row: row_index,
                });
            }
            let Some(key) = value.item_key() else {
                return Err(PivotCacheError::BlankSharedItem {
                    column,
                    position: row_index,
                });
            };
            let index = if let Some(index) = lookups[column].get(&key) {
                *index
            } else {
                let next = u32::try_from(fields[column].shared_items.len()).map_err(|_| {
                    PivotCacheError::TooManyItems { column }
                })?;
                fields[column].shared_items.push(value.clone());
                lookups[column].insert(key, next);
                next
            };
            cells[column] = Some(index);
        }
        records.push(PivotCacheRecord { cells });
    }
    for field in &mut fields {
        field.refresh_metadata();
    }
    let plan = PivotCachePlan {
        columns,
        fields,
        records,
    };
    plan.validate()?;
    Ok(plan)
}

fn canonical_number(number: f64) -> Option<f64> {
    if !number.is_finite() {
        return None;
    }
    Some(if number == 0.0 { 0.0 } else { number })
}

/// Mirrors the XLSX cell guard: a raw identifier with a leading zero and only
/// digits (`0017`) stays text instead of becoming the number 17.
fn looks_like_text_identifier(value: &str) -> bool {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    bytes.len() >= 2 && bytes[0] == b'0' && bytes[1..].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
#[path = "pivot_cache_tests.rs"]
mod tests;
