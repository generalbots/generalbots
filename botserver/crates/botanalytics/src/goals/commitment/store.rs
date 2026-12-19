//! Persistence of approved commitment revisions (#4280).

use super::model::*;
use super::types::*;
use super::super::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};

pub(crate) fn load_key_result(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<KeyResultRecord, GoalsError> {
    okr_key_results::table
        .find(key_result_id)
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .first::<KeyResultRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))
}

pub(crate) fn load_objective_record(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<ObjectiveRecord, GoalsError> {
    okr_objectives::table
        .find(objective_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .first::<ObjectiveRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))
}

pub(crate) fn load_revisions(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Vec<CommitmentRevisionRecord>, GoalsError> {
    okr_commitment_revisions::table
        .filter(okr_commitment_revisions::org_id.eq(org_id))
        .filter(okr_commitment_revisions::branch_id.eq(branch_id))
        .filter(okr_commitment_revisions::key_result_id.eq(key_result_id))
        .order(okr_commitment_revisions::revision.asc())
        .load::<CommitmentRevisionRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_latest_approved(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<CommitmentRevisionRecord>, GoalsError> {
    okr_commitment_revisions::table
        .filter(okr_commitment_revisions::org_id.eq(org_id))
        .filter(okr_commitment_revisions::branch_id.eq(branch_id))
        .filter(okr_commitment_revisions::key_result_id.eq(key_result_id))
        .filter(okr_commitment_revisions::status.eq("approved"))
        .order(okr_commitment_revisions::revision.desc())
        .first::<CommitmentRevisionRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_original_approved(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<CommitmentRevisionRecord>, GoalsError> {
    okr_commitment_revisions::table
        .filter(okr_commitment_revisions::org_id.eq(org_id))
        .filter(okr_commitment_revisions::branch_id.eq(branch_id))
        .filter(okr_commitment_revisions::key_result_id.eq(key_result_id))
        .filter(okr_commitment_revisions::status.eq("approved"))
        .order(okr_commitment_revisions::revision.asc())
        .first::<CommitmentRevisionRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_revision_for_update(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    revision: i32,
) -> Result<CommitmentRevisionRecord, GoalsError> {
    okr_commitment_revisions::table
        .filter(okr_commitment_revisions::org_id.eq(org_id))
        .filter(okr_commitment_revisions::branch_id.eq(branch_id))
        .filter(okr_commitment_revisions::key_result_id.eq(key_result_id))
        .filter(okr_commitment_revisions::revision.eq(revision))
        .for_update()
        .first::<CommitmentRevisionRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Commitment revision not found".to_string()))
}

pub(crate) fn latest_revision_number(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<i32, GoalsError> {
    let max: Option<i32> = okr_commitment_revisions::table
        .filter(okr_commitment_revisions::org_id.eq(org_id))
        .filter(okr_commitment_revisions::branch_id.eq(branch_id))
        .filter(okr_commitment_revisions::key_result_id.eq(key_result_id))
        .select(diesel::dsl::max(okr_commitment_revisions::revision))
        .first(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(max.unwrap_or(0))
}

pub(crate) fn active_commitment_revision(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<i32, GoalsError> {
    Ok(load_latest_approved(conn, org_id, branch_id, key_result_id)?
        .map(|record| record.revision)
        .unwrap_or(0))
}

pub(crate) fn insert_revision(
    conn: &mut PgConnection,
    record: &CommitmentRevisionRecord,
) -> Result<(), GoalsError> {
    diesel::insert_into(okr_commitment_revisions::table)
        .values(record)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn save_revision(
    conn: &mut PgConnection,
    record: &CommitmentRevisionRecord,
) -> Result<(), GoalsError> {
    diesel::update(okr_commitment_revisions::table.find(record.id))
        .set(record)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Apply the approved definition to the live key-result row and return the
/// updated record. Check-ins still only move `current_value`; the definition
/// itself moves only through this approved-revision path.
pub(crate) fn apply_definition_to_key_result(
    conn: &mut PgConnection,
    record: &KeyResultRecord,
    definition: &CommitmentDefinition,
) -> Result<KeyResultRecord, GoalsError> {
    let mut next = apply_definition_to_record(record, definition);
    let input = KeyResultScoreInput::new(
        ScoringType::from_label(&next.scoring_type),
        decimal_f64(&next.start_value),
        decimal_f64(&next.target_value),
        decimal_f64(&next.current_value),
        decimal_f64(&next.weight),
    );
    next.status = key_result_status_for_input(&input).to_str().to_string();
    next.updated_at = Utc::now();
    diesel::update(okr_key_results::table.find(next.id))
        .set(&next)
        .execute(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(next)
}

pub(crate) fn can_manage_commitment(
    scope: &ActorScope,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
) -> bool {
    scope.is_admin
        || objective.owner_id == scope.user_id
        || key_result.owner_id == scope.user_id
        || super::super::org_unit_rules::can_edit_objective(scope, objective).is_ok()
}

pub(crate) fn can_view_sensitive(
    scope: &ActorScope,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
    record: &CommitmentRevisionRecord,
) -> bool {
    can_manage_commitment(scope, objective, key_result)
        || record.proposed_by == scope.user_id
        || record.approved_by == Some(scope.user_id)
        || record.rejected_by == Some(scope.user_id)
}


/// Pin the pre-revision grade of a closed period before applying an approved
/// revision, so the historical report keeps the old grade and override while
/// the revision is stored for future periods. Existing pinned grades are never
/// rewritten.
pub(crate) fn pin_closed_period_before_revision(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
    key_results: &[KeyResultRecord],
    today: NaiveDate,
) -> Result<(), GoalsError> {
    if !super::super::grade_status::period_ended(objective.period_end, today) {
        return Ok(());
    }
    let existing = super::super::grade_store::load_grade(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
        &objective.period,
    )?;
    let mut record = match existing {
        Some(record) => record,
        None => super::super::grade_store::GradeRecord::blank(objective),
    };
    if record.pinned_grade.is_some() {
        return Ok(());
    }
    let view = super::super::grade_store::grade_view(objective, key_results, Some(&record), today);
    record.pinned_grade = Some(decimal_from_f64(f64::from(view.score)));
    record.pinned_at = Some(Utc::now());
    record.updated_at = Utc::now();
    super::super::grade_store::save_grade(conn, &record)
}

/// Capture the old grade/manual override and (when given) the original
/// definition's score at the same reading. Written into `previous_grade`, so a
/// revision can never rewrite a historical report.
pub(crate) fn historical_snapshot(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
    key_results: &[KeyResultRecord],
    today: NaiveDate,
    original_score: Option<f32>,
) -> Result<serde_json::Value, GoalsError> {
    let grade = super::super::grade_store::load_grade(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
        &objective.period,
    )?;
    let view = super::super::grade_store::grade_view(objective, key_results, grade.as_ref(), today);
    let record = grade.as_ref();
    Ok(serde_json::json!({
        "score": view.score,
        "derived_score": view.derived_score,
        "score_source": view.score_source.to_str(),
        "status": view.status.to_str(),
        "status_source": view.status_source.to_str(),
        "pace": view.pace,
        "grade": view.grade,
        "pinned_grade": record.and_then(|g| g.pinned_grade()),
        "pinned_at": record.and_then(|g| g.pinned_at),
        "manual_override": record.and_then(|g| g.score_override()),
        "override_reason": record.and_then(|g| g.override_reason.clone()),
        "override_by": record.and_then(|g| g.override_by),
        "override_at": record.and_then(|g| g.override_at),
        "status_override": record.and_then(|g| g.status_override()),
        "status_reason": record.and_then(|g| g.status_reason.clone()),
        "period": objective.period,
        "period_closed": super::super::grade_status::period_ended(objective.period_end, today),
        "original_score": original_score,
    }))
}

/// Hide reason/evidence fields in a historical snapshot from viewers who are
/// not permitted to read them. Numeric grade and manual-override facts remain.
pub(crate) fn redact_historical_snapshot(
    snapshot: &serde_json::Value,
    sensitive: bool,
) -> serde_json::Value {
    if sensitive {
        return snapshot.clone();
    }
    let mut redacted = snapshot.clone();
    if let Some(object) = redacted.as_object_mut() {
        object.remove("override_reason");
        object.remove("status_reason");
        object.remove("evidence");
        object.remove("reason");
    }
    redacted
}

#[derive(Debug, diesel::QueryableByName)]
struct LatestProjectRevisionRow {
    #[diesel(sql_type = Text)]
    value: String,
}

/// Newest committed project revision linked to a key result's milestones, so
/// an initial approval can freeze it automatically when the caller omits it.
/// A missing table (fresh partial schema in a test) degrades to `None`.
pub(crate) fn latest_linked_project_revision(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<String>, GoalsError> {
    const SQL: &str = "SELECT project_revision::text AS value \
        FROM goal_milestone_events \
        WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 \
        ORDER BY created_at DESC, id DESC LIMIT 1";
    diesel::sql_query(SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(key_result_id)
        .get_result::<LatestProjectRevisionRow>(conn)
        .optional()
        .map(|row| row.map(|item| item.value))
        .map_err(|error| GoalsError::Database(error.to_string()))
}
