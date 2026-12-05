//! CSV parsing for the goals import (#3214, extended by #3255).
//!
//! Split from `import_parse.rs` so both files stay below the 450-line limit.
//! The parser is forgiving about the *document* and strict about the *values*:
//! a bad header fails the request (HTTP 400), while a malformed cell becomes a
//! [`ParseIssue`] attached to its objective row.
//!
//! The flat export CSV (#3255) marks every row with a `type` column; the parser
//! honours it so re-importing an export cannot duplicate objectives.

use super::import_types::{
    ImportCheckInInput, ImportKeyResultInput, ImportObjectiveInput, ParseIssue, ParsedDocument,
};
use super::*;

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

pub(crate) fn parse_csv(content: &str) -> Result<ParsedDocument, GoalsError> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(content.as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| GoalsError::Validation(format!("invalid CSV header: {error}")))?
        .clone();
    let columns = Columns::new(&headers);
    if columns
        .index(&["objective_title", "title", "objective"])
        .is_none()
    {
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
        // #3255 — the flat export CSV marks every row with a `type`. History
        // and alignment rows carry no importable data here, and a key-result
        // row repeats its objective columns; honour the marker so importing
        // that file cannot create duplicate objectives.
        let row_type = columns
            .opt(&record, &["type"])
            .map(|raw| raw.to_ascii_lowercase());
        if matches!(row_type.as_deref(), Some("check_in") | Some("alignment")) {
            continue;
        }
        let title = columns.value(&record, &["objective_title", "title", "objective"]);

        if !title.is_empty() && row_type.as_deref() != Some("key_result") {
            let mut errors = CellErrors::new(line);
            let period = columns.value(&record, &["period", "objective_period"]);
            let objective = ImportObjectiveInput {
                external_id: columns.opt(
                    &record,
                    &[
                        "objective_external_id",
                        "objective_externalid",
                        "external_id",
                    ],
                ),
                title,
                description: columns.opt(&record, &["objective_description", "description"]),
                period,
                owner: columns.opt(&record, &["owner", "owner_email"]),
                parent: columns.opt(
                    &record,
                    &[
                        "parent",
                        "parent_id",
                        "parent_external_id",
                        "objective_parent",
                    ],
                ),
                status: columns.opt(&record, &["status", "objective_status"]),
                visibility: columns.opt(&record, &["visibility"]),
                weight: errors.number(
                    columns.opt(&record, &["objective_weight"]),
                    "objective_weight",
                ),
                period_start: errors.date(columns.opt(&record, &["period_start"]), "period_start"),
                period_end: errors.date(columns.opt(&record, &["period_end"]), "period_end"),
                score_override: errors
                    .number(columns.opt(&record, &["score_override"]), "score_override"),
                status_override: columns.opt(&record, &["status_override"]),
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
                    message:
                        "key result row has no objective: set objective_title on its first row"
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
        let objective_row = document.objectives[owner_index].row.unwrap_or(line).max(1);
        let mut errors = CellErrors::new(objective_row);
        let mut key_result = ImportKeyResultInput {
            external_id: columns.opt(
                &record,
                &[
                    "key_result_external_id",
                    "key_result_externalid",
                    "kr_external_id",
                ],
            ),
            title: key_result_title,
            description: columns.opt(&record, &["key_result_description", "kr_description"]),
            metric_type: columns.opt(&record, &["metric_type", "metric"]),
            start_value: errors.number(columns.opt(&record, &["start_value"]), "start_value"),
            target_value: errors.number(columns.opt(&record, &["target_value"]), "target_value"),
            current_value: errors.number(columns.opt(&record, &["current_value"]), "current_value"),
            unit: columns.opt(&record, &["unit"]),
            weight: errors.number(
                columns.opt(&record, &["key_result_weight", "kr_weight"]),
                "key_result_weight",
            ),
            due_date: errors.date(columns.opt(&record, &["due_date"]), "due_date"),
            // The export CSV repeats the objective `status` on child rows, so
            // only the key-result-specific column feeds the key result.
            status: columns.opt(&record, &["key_result_status", "kr_status"]),
            scoring_type: columns.opt(&record, &["scoring_type"]),
            check_in: None,
            check_ins: Vec::new(),
            row: Some(objective_row),
        };
        let check_in_value = errors.number(
            columns.opt(&record, &["check_in_value", "checkin_value"]),
            "check_in_value",
        );
        if let Some(new_value) = check_in_value {
            key_result.check_in = Some(ImportCheckInInput {
                new_value: Some(new_value),
                previous_value: errors.number(
                    columns.opt(&record, &["check_in_previous_value"]),
                    "check_in_previous_value",
                ),
                note: columns.opt(&record, &["check_in_note", "checkin_note"]),
                confidence: columns.opt(&record, &["check_in_confidence", "checkin_confidence"]),
                blockers: columns.opt(&record, &["check_in_blockers", "checkin_blockers"]),
                source: columns.opt(&record, &["check_in_source"]),
                created_at: None,
            });
        }
        document.objectives[owner_index]
            .key_results
            .push(key_result);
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
