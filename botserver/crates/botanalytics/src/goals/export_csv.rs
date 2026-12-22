//! Flat CSV rendering of a goals export (#3255).
//!
//! **Chosen shape: one CSV file with a `type` column.** A zip of one file per
//! entity was rejected because a spreadsheet user cannot open it without
//! unzipping, and the export is small enough that repetition costs nothing.
//!
//! Each row is one record; the `type` column says which:
//!
//! | `type`      | carries                                                        |
//! |-------------|----------------------------------------------------------------|
//! | `objective` | the objective columns and its effective score                  |
//! | `key_result`| the objective columns repeated, then the key-result columns    |
//! | `check_in`  | the objective + key-result columns repeated, then the history  |
//! | `alignment` | `objective_id`/`objective_external_id` → `parent_id`            |
//!
//! The objective columns are repeated on child rows so every line can be
//! filtered and read on its own (no join needed). Values are plain text: dates
//! are `YYYY-MM-DD`, timestamps RFC 3339, numbers unformatted decimals.
//!
//! **CSV is the review format, not the round-trip format.** The #3214 importer
//! reads objective + key-result rows from this file, but a CSV cell cannot
//! carry the check-in history or the grading overrides. Export JSON for a
//! lossless round trip; the `X-Goals-Export-Shape` response header states which
//! document was produced.

use super::export_types::{
    ExportAlignmentEdge, ExportedCheckIn, ExportedKeyResult, ExportedObjective, GoalsExport,
};
use super::*;

/// Header of the flat file. Fixed order: a client may address columns by name
/// or by position.
pub(crate) const CSV_COLUMNS: [&str; 42] = [
    "type",
    "objective_id",
    "objective_external_id",
    "objective_title",
    "objective_description",
    "period",
    "period_start",
    "period_end",
    "owner",
    "parent_id",
    "status",
    "visibility",
    "objective_weight",
    "progress",
    "objective_score",
    "score_source",
    "effective_status",
    "status_source",
    "pace",
    "grade",
    "archived_at",
    "key_result_id",
    "key_result_external_id",
    "key_result_title",
    "key_result_description",
    "metric_type",
    "start_value",
    "target_value",
    "current_value",
    "unit",
    "key_result_weight",
    "key_result_status",
    "key_result_score",
    "scoring_type",
    "due_date",
    "check_in_id",
    "check_in_previous_value",
    "check_in_new_value",
    "check_in_note",
    "check_in_confidence",
    "check_in_blockers",
    "check_in_at",
];

type Cells = Vec<(&'static str, String)>;

fn number(value: Option<f64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_string()
}

/// Lay the named cells onto the fixed header order, so a row can never shift a
/// column and every row has the same width.
fn row(cells: Cells) -> Vec<String> {
    let mut values = vec![String::new(); CSV_COLUMNS.len()];
    for (name, value) in cells {
        if let Some(index) = CSV_COLUMNS.iter().position(|column| *column == name) {
            values[index] = match name {
                "objective_weight" | "progress" | "objective_score" | "pace"
                | "start_value" | "target_value" | "current_value" | "key_result_weight"
                | "key_result_score" | "check_in_previous_value" | "check_in_new_value" => value,
                _ => botsecurity_core::csv::spreadsheet_text(&value).into_owned(),
            };
        }
    }
    values
}

fn objective_cells(objective: &ExportedObjective) -> Cells {
    vec![
        ("type", "objective".to_string()),
        ("objective_id", objective.id.to_string()),
        ("objective_external_id", objective.external_id.clone()),
        ("objective_title", objective.title.clone()),
        (
            "objective_description",
            text(objective.description.as_deref()),
        ),
        ("period", objective.period.clone()),
        (
            "period_start",
            objective
                .period_start
                .map(|date| date.to_string())
                .unwrap_or_default(),
        ),
        (
            "period_end",
            objective
                .period_end
                .map(|date| date.to_string())
                .unwrap_or_default(),
        ),
        ("owner", text(objective.owner.as_deref())),
        ("parent_id", objective.parent.clone().unwrap_or_default()),
        ("status", objective.status.clone()),
        ("visibility", objective.visibility.clone()),
        ("objective_weight", objective.weight.to_string()),
        ("progress", objective.progress.to_string()),
        ("objective_score", objective.score.to_string()),
        ("score_source", objective.score_source.clone()),
        ("effective_status", objective.effective_status.clone()),
        ("status_source", objective.status_source.clone()),
        ("pace", number(objective.pace.map(f64::from))),
        ("grade", number(objective.grade.map(f64::from))),
        (
            "archived_at",
            objective
                .archived_at
                .map(|at| at.to_rfc3339())
                .unwrap_or_default(),
        ),
    ]
}

fn key_result_cells(objective: &ExportedObjective, key_result: &ExportedKeyResult) -> Cells {
    let mut cells = objective_cells(objective);
    cells.retain(|(name, _)| *name != "type");
    cells.extend([
        ("type", "key_result".to_string()),
        ("key_result_id", key_result.id.to_string()),
        ("key_result_external_id", key_result.external_id.clone()),
        ("key_result_title", key_result.title.clone()),
        (
            "key_result_description",
            text(key_result.description.as_deref()),
        ),
        ("metric_type", key_result.metric_type.clone()),
        ("start_value", key_result.start_value.to_string()),
        ("target_value", key_result.target_value.to_string()),
        ("current_value", key_result.current_value.to_string()),
        ("unit", text(key_result.unit.as_deref())),
        ("key_result_weight", key_result.weight.to_string()),
        ("key_result_status", key_result.status.clone()),
        ("key_result_score", key_result.score.to_string()),
        ("scoring_type", key_result.scoring_type.clone()),
        (
            "due_date",
            key_result
                .due_date
                .map(|date| date.to_string())
                .unwrap_or_default(),
        ),
    ]);
    cells
}

fn check_in_cells(
    objective: &ExportedObjective,
    key_result: &ExportedKeyResult,
    check_in: &ExportedCheckIn,
) -> Cells {
    let mut cells = key_result_cells(objective, key_result);
    cells.retain(|(name, _)| *name != "type");
    cells.extend([
        ("type", "check_in".to_string()),
        ("check_in_id", check_in.id.to_string()),
        ("check_in_previous_value", number(check_in.previous_value)),
        ("check_in_new_value", check_in.new_value.to_string()),
        ("check_in_note", text(check_in.note.as_deref())),
        ("check_in_confidence", text(check_in.confidence.as_deref())),
        ("check_in_blockers", text(check_in.blockers.as_deref())),
        ("check_in_at", check_in.created_at.to_rfc3339()),
    ]);
    cells
}

fn alignment_cells(edge: &ExportAlignmentEdge, export: &GoalsExport) -> Cells {
    let objective = export
        .objectives
        .iter()
        .find(|objective| objective.id == edge.objective_id);
    vec![
        ("type", "alignment".to_string()),
        ("objective_id", edge.objective_id.to_string()),
        (
            "objective_external_id",
            objective
                .map(|objective| objective.external_id.clone())
                .unwrap_or_default(),
        ),
        (
            "objective_title",
            objective
                .map(|objective| objective.title.clone())
                .unwrap_or_default(),
        ),
        ("parent_id", edge.parent_id.to_string()),
    ]
}

fn csv_error(error: csv::Error) -> GoalsError {
    GoalsError::Database(format!("csv export failed: {error}"))
}

/// Render the whole document as the flat CSV described above.
pub(crate) fn render_csv(export: &GoalsExport) -> Result<String, GoalsError> {
    let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
    writer.write_record(CSV_COLUMNS).map_err(csv_error)?;
    for objective in &export.objectives {
        writer
            .write_record(row(objective_cells(objective)))
            .map_err(csv_error)?;
        for key_result in &objective.key_results {
            writer
                .write_record(row(key_result_cells(objective, key_result)))
                .map_err(csv_error)?;
            for check_in in &key_result.check_ins {
                writer
                    .write_record(row(check_in_cells(objective, key_result, check_in)))
                    .map_err(csv_error)?;
            }
        }
    }
    for edge in &export.alignment {
        writer
            .write_record(row(alignment_cells(edge, export)))
            .map_err(csv_error)?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| GoalsError::Database(format!("csv export failed: {error}")))?;
    String::from_utf8(bytes)
        .map_err(|error| GoalsError::Validation(format!("csv export is not UTF-8: {error}")))
}
