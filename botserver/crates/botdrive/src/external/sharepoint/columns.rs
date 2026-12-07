//! Column mapping for SharePoint lists (#3144).
//!
//! A CSV header has no relationship to a SharePoint internal name, so every
//! import states the mapping and every export can offer one. The rules live
//! here, once, because three callers depend on them: the route that must answer
//! a typed `422 invalid_mapping` before creating a job, the runner that must
//! reject a bad row without writing half of it, and the fingerprint that makes a
//! re-import idempotent.
//!
//! Nothing here performs I/O. Lists, values and failures are plain data.

use super::csv_io::MAX_CELL_CHARS;
use super::types::{ColumnInfo, ColumnKind, ColumnMapping, MappingError, MappingReason};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// Mappings one job may carry.
pub const MAX_MAPPING_COLUMNS: usize = 200;

/// Validate a caller-supplied mapping against the list's live columns.
///
/// Returns the mapping with each target rewritten to the column's exact
/// internal name (SharePoint is case-sensitive on write), or every problem
/// found — the caller answers all of them at once so the operator fixes the
/// mapping in one pass.
pub fn validate_mapping(
    columns: &[ColumnInfo],
    mappings: &[ColumnMapping],
) -> Result<Vec<ColumnMapping>, Vec<MappingError>> {
    if mappings.len() > MAX_MAPPING_COLUMNS {
        return Err(vec![MappingError::new(
            "mapping",
            MappingReason::TooManyColumns,
        )]);
    }
    let mut errors = Vec::new();
    let mut seen_sources: Vec<String> = Vec::new();
    let mut seen_targets: Vec<String> = Vec::new();
    let mut resolved = Vec::new();

    for mapping in mappings {
        let source = mapping.source.trim();
        if source.is_empty() {
            errors.push(MappingError::new("mapping", MappingReason::UnknownColumn));
            continue;
        }
        if seen_sources
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(source))
        {
            errors.push(MappingError::new(source, MappingReason::DuplicateSource));
            continue;
        }
        seen_sources.push(source.to_string());

        let target = mapping.target.trim();
        let Some(column) = columns
            .iter()
            .find(|column| column.internal_name.eq_ignore_ascii_case(target))
        else {
            errors.push(MappingError::new(target, MappingReason::UnknownColumn));
            continue;
        };
        if seen_targets
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(&column.internal_name))
        {
            errors.push(MappingError::new(
                &column.internal_name,
                MappingReason::DuplicateTarget,
            ));
            continue;
        }
        seen_targets.push(column.internal_name.clone());
        if column.read_only || column.kind == ColumnKind::Calculated {
            errors.push(MappingError::new(
                &column.internal_name,
                MappingReason::ReadOnlyColumn,
            ));
            continue;
        }
        if !column.kind.supports_write() {
            errors.push(MappingError::new(
                &column.internal_name,
                MappingReason::UnsupportedType,
            ));
            continue;
        }
        resolved.push(ColumnMapping {
            source: source.to_string(),
            target: column.internal_name.clone(),
            key: mapping.key,
        });
    }

    for column in columns {
        if column.required
            && !column.read_only
            && column.kind.supports_write()
            && !seen_targets
                .iter()
                .any(|seen| seen.eq_ignore_ascii_case(&column.internal_name))
        {
            errors.push(MappingError::new(
                &column.internal_name,
                MappingReason::RequiredMissing,
            ));
        }
    }
    if errors.is_empty() {
        Ok(resolved)
    } else {
        Err(errors)
    }
}

/// Validate a mapping **selection** for a read (list → CSV). Nothing is
/// written, so required/read-only rules do not apply; only that every target
/// names a real column. The return value carries canonical internal names.
pub fn validate_selection(
    columns: &[ColumnInfo],
    mappings: &[ColumnMapping],
) -> Result<Vec<ColumnMapping>, Vec<MappingError>> {
    if mappings.len() > MAX_MAPPING_COLUMNS {
        return Err(vec![MappingError::new(
            "mapping",
            MappingReason::TooManyColumns,
        )]);
    }
    let mut errors = Vec::new();
    let mut seen_sources: Vec<String> = Vec::new();
    let mut seen_targets: Vec<String> = Vec::new();
    let mut resolved = Vec::new();
    for mapping in mappings {
        let source = mapping.source.trim();
        if source.is_empty() {
            errors.push(MappingError::new("mapping", MappingReason::UnknownColumn));
            continue;
        }
        if seen_sources
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(source))
        {
            errors.push(MappingError::new(source, MappingReason::DuplicateSource));
            continue;
        }
        seen_sources.push(source.to_string());
        let Some(column) = columns.iter().find(|column| {
            column
                .internal_name
                .eq_ignore_ascii_case(mapping.target.trim())
        }) else {
            errors.push(MappingError::new(
                mapping.target.trim(),
                MappingReason::UnknownColumn,
            ));
            continue;
        };
        if seen_targets
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(&column.internal_name))
        {
            errors.push(MappingError::new(
                &column.internal_name,
                MappingReason::DuplicateTarget,
            ));
            continue;
        }
        seen_targets.push(column.internal_name.clone());
        resolved.push(ColumnMapping {
            source: source.to_string(),
            target: column.internal_name.clone(),
            key: mapping.key,
        });
    }
    if errors.is_empty() {
        Ok(resolved)
    } else {
        Err(errors)
    }
}

/// Map CSV headers onto columns by internal or display name. Used when the
/// caller sends no explicit mapping: a header that names nothing is ignored,
/// because a CSV may carry columns this list does not have.
pub fn auto_mapping(headers: &[String], columns: &[ColumnInfo]) -> Vec<ColumnMapping> {
    let mut mappings = Vec::new();
    for header in headers {
        let header = header.trim();
        if header.is_empty() {
            continue;
        }
        let found = columns.iter().find(|column| {
            column.internal_name.eq_ignore_ascii_case(header)
                || column.display_name.eq_ignore_ascii_case(header)
        });
        if let Some(column) = found.filter(|column| {
            !column.read_only
                && column.kind != ColumnKind::Calculated
                && column.kind.supports_write()
        }) {
            mappings.push(ColumnMapping {
                source: header.to_string(),
                target: column.internal_name.clone(),
                key: false,
            });
        }
        if mappings.len() >= MAX_MAPPING_COLUMNS {
            break;
        }
    }
    mappings
}

/// Convert one CSV cell to the value Graph accepts for this column type.
/// `Ok(None)` means "leave the column alone" for an empty optional value.
pub fn convert_value(column: &ColumnInfo, raw: &str) -> Result<Option<Value>, MappingError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return if column.required {
            Err(MappingError::new(
                &column.internal_name,
                MappingReason::RequiredValue,
            ))
        } else {
            Ok(None)
        };
    }
    let field = column.internal_name.as_str();
    match column.kind {
        ColumnKind::Text => {
            if raw.chars().count() > MAX_CELL_CHARS {
                Err(MappingError::new(field, MappingReason::ValueTooLong))
            } else {
                Ok(Some(Value::String(raw.to_string())))
            }
        }
        ColumnKind::Number => match parse_number(raw) {
            Some(number) => serde_json::Number::from_f64(number)
                .map(Value::Number)
                .map(Some)
                .ok_or_else(|| MappingError::new(field, MappingReason::InvalidNumber)),
            None => Err(MappingError::new(field, MappingReason::InvalidNumber)),
        },
        ColumnKind::Date => match normalize_date(raw) {
            Some(value) => Ok(Some(Value::String(value))),
            None => Err(MappingError::new(field, MappingReason::InvalidDate)),
        },
        ColumnKind::Boolean => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(Some(Value::Bool(true))),
            "false" | "0" | "no" => Ok(Some(Value::Bool(false))),
            _ => Err(MappingError::new(field, MappingReason::InvalidBoolean)),
        },
        ColumnKind::Choice => {
            if column.choices.is_empty() {
                return Ok(Some(Value::String(raw.to_string())));
            }
            match column
                .choices
                .iter()
                .find(|choice| choice.eq_ignore_ascii_case(raw))
            {
                Some(choice) => Ok(Some(Value::String(choice.clone()))),
                None => Err(MappingError::new(field, MappingReason::InvalidChoice)),
            }
        }
        ColumnKind::Hyperlink => Ok(Some(json!({ "Url": raw, "Description": raw }))),
        ColumnKind::Person
        | ColumnKind::Lookup
        | ColumnKind::Calculated
        | ColumnKind::Term
        | ColumnKind::Unknown => Err(MappingError::new(field, MappingReason::UnsupportedType)),
    }
}

/// Accept a plain decimal, or an English thousands grouping (`1,234.5`). A
/// comma followed by anything but exactly three digits stays a decimal comma and
/// is refused instead of being silently multiplied by ten.
fn parse_number(raw: &str) -> Option<f64> {
    if let Ok(number) = raw.parse::<f64>() {
        return Some(number);
    }
    let (integer, fraction) = match raw.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (raw, None),
    };
    if let Some(fraction) = fraction {
        if fraction.is_empty() || !fraction.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    let groups: Vec<&str> = integer.split(',').collect();
    if groups.len() > 1
        && !groups[0].is_empty()
        && groups[0].len() <= 3
        && groups[0].chars().all(|c| c.is_ascii_digit())
        && groups[1..]
            .iter()
            .all(|group| group.len() == 3 && group.chars().all(|c| c.is_ascii_digit()))
    {
        let mut joined = groups.join("");
        if let Some(fraction) = fraction {
            joined.push('.');
            joined.push_str(fraction);
        }
        return joined.parse::<f64>().ok();
    }
    None
}

/// Accept the ISO shapes a spreadsheet produces. Ambiguous local formats are
/// refused: guessing between `03/04/2026` and `04/03/2026` would silently shift
/// a business record by a month.
fn normalize_date(raw: &str) -> Option<String> {
    if let Ok(at) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(at.with_timezone(&chrono::Utc).to_rfc3339());
    }
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return Some(naive.and_utc().to_rfc3339());
        }
        if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, format) {
            return Some(date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc3339());
        }
    }
    None
}

/// Build the Graph `fields` object for one CSV row. Every problem is collected,
/// so a row is either written whole or reported with all of its errors.
pub fn build_fields(
    columns: &[ColumnInfo],
    mappings: &[ColumnMapping],
    headers: &[String],
    row: &[String],
) -> Result<Map<String, Value>, Vec<MappingError>> {
    let mut fields = Map::new();
    let mut errors = Vec::new();
    for mapping in mappings {
        let Some(column) = columns
            .iter()
            .find(|column| column.internal_name.eq_ignore_ascii_case(&mapping.target))
        else {
            errors.push(MappingError::new(
                &mapping.target,
                MappingReason::UnknownColumn,
            ));
            continue;
        };
        let Some(index) = headers
            .iter()
            .position(|header| header.eq_ignore_ascii_case(&mapping.source))
        else {
            errors.push(MappingError::new(
                &mapping.source,
                MappingReason::UnknownColumn,
            ));
            continue;
        };
        let raw = row.get(index).map(String::as_str).unwrap_or("");
        match convert_value(column, raw) {
            Ok(Some(value)) => {
                fields.insert(column.internal_name.clone(), value);
            }
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(fields)
    } else {
        Err(errors)
    }
}

/// Deterministic row identity for the idempotency ledger.
///
/// The key columns are hashed, not the whole row: correcting a description must
/// not turn one record into two. When no mapping is marked as a key, every
/// mapped value takes part, which is the conservative default.
pub fn row_fingerprint(mappings: &[ColumnMapping], headers: &[String], row: &[String]) -> String {
    let has_key = mappings.iter().any(|mapping| mapping.key);
    let mut selected: Vec<&ColumnMapping> = mappings
        .iter()
        .filter(|mapping| !has_key || mapping.key)
        .collect();
    selected.sort_by(|a, b| {
        a.target
            .to_lowercase()
            .cmp(&b.target.to_lowercase())
            .then_with(|| a.source.cmp(&b.source))
    });
    let mut hasher = Sha256::new();
    for mapping in selected {
        let index = headers
            .iter()
            .position(|header| header.eq_ignore_ascii_case(&mapping.source));
        let value = index
            .and_then(|index| row.get(index))
            .map(|cell| cell.trim())
            .unwrap_or("");
        hasher.update(mapping.target.to_lowercase().as_bytes());
        hasher.update([0x1f]);
        hasher.update(value.as_bytes());
        hasher.update([0x1e]);
    }
    format!("sha256:{}", hex::encode(hasher.finalize()))
}

/// JSON body fragment for a typed mapping failure. Field and code only — never
/// a cell value.
pub fn errors_json(errors: &[MappingError]) -> Value {
    Value::Array(
        errors
            .iter()
            .map(|error| json!({ "field": error.field, "code": error.reason.code() }))
            .collect(),
    )
}
