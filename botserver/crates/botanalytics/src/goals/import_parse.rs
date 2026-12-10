//! CSV/JSON parsing for the goals import (#3214).
//!
//! The parser is deliberately forgiving about the *document* and strict about
//! the *values*: a bad header or invalid JSON fails the request (HTTP 400),
//! while a malformed cell becomes a [`ParseIssue`] attached to its objective
//! row, so one bad line never hides the rest of a quarterly plan.
//!
//! Periods are normalized to the canonical `q2-2026` spelling from #2032 —
//! `Q2 2026`, `2026-q2`, `Q2/2026` and `q2_2026` all land on the same key, so
//! a re-import can never create a duplicate because of whitespace.

use super::import_parse_csv::parse_csv;
use super::import_parse_sheet::parse_sheet;
use super::import_types::{ImportFormat, ImportObjectiveInput, ParseIssue, ParsedDocument};
use super::*;

/// Parse a text document. A structural failure (bad CSV header, invalid JSON)
/// is a request error; everything row-shaped is reported per row.
///
/// A `Sheet` format received as text is a CSV exported from a sheet, so it
/// takes the same path as `Csv`.
pub(crate) fn parse_document(
    format: ImportFormat,
    content: &str,
) -> Result<ParsedDocument, GoalsError> {
    if content.trim().is_empty() {
        return Err(GoalsError::Validation(
            "the import document is empty".to_string(),
        ));
    }
    match format {
        ImportFormat::Csv | ImportFormat::Sheet => parse_csv(content),
        ImportFormat::Json => parse_json(content),
    }
}

/// Parse the raw request body. Binary workbook signatures are decoded as a
/// sheet; anything else is UTF-8 text.
pub(crate) fn parse_document_bytes(
    format: ImportFormat,
    content: &[u8],
    worksheet: Option<&str>,
) -> Result<ParsedDocument, GoalsError> {
    let format = if format == ImportFormat::Sheet {
        format
    } else {
        ImportFormat::from_magic(content).unwrap_or(format)
    };
    match format {
        ImportFormat::Sheet => parse_sheet(content, worksheet),
        ImportFormat::Csv | ImportFormat::Json => {
            let text = std::str::from_utf8(content).map_err(|_| {
                GoalsError::Validation("the import document must be UTF-8 text".to_string())
            })?;
            parse_document(format, text)
        }
    }
}

fn parse_json(content: &str) -> Result<ParsedDocument, GoalsError> {
    let value: serde_json::Value = serde_json::from_str(content)
        .map_err(|error| GoalsError::Validation(format!("invalid JSON document: {error}")))?;
    let entries = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(map) => match map.get("objectives") {
            Some(serde_json::Value::Array(items)) => items.clone(),
            Some(_) => {
                return Err(GoalsError::Validation(
                    "\"objectives\" must be an array of objectives".to_string(),
                ))
            }
            None => vec![serde_json::Value::Object(map)],
        },
        _ => {
            return Err(GoalsError::Validation(
                "the JSON body must be an array of objectives or an object with an \"objectives\" array"
                    .to_string(),
            ))
        }
    };

    let mut document = ParsedDocument::default();
    for (index, entry) in entries.into_iter().enumerate() {
        let row = index + 1;
        match serde_json::from_value::<ImportObjectiveInput>(entry) {
            Ok(mut objective) => {
                objective.row = Some(row);
                for key_result in &mut objective.key_results {
                    key_result.row = Some(row);
                }
                document.objectives.push(objective);
            }
            Err(error) => {
                document.issues.push(ParseIssue {
                    row,
                    message: format!("invalid objective: {error}"),
                });
                // The row still needs a slot so the issue is reported once,
                // instead of being silently dropped by the planner.
                document.objectives.push(ImportObjectiveInput {
                    row: Some(row),
                    ..Default::default()
                });
            }
        }
    }
    Ok(document)
}

/// Canonical `q2-2026` form (#2032). Accepts the unit and the year in either
/// order and any of the usual separators; a missing year is an error, because
/// a bare `Q2` cannot be compared with the canonical form.
pub(crate) fn normalise_period(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("period is required (for example q2-2026)".to_string());
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    for character in trimmed.chars() {
        match character.to_ascii_lowercase() {
            ' ' | '/' | '_' | '.' => {
                if !cleaned.ends_with('-') {
                    cleaned.push('-');
                }
            }
            other => cleaned.push(other),
        }
    }
    let parts: Vec<&str> = cleaned.split('-').filter(|part| !part.is_empty()).collect();
    let (unit, year) = match parts.as_slice() {
        [first, second] if is_period_unit(first) => (*first, *second),
        [first, second] if is_period_unit(second) => (*second, *first),
        _ => {
            return Err(format!(
            "period \"{trimmed}\" is not in the q2-2026 form (quarter, half or year plus a year)"
        ))
        }
    };
    if year.len() != 4 || !year.chars().all(|character| character.is_ascii_digit()) {
        return Err(format!(
            "period \"{trimmed}\" must include a four-digit year"
        ));
    }
    let unit = if unit == "year" || unit == "yearly" {
        "annual"
    } else {
        unit
    };
    Ok(format!("{unit}-{year}"))
}

fn is_period_unit(value: &str) -> bool {
    matches!(
        value,
        "q1" | "q2" | "q3" | "q4" | "h1" | "h2" | "annual" | "year" | "yearly"
    )
}

/// First and last day of a canonical period, used to fill `period_start` and
/// `period_end` so an imported objective renders on the timeline like a
/// hand-created one.
pub(crate) fn period_bounds(period: &str) -> Option<(NaiveDate, NaiveDate)> {
    let (unit, year) = period.split_once('-')?;
    let year: i32 = year.parse().ok()?;
    let (start_month, end_month, end_day) = match unit {
        "q1" => (1, 3, 31),
        "q2" => (4, 6, 30),
        "q3" => (7, 9, 30),
        "q4" => (10, 12, 31),
        "h1" => (1, 6, 30),
        "h2" => (7, 12, 31),
        "annual" => (1, 12, 31),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(year, start_month, 1)
        .zip(NaiveDate::from_ymd_opt(year, end_month, end_day))
}

/// Case- and whitespace-insensitive form used for every source key.
pub(crate) fn normalise_key_text(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Idempotency key of one objective row: the explicit `external_id` when the
/// document has one, otherwise the normalized title plus canonical period.
pub(crate) fn objective_source_key(external_id: Option<&str>, title: &str, period: &str) -> String {
    match external_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(external_id) => format!("ext:{}", normalise_key_text(external_id)),
        None => format!(
            "content:{}|{}",
            normalise_key_text(title),
            normalise_key_text(period)
        ),
    }
}

/// Idempotency key of one key result inside its objective.
pub(crate) fn key_result_source_key(external_id: Option<&str>, title: &str) -> String {
    match external_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(external_id) => format!("ext:{}", normalise_key_text(external_id)),
        None => format!("content:{}", normalise_key_text(title)),
    }
}
