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

use super::import_types::{
    ImportCheckInInput, ImportFormat, ImportKeyResultInput, ImportObjectiveInput, ParseIssue,
    ParsedDocument,
};
use super::*;

/// Parse the whole document. A structural failure (bad CSV header, invalid
/// JSON) is a request error; everything row-shaped is reported per row.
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
        ImportFormat::Csv => parse_csv(content),
        ImportFormat::Json => parse_json(content),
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

/// Header cells of the CSV document, normalized for lookup. A column may be
/// addressed by its canonical name or any documented alias.
struct Columns {
    names: Vec<String>,
}

impl Columns {
    fn new(headers: &csv::StringRecord) -> Self {
        Self {
            names: headers.iter().map(normalise_header).collect(),
        }
    }

    fn index(&self, keys: &[&str]) -> Option<usize> {
        keys.iter()
            .find_map(|key| self.names.iter().position(|name| name == key))
    }

    fn value(&self, record: &csv::StringRecord, keys: &[&str]) -> String {
        self.index(keys)
            .and_then(|index| record.get(index))
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    }

    fn opt(&self, record: &csv::StringRecord, keys: &[&str]) -> Option<String> {
        let value = self.value(record, keys);
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    }
}

fn normalise_header(raw: &str) -> String {
    raw.trim_start_matches('\u{feff}')
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-'], "_")
}

#[derive(Default)]
struct CellErrors {
    objective_row: usize,
    messages: Vec<String>,
}

impl CellErrors {
    fn new(objective_row: usize) -> Self {
        Self {
            objective_row,
            messages: Vec::new(),
        }
    }

    fn number(&mut self, value: Option<String>, column: &str) -> Option<f64> {
        let raw = value?;
        match raw.parse::<f64>() {
            Ok(number) if number.is_finite() => Some(number),
            _ => {
                self.messages
                    .push(format!("{column}: \"{raw}\" is not a number"));
                None
            }
        }
    }

    fn date(&mut self, value: Option<String>, column: &str) -> Option<NaiveDate> {
        let raw = value?;
        match NaiveDate::parse_from_str(&raw, "%Y-%m-%d") {
            Ok(date) => Some(date),
            Err(_) => {
                self.messages.push(format!(
                    "{column}: \"{raw}\" is not a date (expected YYYY-MM-DD)"
                ));
                None
            }
        }
    }
}

fn parse_csv(content: &str) -> Result<ParsedDocument, GoalsError> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(content.as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| GoalsError::Validation(format!("invalid CSV header: {error}")))?
        .clone();
    let columns = Columns::new(&headers);
    if columns.index(&["objective_title", "title", "objective"]).is_none() {
        return Err(GoalsError::Validation(
            "the CSV header must contain an objective_title column".to_string(),
        ));
    }

    let mut document = ParsedDocument::default();
    // Index into `document.objectives` of the objective the next key-result row
    // attaches to; `None` until the first objective row appears.
    let mut current: Option<usize> = None;

    for result in reader.records() {
        let record = match result {
            Ok(record) => record,
            Err(error) => {
                let row = error
                    .position()
                    .map(|position| position.line() as usize)
                    .unwrap_or(1);
                document.issues.push(ParseIssue {
                    row: row.max(1),
                    message: format!("malformed CSV row: {error}"),
                });
                document.objectives.push(ImportObjectiveInput {
                    row: Some(row.max(1)),
                    ..Default::default()
                });
                current = Some(document.objectives.len() - 1);
                continue;
            }
        };
        let line = record
            .position()
            .map(|position| position.line() as usize)
            .unwrap_or(1)
            .max(1);
        let title = columns.value(&record, &["objective_title", "title", "objective"]);

        if !title.is_empty() {
            let mut errors = CellErrors::new(line);
            let period = columns.value(&record, &["period", "objective_period"]);
            let objective = ImportObjectiveInput {
                external_id: columns.opt(
                    &record,
                    &["objective_external_id", "objective_externalid", "external_id"],
                ),
                title,
                description: columns.opt(&record, &["objective_description", "description"]),
                period,
                owner: columns.opt(&record, &["owner", "owner_email"]),
                parent: columns.opt(
                    &record,
                    &["parent", "parent_external_id", "objective_parent"],
                ),
                status: columns.opt(&record, &["status", "objective_status"]),
                visibility: columns.opt(&record, &["visibility"]),
                weight: errors.number(
                    columns.opt(&record, &["objective_weight"]),
                    "objective_weight",
                ),
                key_results: Vec::new(),
                row: Some(line),
            };
            document.objectives.push(objective);
            current = Some(document.objectives.len() - 1);
            push_cell_errors(&mut document, errors);
        }

        let key_result_title =
            columns.value(&record, &["key_result_title", "kr_title", "key_result"]);
        if key_result_title.is_empty() {
            continue;
        }

        let owner_index = match current {
            Some(index) => index,
            None => {
                // A key-result row with no objective above it: report the row
                // and keep a slot so later rows of the same block attach here.
                document.issues.push(ParseIssue {
                    row: line,
                    message: "key result row has no objective: set objective_title on its first row"
                        .to_string(),
                });
                document.objectives.push(ImportObjectiveInput {
                    row: Some(line),
                    ..Default::default()
                });
                current = Some(document.objectives.len() - 1);
                continue;
            }
        };
        let objective_row = document.objectives[owner_index]
            .row
            .unwrap_or(line)
            .max(1);
        let mut errors = CellErrors::new(objective_row);
        let mut key_result = ImportKeyResultInput {
            external_id: columns.opt(
                &record,
                &["key_result_external_id", "key_result_externalid", "kr_external_id"],
            ),
            title: key_result_title,
            description: columns.opt(&record, &["key_result_description", "kr_description"]),
            metric_type: columns.opt(&record, &["metric_type", "metric"]),
            start_value: errors.number(columns.opt(&record, &["start_value"]), "start_value"),
            target_value: errors.number(columns.opt(&record, &["target_value"]), "target_value"),
            current_value: errors.number(columns.opt(&record, &["current_value"]), "current_value"),
            unit: columns.opt(&record, &["unit"]),
            weight: errors.number(columns.opt(&record, &["key_result_weight", "kr_weight"]), "key_result_weight"),
            due_date: errors.date(columns.opt(&record, &["due_date"]), "due_date"),
            check_in: None,
            row: Some(objective_row),
        };
        let check_in_value = errors.number(
            columns.opt(&record, &["check_in_value", "checkin_value"]),
            "check_in_value",
        );
        if let Some(new_value) = check_in_value {
            key_result.check_in = Some(ImportCheckInInput {
                new_value: Some(new_value),
                note: columns.opt(&record, &["check_in_note", "checkin_note"]),
                confidence: columns.opt(&record, &["check_in_confidence", "checkin_confidence"]),
                blockers: columns.opt(&record, &["check_in_blockers", "checkin_blockers"]),
            });
        }
        document.objectives[owner_index].key_results.push(key_result);
        push_cell_errors(&mut document, errors);
    }

    Ok(document)
}

fn push_cell_errors(document: &mut ParsedDocument, errors: CellErrors) {
    for message in errors.messages {
        document.issues.push(ParseIssue {
            row: errors.objective_row,
            message,
        });
    }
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
        return Err(format!("period \"{trimmed}\" must include a four-digit year"));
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
pub(crate) fn objective_source_key(
    external_id: Option<&str>,
    title: &str,
    period: &str,
) -> String {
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
