//! Values exchanged between the goals import planner and its database writer
//! (#3214): the snapshot of what already exists, the resolved rows the import
//! intends to store, and the field-level diff used to report `unchanged`.
//!
//! Pure: no connection and no clock, so the equality rules that make a second
//! import a no-op are testable offline.

use super::*;

/// One key result already stored for a matched objective.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeyResultMatch {
    pub id: Uuid,
    /// Learned from the previous import's activity row, not from a column:
    /// the goals tables have no `external_id` (#1497 reserves schema changes
    /// for a migration, and the import does not need one).
    pub external_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub metric_type: String,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: Option<String>,
    pub weight: f64,
    pub due_date: Option<NaiveDate>,
    pub status: String,
    pub scoring_type: String,
    /// Check-ins already stored for this key result (#3255). History import
    /// dedupes on this snapshot, so a second import writes no duplicates.
    pub check_ins: Vec<CheckInMatch>,
}

/// Stored identity of one check-in, enough to recognise a re-imported row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckInMatch {
    pub new_value: f64,
    pub created_at: DateTime<Utc>,
}

/// One objective and its key results as they exist before the import runs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ObjectiveMatch {
    pub id: Uuid,
    pub external_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub owner_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub visibility: String,
    pub weight: f64,
    /// Manual score/status override already stored (#3255), so a re-import of
    /// the same export plans no grade write.
    pub score_override: Option<f32>,
    pub status_override: Option<String>,
    pub key_results: Vec<KeyResultMatch>,
}

/// A row that passed validation, ready to be written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedObjective {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub owner_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub status: String,
    pub visibility: String,
    pub weight: f64,
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedKeyResult {
    pub id: Uuid,
    pub objective_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub metric_type: String,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: Option<String>,
    pub weight: f64,
    pub due_date: Option<NaiveDate>,
    pub status: String,
    pub scoring_type: String,
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedCheckIn {
    pub id: Uuid,
    pub key_result_id: Uuid,
    pub objective_id: Uuid,
    pub previous_value: Option<f64>,
    pub new_value: f64,
    pub note: Option<String>,
    pub confidence: Option<String>,
    pub blockers: Option<String>,
    /// Provenance stored on the row (`manual`, `import`, …).
    pub source: String,
    /// When the check-in happened; an export preserves the original instant.
    pub created_at: DateTime<Utc>,
    /// Whether applying this check-in also advances the key result's
    /// `current_value`. Imported history does not: the imported key result
    /// already carries its own current value.
    pub advance_current: bool,
}

/// A manual grading decision restored by an import (#3255).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedGrade {
    pub objective_id: Uuid,
    pub period: String,
    pub score_override: Option<f64>,
    pub status_override: Option<String>,
}

/// One planned database write. The writer buckets these by kind so parents and
/// key results are inserted before the rows that reference them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ImportWrite {
    CreateObjective(ResolvedObjective),
    UpdateObjective(ResolvedObjective),
    CreateKeyResult(ResolvedKeyResult),
    UpdateKeyResult(ResolvedKeyResult),
    CreateCheckIn(ResolvedCheckIn),
    SaveGrade(ResolvedGrade),
}

/// Trimmed comparison of optional text: a blank description and a missing one
/// mean the same thing, so re-importing `""` is not an update.
pub(crate) fn same_text(left: Option<&str>, right: Option<&str>) -> bool {
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    clean(left) == clean(right)
}

fn same_number(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-9
}

/// Whether an imported objective differs from the stored one. Progress and
/// timestamps are not compared: the import never sets them.
pub(crate) fn objective_changed(resolved: &ResolvedObjective, existing: &ObjectiveMatch) -> bool {
    !super::import_parse::normalise_key_text(&resolved.title)
        .eq(&super::import_parse::normalise_key_text(&existing.title))
        || !same_text(
            resolved.description.as_deref(),
            existing.description.as_deref(),
        )
        || !resolved.period.eq_ignore_ascii_case(&existing.period)
        || resolved.owner_id != existing.owner_id
        || resolved.parent_id != existing.parent_id
        || !resolved
            .visibility
            .eq_ignore_ascii_case(&existing.visibility)
        || !same_number(resolved.weight, existing.weight)
}

/// Whether an imported key result differs from the stored one.
pub(crate) fn key_result_changed(resolved: &ResolvedKeyResult, existing: &KeyResultMatch) -> bool {
    !super::import_parse::normalise_key_text(&resolved.title)
        .eq(&super::import_parse::normalise_key_text(&existing.title))
        || !same_text(resolved.description.as_deref(), existing.description.as_deref())
        || !resolved
            .metric_type
            .eq_ignore_ascii_case(&existing.metric_type)
        || !same_number(resolved.start_value, existing.start_value)
        || !same_number(resolved.target_value, existing.target_value)
        || !same_number(resolved.current_value, existing.current_value)
        || !same_text(resolved.unit.as_deref(), existing.unit.as_deref())
        || !same_number(resolved.weight, existing.weight)
        || resolved.due_date != existing.due_date
        // #3255 — status and score model are part of what an export carries;
        // an import that would change either is an update, not `unchanged`.
        || !resolved.status.eq_ignore_ascii_case(&existing.status)
        || !resolved
            .scoring_type
            .eq_ignore_ascii_case(&existing.scoring_type)
}

/// Whether a manual grading decision would change the stored one (#3255).
pub(crate) fn grade_changed(
    score_override: Option<f32>,
    status_override: Option<&str>,
    existing: &ObjectiveMatch,
) -> bool {
    let score_differs = match (score_override, existing.score_override) {
        (None, None) => false,
        (Some(imported), Some(stored)) => !same_number(f64::from(imported), f64::from(stored)),
        _ => true,
    };
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let status_differs = clean(status_override) != clean(existing.status_override.as_deref());
    score_differs || status_differs
}
