//! Selector syntax and numeric coercion for the live metric sources (#3216).
//!
//! Kept apart from `metric_source_live.rs` (provider/timeout) so each file
//! stays small. Nothing here performs I/O: the workbook is already in memory
//! and a command answer is already JSON, so the whole contract is testable
//! without Drive or a command catalog.
//!
//! `sheet` selector: `<workbook>#<worksheet>!<reference>` (the `#worksheet`
//! part is optional). `<workbook>` is a Sheet app id or a Drive path;
//! `<reference>` is `A1`, `A1:B10`, `A:C` or `1:5`. A range resolves to the sum
//! of its numeric cells, so a KPI column works without extra syntax.
//!
//! `api_command` expression: `<command>` or `<command> {"param": "value"}`.

use super::metric_source::{parse_scalar_text, SourceError};

/// Longest accepted selector / command expression.
pub(crate) const MAX_LIVE_EXPRESSION_CHARS: usize = 1_000;
/// Largest rectangular range materialised from a workbook.
pub(crate) const MAX_RANGE_CELLS: u64 = 100_000;
/// Sentinel for an unbounded side (`A:C`, `1:5`), filtered over the cell map.
const UNBOUNDED: u32 = u32::MAX;
/// Object keys that carry the intended number, most specific first.
const NUMERIC_KEYS: &[&str] = &[
    "value",
    "current_value",
    "total_taxes",
    "total",
    "count",
    "amount",
    "sum",
    "result",
    "breakdown",
    "data",
];

/// A cell rectangle, 0-based and inclusive like the sheet model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellRange {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

impl CellRange {
    fn single(row: u32, col: u32) -> Self {
        Self {
            start_row: row,
            start_col: col,
            end_row: row,
            end_col: col,
        }
    }

    fn is_single(self) -> bool {
        self.start_row == self.end_row && self.start_col == self.end_col
    }

    fn contains(self, row: u32, col: u32) -> bool {
        row >= self.start_row
            && row <= self.end_row
            && col >= self.start_col
            && col <= self.end_col
    }
}

/// A parsed `sheet` selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetSelector {
    pub workbook: String,
    pub worksheet: Option<String>,
    pub range: CellRange,
}

/// A parsed `api_command` expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ApiCommandSelector {
    pub command: String,
    pub params: serde_json::Value,
}

/// Validate and normalize a `sheet` selector coming from a request.
pub(crate) fn validate_sheet_selector(raw: &str) -> Result<String, SourceError> {
    parse_sheet_selector(raw)?;
    Ok(raw.trim().to_string())
}

/// Validate and normalize an `api_command` expression coming from a request.
pub(crate) fn validate_api_command_expression(raw: &str) -> Result<String, SourceError> {
    parse_api_command_selector(raw)?;
    Ok(raw.trim().to_string())
}

pub(crate) fn parse_sheet_selector(raw: &str) -> Result<SheetSelector, SourceError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SourceError::ExpressionEmpty);
    }
    if trimmed.chars().count() > MAX_LIVE_EXPRESSION_CHARS {
        return Err(SourceError::ExpressionTooLong);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(SourceError::InvalidSelector);
    }
    reject_inline_secret(trimmed)?;
    let without_prefix = trimmed
        .strip_prefix("sheet:")
        .or_else(|| trimmed.strip_prefix("Sheet:"))
        .unwrap_or(trimmed)
        .trim();
    let (workbook_part, reference) = without_prefix
        .rsplit_once('!')
        .ok_or(SourceError::InvalidSelector)?;
    let (workbook, worksheet) = match workbook_part.split_once('#') {
        Some((workbook, worksheet)) => (workbook.trim(), Some(worksheet.trim())),
        None => (workbook_part.trim(), None),
    };
    if workbook.is_empty() || worksheet == Some("") {
        return Err(SourceError::InvalidSelector);
    }
    let range = parse_reference(reference.trim())?;
    Ok(SheetSelector {
        workbook: workbook.to_string(),
        worksheet: worksheet.map(str::to_string),
        range,
    })
}

fn parse_reference(raw: &str) -> Result<CellRange, SourceError> {
    if raw.is_empty() {
        return Err(SourceError::InvalidSelector);
    }
    match raw.split_once(':') {
        Some((start, end)) => {
            let start = parse_reference_side(start.trim())?;
            let end = parse_reference_side(end.trim())?;
            match (start, end) {
                (ReferenceSide::Cell(row1, col1), ReferenceSide::Cell(row2, col2)) => {
                    let range = CellRange {
                        start_row: row1.min(row2),
                        start_col: col1.min(col2),
                        end_row: row1.max(row2),
                        end_col: col1.max(col2),
                    };
                    let cells = (range.end_row - range.start_row + 1) as u64
                        * (range.end_col - range.start_col + 1) as u64;
                    if cells > MAX_RANGE_CELLS {
                        return Err(SourceError::InvalidSelector);
                    }
                    Ok(range)
                }
                (ReferenceSide::Column(col1), ReferenceSide::Column(col2)) => {
                    let (start_col, end_col) = (col1.min(col2), col1.max(col2));
                    Ok(CellRange {
                        start_row: 0,
                        start_col,
                        end_row: UNBOUNDED,
                        end_col,
                    })
                }
                (ReferenceSide::Row(row1), ReferenceSide::Row(row2)) => {
                    let (start_row, end_row) = (row1.min(row2), row1.max(row2));
                    Ok(CellRange {
                        start_row,
                        start_col: 0,
                        end_row,
                        end_col: UNBOUNDED,
                    })
                }
                _ => Err(SourceError::InvalidSelector),
            }
        }
        None => match parse_reference_side(raw)? {
            ReferenceSide::Cell(row, col) => Ok(CellRange::single(row, col)),
            _ => Err(SourceError::InvalidSelector),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReferenceSide {
    Cell(u32, u32),
    Column(u32),
    Row(u32),
}

fn parse_reference_side(raw: &str) -> Result<ReferenceSide, SourceError> {
    let trimmed = raw.trim().replace('$', "");
    if trimmed.is_empty() {
        return Err(SourceError::InvalidSelector);
    }
    let letters: String = trimmed
        .chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .collect();
    let digits = &trimmed[letters.len()..];
    if letters.is_empty() {
        let row = digits
            .parse::<u32>()
            .map_err(|_| SourceError::InvalidSelector)?;
        if row == 0 {
            return Err(SourceError::InvalidSelector);
        }
        return Ok(ReferenceSide::Row(row - 1));
    }
    let col = column_index(&letters)?;
    if digits.is_empty() {
        return Ok(ReferenceSide::Column(col));
    }
    let row = digits
        .parse::<u32>()
        .map_err(|_| SourceError::InvalidSelector)?;
    if row == 0 {
        return Err(SourceError::InvalidSelector);
    }
    Ok(ReferenceSide::Cell(row - 1, col))
}

fn column_index(letters: &str) -> Result<u32, SourceError> {
    if letters.len() > 3 {
        return Err(SourceError::InvalidSelector);
    }
    let mut value: u32 = 0;
    for character in letters.chars() {
        if !character.is_ascii_alphabetic() {
            return Err(SourceError::InvalidSelector);
        }
        value = value
            .saturating_mul(26)
            .saturating_add(character.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
    }
    value.checked_sub(1).ok_or(SourceError::InvalidSelector)
}

pub(crate) fn parse_api_command_selector(raw: &str) -> Result<ApiCommandSelector, SourceError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SourceError::ExpressionEmpty);
    }
    if trimmed.chars().count() > MAX_LIVE_EXPRESSION_CHARS {
        return Err(SourceError::ExpressionTooLong);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(SourceError::InvalidSelector);
    }
    reject_inline_secret(trimmed)?;
    let (command, params) = match trimmed.split_once(char::is_whitespace) {
        Some((command, rest)) => {
            let rest = rest.trim();
            if rest.is_empty() {
                (command, serde_json::Value::Object(Default::default()))
            } else {
                let value: serde_json::Value =
                    serde_json::from_str(rest).map_err(|_| SourceError::InvalidSelector)?;
                if !value.is_object() {
                    return Err(SourceError::InvalidSelector);
                }
                (command, value)
            }
        }
        None => (trimmed, serde_json::Value::Object(Default::default())),
    };
    if !valid_command_name(command) {
        return Err(SourceError::InvalidSelector);
    }
    Ok(ApiCommandSelector {
        command: command.to_string(),
        params,
    })
}

fn valid_command_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '.' | '_' | '-' | '/' | ':' | '@')
        })
}

/// A selector must never smuggle a credential into the stored descriptor.
fn reject_inline_secret(raw: &str) -> Result<(), SourceError> {
    let lowered = raw.to_ascii_lowercase();
    if super::metric_source::INLINE_SECRET_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
    {
        return Err(SourceError::InlineSecret);
    }
    Ok(())
}

/// Read the selected cell/range out of a sheet document. The document is the
/// JSON the Sheet app persists (`{ "worksheets": [{ "name", "data": { "r,c":
/// { "value", "typed" } } }] }`), so the goals crate needs no spreadsheet
/// reader for a live value.
pub(crate) fn read_sheet_selector(
    document: &serde_json::Value,
    selector: &SheetSelector,
) -> Result<f64, SourceError> {
    let worksheets = document
        .get("worksheets")
        .and_then(serde_json::Value::as_array)
        .ok_or(SourceError::SheetUnreadable)?;
    let worksheet = match selector.worksheet.as_deref() {
        Some(name) => worksheets
            .iter()
            .find(|sheet| sheet.get("name").and_then(serde_json::Value::as_str) == Some(name))
            .ok_or(SourceError::SheetUnreadable)?,
        None => worksheets
            .iter()
            .find(|sheet| {
                !matches!(
                    sheet.get("sheet_state"),
                    Some(serde_json::Value::String(_))
                )
            })
            .or_else(|| worksheets.first())
            .ok_or(SourceError::SheetUnreadable)?,
    };
    let Some(data) = worksheet
        .get("data")
        .and_then(serde_json::Value::as_object)
    else {
        return Err(SourceError::NoRows);
    };
    let mut total = 0.0_f64;
    let mut found = false;
    for (key, cell) in data {
        let Some((row, col)) = parse_cell_key(key) else {
            continue;
        };
        if !selector.range.contains(row, col) {
            continue;
        }
        match numeric_cell(cell) {
            Some(value) => {
                total += value;
                found = true;
            }
            // A single selected cell that is not numeric is an error, not a
            // silent zero; inside a range a text header is skipped.
            None if selector.range.is_single() => return Err(SourceError::NotNumeric),
            None => {}
        }
    }
    if !found {
        return Err(if selector.range.is_single() {
            SourceError::NoRows
        } else {
            SourceError::NotNumeric
        });
    }
    if !total.is_finite() {
        return Err(SourceError::OutOfRange);
    }
    Ok(total)
}

fn parse_cell_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.trim().parse().ok()?, col.trim().parse().ok()?))
}

fn numeric_cell(cell: &serde_json::Value) -> Option<f64> {
    if let Some(typed) = cell.get("typed") {
        match typed.get("t").and_then(serde_json::Value::as_str) {
            Some("number") => {
                let value = typed.get("v").and_then(serde_json::Value::as_f64)?;
                return value.is_finite().then_some(value);
            }
            Some("bool") => {
                return typed
                    .get("v")
                    .and_then(serde_json::Value::as_bool)
                    .map(|value| if value { 1.0 } else { 0.0 })
            }
            _ => {}
        }
    }
    let raw = cell.get("value").and_then(serde_json::Value::as_str)?;
    parse_scalar_text(Some(raw)).ok()
}

/// Extract the number a catalogued command answered with.
pub(crate) fn numeric_from_json(value: &serde_json::Value) -> Result<f64, SourceError> {
    match value {
        serde_json::Value::Number(number) => number
            .as_f64()
            .filter(|value| value.is_finite())
            .ok_or(SourceError::OutOfRange),
        serde_json::Value::String(text) => parse_scalar_text(Some(text)),
        serde_json::Value::Bool(value) => Ok(if *value { 1.0 } else { 0.0 }),
        serde_json::Value::Array(items) => match items.as_slice() {
            [only] => numeric_from_json(only),
            _ => Err(SourceError::NotNumeric),
        },
        serde_json::Value::Object(map) => {
            for key in NUMERIC_KEYS {
                if let Some(Ok(value)) = map.get(*key).map(numeric_from_json) {
                    return Ok(value);
                }
            }
            if map.len() == 1 {
                if let Some(only) = map.values().next() {
                    return numeric_from_json(only);
                }
            }
            Err(SourceError::NotNumeric)
        }
        serde_json::Value::Null => Err(SourceError::NoRows),
    }
}
