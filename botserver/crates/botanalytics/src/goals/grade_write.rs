//! Persist the graded state of an objective (#3248).
//!
//! Two callers exist and both run inside the transaction of the change that
//! caused them:
//!
//! * [`recompute_objective`] — a key result moved (a check-in, an edit, a live
//!   source). The objective's stored `progress` and `status` are refreshed from
//!   the key results, so `progress` can never be stale again. A closed period
//!   pins its grade here, once.
//! * [`write_grade`] — an explicit grade request. The manual score/status
//!   override is stored with who, when and why, the transition is validated
//!   and one `objective_graded` audit row records the decision.

use super::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use super::grade_store::{
    grade_view, load_grade, load_objective, load_objective_key_results, save_grade, GradeChange,
    GradeContext, GradeRecord, ObjectiveGradeView,
};
use super::*;

/// Store a 0–1 score as a decimal the column accepts.
fn decimal_score(value: f32) -> BigDecimal {
    BigDecimal::try_from(f64::from(value)).unwrap_or_else(|_| BigDecimal::from(0))
}

/// 0–1 → the 0–100 the objective `progress` column stores.
fn percent(value: f32) -> BigDecimal {
    BigDecimal::try_from(f64::from(value) * 100.0).unwrap_or_else(|_| BigDecimal::from(0))
}

/// Refresh `okr_objectives.progress`/`status` from the key results. Returns the
/// published view, or `None` when the objective is outside the caller's scope.
pub(crate) fn recompute_objective(
    conn: &mut PgConnection,
    context: &GradeContext,
    objective_id: Uuid,
) -> Result<Option<ObjectiveGradeView>, GoalsError> {
    let Some(objective) = load_objective(conn, context.org_id, context.branch_id, objective_id)?
    else {
        return Ok(None);
    };
    // #3249 — an archived objective is frozen: a background recompute must not
    // rewrite its progress/status or pin a grade behind an archived row.
    if objective.archived_at.is_some() {
        return Ok(None);
    }
    let key_results =
        load_objective_key_results(conn, context.org_id, context.branch_id, objective_id)?;
    let mut record = match load_grade(
        conn,
        context.org_id,
        context.branch_id,
        objective_id,
        &objective.period,
    )? {
        Some(record) => record,
        None => GradeRecord::blank(&objective),
    };
    let ended = period_ended(objective.period_end, context.today);
    let before = grade_view(&objective, &key_results, Some(&record), context.today);
    if ended && record.pinned_grade.is_none() {
        record.pinned_grade = Some(decimal_score(before.score));
        record.pinned_at = Some(Utc::now());
        record.updated_at = Utc::now();
        save_grade(conn, &record)?;
    }
    let view = grade_view(&objective, &key_results, Some(&record), context.today);
    // The view already respects the stored lifecycle: `draft` stays draft and a
    // closed objective stays closed.
    persist_objective(conn, context, &objective, &view, view.status)?;
    Ok(Some(view))
}

/// Store an explicit grade decision. The caller has already validated the
/// score range and the reason; the transition is re-validated against the
/// current row so a concurrent change cannot slip an illegal edge through.
pub(crate) fn write_grade(
    conn: &mut PgConnection,
    context: &GradeContext,
    objective_id: Uuid,
    change: &GradeChange,
    reason: &str,
) -> Result<ObjectiveGradeView, GoalsError> {
    let objective = load_objective(conn, context.org_id, context.branch_id, objective_id)?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
    // #3249 — grading an archived objective is a write on a read-only row.
    ensure_writable(objective_id, objective.archived_at)?;
    let key_results =
        load_objective_key_results(conn, context.org_id, context.branch_id, objective_id)?;
    let mut record = match load_grade(
        conn,
        context.org_id,
        context.branch_id,
        objective_id,
        &objective.period,
    )? {
        Some(record) => record,
        None => GradeRecord::blank(&objective),
    };
    let before = grade_view(&objective, &key_results, Some(&record), context.today);
    let now = Utc::now();

    if let Some(score) = change.set_score {
        record.score_override = Some(decimal_score(score));
        record.override_reason = Some(reason.to_string());
        record.override_by = Some(context.user_id);
        record.override_at = Some(now);
    } else if change.clear_score {
        record.score_override = None;
        record.override_reason = None;
        record.override_by = None;
        record.override_at = None;
    }

    if let Some(status) = change.set_status {
        validate_transition(before.status, status).map_err(|error| {
            GoalsError::InvalidTransition {
                from: error.from.to_str().to_string(),
                to: error.to.to_str().to_string(),
            }
        })?;
        record.status_override = Some(canonical(status).to_str().to_string());
        record.status_reason = Some(reason.to_string());
        record.status_by = Some(context.user_id);
        record.status_at = Some(now);
    } else if change.clear_status {
        record.status_override = None;
        record.status_reason = None;
        record.status_by = None;
        record.status_at = None;
    }

    // A grade request for a closed period pins the resulting number, once.
    let after = grade_view(&objective, &key_results, Some(&record), context.today);
    if period_ended(objective.period_end, context.today) && record.pinned_grade.is_none() {
        record.pinned_grade = Some(decimal_score(after.score));
        record.pinned_at = Some(now);
    }
    record.updated_at = now;
    save_grade(conn, &record)?;

    let view = grade_view(&objective, &key_results, Some(&record), context.today);
    persist_objective(conn, context, &objective, &view, view.status)?;
    insert_activity(
        conn,
        ActivityDraft::new(
            ActivityContext::new(
                context.org_id,
                objective.bot_id,
                context.branch_id,
                context.user_id,
            ),
            OkrActivityType::ObjectiveGraded,
        )
        .objective(objective_id)
        .old_value(serde_json::json!({
            "status": before.status.to_str(),
            "score": before.score,
            "score_source": before.score_source.to_str(),
        }))
        .new_value(serde_json::json!({
            "status": view.status.to_str(),
            "score": view.score,
            "score_source": view.score_source.to_str(),
        }))
        .metadata(serde_json::json!({
            "reason": reason,
            "derived_score": view.derived_score,
            "pace": view.pace,
            "status_source": view.status_source.to_str(),
            "grade": view.grade,
        })),
    )?;
    Ok(view)
}

/// Write `progress` and `status` when they changed, with one audit row.
fn persist_objective(
    conn: &mut PgConnection,
    context: &GradeContext,
    objective: &ObjectiveRecord,
    view: &ObjectiveGradeView,
    status: ObjectiveStatus,
) -> Result<(), GoalsError> {
    let stored_status = ObjectiveStatus::from_label(&objective.status);
    let next_progress = percent(view.score);
    let status_label = canonical(status).to_str().to_string();
    let status_changed = stored_status.to_str() != status_label;
    let progress_changed = objective.progress != next_progress;
    if !status_changed && !progress_changed {
        return Ok(());
    }
    diesel::update(okr_objectives::table.find(objective.id))
        .set((
            okr_objectives::progress.eq(&next_progress),
            okr_objectives::status.eq(&status_label),
            okr_objectives::updated_at.eq(Utc::now()),
        ))
        .execute(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    insert_activity(
        conn,
        ActivityDraft::new(
            ActivityContext::new(
                context.org_id,
                objective.bot_id,
                context.branch_id,
                context.user_id,
            ),
            OkrActivityType::ProgressChanged,
        )
        .objective(objective.id)
        .old_value(serde_json::json!({
            "status": objective.status,
            "progress": objective.progress,
        }))
        .new_value(serde_json::json!({
            "status": status_label,
            "progress": view.score * 100.0,
        }))
        .metadata(serde_json::json!({
            "score": view.score,
            "derived_score": view.derived_score,
            "pace": view.pace,
            "status_source": view.status_source.to_str(),
        })),
    )
}
