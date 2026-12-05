//! Read and write the grading side of an objective (#3248).
//!
//! The score itself is never stored: [`grade_view`] derives it from the key
//! results of the objective, applies a manual override when one exists and
//! reports where each value came from. What is stored
//! (`okr_objective_grades`) is the human decision — a score/status override
//! with who, when and why — and the grade pinned when a period closed.
//!
//! Reads are bounded: [`grade_views_for`] loads every key result of a page in
//! **one** query and every grade row in **one** query, so listing objectives
//! never turns into a per-row lookup.

use super::*;
use std::collections::HashMap;

/// One stored grade decision. Column order matches the `botschema` table.
#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = okr_objective_grades)]
pub struct GradeRecord {
    pub objective_id: Uuid,
    pub period: String,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub score_override: Option<BigDecimal>,
    pub override_reason: Option<String>,
    pub override_by: Option<Uuid>,
    pub override_at: Option<DateTime<Utc>>,
    pub status_override: Option<String>,
    pub status_reason: Option<String>,
    pub status_by: Option<Uuid>,
    pub status_at: Option<DateTime<Utc>>,
    pub pinned_grade: Option<BigDecimal>,
    pub pinned_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl GradeRecord {
    /// A row for an objective that has no decision stored yet.
    pub(crate) fn blank(objective: &ObjectiveRecord) -> Self {
        let now = Utc::now();
        Self {
            objective_id: objective.id,
            period: objective.period.clone(),
            org_id: objective.org_id,
            bot_id: objective.bot_id,
            branch_id: objective.branch_id,
            score_override: None,
            override_reason: None,
            override_by: None,
            override_at: None,
            status_override: None,
            status_reason: None,
            status_by: None,
            status_at: None,
            pinned_grade: None,
            pinned_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub(crate) fn score_override(&self) -> Option<f32> {
        self.score_override
            .as_ref()
            .and_then(|value| value.to_f32())
            .map(|value| round_score(f64::from(value)))
    }

    pub(crate) fn pinned_grade(&self) -> Option<f32> {
        self.pinned_grade
            .as_ref()
            .and_then(|value| value.to_f32())
            .map(|value| round_score(f64::from(value)))
    }

    pub(crate) fn status_override(&self) -> Option<ObjectiveStatus> {
        self.status_override
            .as_deref()
            .map(ObjectiveStatus::from_label)
    }
}

/// Everything the grading API publishes for one objective.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectiveGradeView {
    /// Weighted mean of the key results, before any override.
    pub derived_score: f32,
    /// The score the API publishes (override when one exists).
    pub score: f32,
    pub score_source: ScoreSource,
    /// The badge the API publishes.
    pub status: ObjectiveStatus,
    pub status_source: StatusSource,
    /// Expected score for today; `None` when the period is undefined.
    pub pace: Option<f32>,
    /// Grade pinned when the period closed.
    pub grade: Option<f32>,
    /// Pace-derived proposal; never written by a read.
    pub suggestion: Option<GradeSuggestion>,
    /// Key results that entered the weighted mean.
    pub key_results: usize,
}

/// Derive the published score and badge for one objective. Pure: the caller
/// supplies the records and today's date.
pub(crate) fn grade_view(
    objective: &ObjectiveRecord,
    key_results: &[KeyResultRecord],
    grade: Option<&GradeRecord>,
    today: NaiveDate,
) -> ObjectiveGradeView {
    let inputs: Vec<KeyResultScoreInput> = key_results
        .iter()
        .map(KeyResultScoreInput::from_record)
        .collect();
    let derived = objective_score(&inputs, objective.period_start, today);
    let (score, score_source) =
        effective_score(derived.score, grade.and_then(GradeRecord::score_override));
    let pace = expected_score(objective.period_start, objective.period_end, today);
    let ended = period_ended(objective.period_end, today);
    let tracked = status_from_signals(score, pace.unwrap_or(0.0), ended);
    // `draft` has not started and `completed`/`cancelled` are terminal: the
    // derived badge only applies while the objective is being tracked.
    let derived_status = match canonical(ObjectiveStatus::from_label(&objective.status)) {
        ObjectiveStatus::Draft => ObjectiveStatus::Draft,
        ObjectiveStatus::Completed => ObjectiveStatus::Completed,
        ObjectiveStatus::Cancelled => ObjectiveStatus::Cancelled,
        _ => tracked,
    };
    let (status, status_source) =
        effective_status(derived_status, grade.and_then(GradeRecord::status_override));
    ObjectiveGradeView {
        derived_score: derived.score,
        score,
        score_source,
        status,
        status_source,
        pace,
        // A closed period is graded even before the first write pins the row;
        // the pinned number wins from then on and a new period never rewrites
        // it (its own row is keyed by period).
        grade: grade
            .and_then(GradeRecord::pinned_grade)
            .or(if ended { Some(score) } else { None }),
        suggestion: suggest_grade(objective.period_start, objective.period_end, score, today),
        key_results: derived.scored,
    }
}

/// The write context every goal handler already resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GradeContext {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
    pub today: NaiveDate,
}

/// One grade request, already normalized by the handler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GradeChange {
    /// Store this 0–1 score as the manual override.
    pub set_score: Option<f32>,
    /// Drop the stored score override.
    pub clear_score: bool,
    /// Store this badge as the manual status.
    pub set_status: Option<ObjectiveStatus>,
    /// Drop the stored status override.
    pub clear_status: bool,
}

impl GradeChange {
    pub(crate) fn is_empty(&self) -> bool {
        self.set_score.is_none()
            && !self.clear_score
            && self.set_status.is_none()
            && !self.clear_status
    }
}

pub(crate) fn load_objective(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<Option<ObjectiveRecord>, GoalsError> {
    okr_objectives::table
        .find(objective_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .first::<ObjectiveRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_objective_key_results(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<Vec<KeyResultRecord>, GoalsError> {
    okr_key_results::table
        .filter(okr_key_results::objective_id.eq(objective_id))
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .order(okr_key_results::created_at.asc())
        .load::<KeyResultRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_grade(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
    period: &str,
) -> Result<Option<GradeRecord>, GoalsError> {
    okr_objective_grades::table
        .find((objective_id, period))
        .filter(okr_objective_grades::org_id.eq(org_id))
        .filter(okr_objective_grades::branch_id.eq(branch_id))
        .first::<GradeRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Every stored grade row for a page of objectives — one query.
pub(crate) fn load_grades(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_ids: &[Uuid],
) -> Result<HashMap<(Uuid, String), GradeRecord>, GoalsError> {
    if objective_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = okr_objective_grades::table
        .filter(okr_objective_grades::objective_id.eq_any(objective_ids))
        .filter(okr_objective_grades::org_id.eq(org_id))
        .filter(okr_objective_grades::branch_id.eq(branch_id))
        .load::<GradeRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| ((row.objective_id, row.period.clone()), row))
        .collect())
}

/// Derive the grade view of every objective in `objectives` with two queries:
/// all key results of the page and all grade rows of the page.
pub(crate) fn grade_views_for(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objectives: &[ObjectiveRecord],
    today: NaiveDate,
) -> Result<HashMap<Uuid, ObjectiveGradeView>, GoalsError> {
    if objectives.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<Uuid> = objectives.iter().map(|objective| objective.id).collect();
    let key_results = okr_key_results::table
        .filter(okr_key_results::objective_id.eq_any(&ids))
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .load::<KeyResultRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let grades = load_grades(conn, org_id, branch_id, &ids)?;
    let mut by_objective: HashMap<Uuid, Vec<KeyResultRecord>> = HashMap::new();
    for key_result in key_results {
        by_objective
            .entry(key_result.objective_id)
            .or_default()
            .push(key_result);
    }
    Ok(objectives
        .iter()
        .map(|objective| {
            let empty: &[KeyResultRecord] = &[];
            let key_results = by_objective
                .get(&objective.id)
                .map(Vec::as_slice)
                .unwrap_or(empty);
            let grade = grades.get(&(objective.id, objective.period.clone()));
            let view = grade_view(objective, key_results, grade, today);
            (objective.id, view)
        })
        .collect())
}

/// Insert or replace one grade row. The pinned grade is written once: the
/// `COALESCE` keeps the grade of a closed period even if the row is touched
/// again while the same period is still selected.
pub(crate) fn save_grade(conn: &mut PgConnection, record: &GradeRecord) -> Result<(), GoalsError> {
    diesel::sql_query(
        "INSERT INTO okr_objective_grades (
            objective_id, period, org_id, bot_id, branch_id,
            score_override, override_reason, override_by, override_at,
            status_override, status_reason, status_by, status_at,
            pinned_grade, pinned_at, created_at, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                   $14, $15, $16, $17)
         ON CONFLICT (objective_id, period) DO UPDATE SET
            score_override = EXCLUDED.score_override,
            override_reason = EXCLUDED.override_reason,
            override_by = EXCLUDED.override_by,
            override_at = EXCLUDED.override_at,
            status_override = EXCLUDED.status_override,
            status_reason = EXCLUDED.status_reason,
            status_by = EXCLUDED.status_by,
            status_at = EXCLUDED.status_at,
            pinned_grade = COALESCE(okr_objective_grades.pinned_grade, EXCLUDED.pinned_grade),
            pinned_at = COALESCE(okr_objective_grades.pinned_at, EXCLUDED.pinned_at),
            updated_at = EXCLUDED.updated_at",
    )
    .bind::<diesel::sql_types::Uuid, _>(record.objective_id)
    .bind::<diesel::sql_types::Text, _>(record.period.clone())
    .bind::<diesel::sql_types::Uuid, _>(record.org_id)
    .bind::<diesel::sql_types::Uuid, _>(record.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(record.branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(
        record.score_override.clone(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(record.override_reason.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(record.override_by)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(record.override_at)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(record.status_override.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(record.status_reason.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(record.status_by)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(record.status_at)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(record.pinned_grade.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(record.pinned_at)
    .bind::<diesel::sql_types::Timestamptz, _>(record.created_at)
    .bind::<diesel::sql_types::Timestamptz, _>(record.updated_at)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| GoalsError::Database(error.to_string()))
}

#[cfg(test)]
#[path = "grade_tests.rs"]
mod grade_tests;
