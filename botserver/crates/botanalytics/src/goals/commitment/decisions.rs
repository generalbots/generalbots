//! Accept/reject decisions for commitment revisions (#4280).

use super::draft::{key_results_for, load_scope, preview_value};
use super::model::*;
use super::preview::compute_preview;
use super::state::build_state;
use super::store::*;
use super::types::*;
use super::super::activity::{
    insert_activity, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::super::*;

pub async fn approve_commitment_revision(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((key_result_id, revision)): Path<(Uuid, i32)>,
    Json(request): Json<CommitDecisionRequest>,
) -> Result<Json<CommitmentState>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = load_scope(&mut conn, org_id, branch_id, user_id, &viewer_ids, is_admin)?;
        conn.transaction::<CommitmentState, GoalsError, _>(|conn| {
            let key_result = load_key_result(conn, org_id, branch_id, key_result_id)?;
            let objective =
                load_objective_record(conn, org_id, branch_id, key_result.objective_id)?;
            ensure_writable(objective.id, objective.archived_at)?;
            if !can_manage_commitment(&scope, &objective, &key_result) {
                return Err(GoalsError::CommitmentForbidden {
                    reason: "approver_required",
                });
            }
            let mut record =
                load_revision_for_update(conn, org_id, branch_id, key_result_id, revision)?;
            if record.status == "approved" {
                return build_state(conn, &scope, &objective, &key_result, false, "already_approved");
            }
            if record.status != "pending" {
                return Err(GoalsError::CommitmentNotPending {
                    key_result_id,
                    revision,
                    status: record.status.clone(),
                });
            }
            let latest = load_latest_approved(conn, org_id, branch_id, key_result_id)?;
            let current_revision = latest.as_ref().map(|item| item.revision).unwrap_or(0);
            if record.base_revision != current_revision {
                return Err(GoalsError::CommitmentConflict {
                    key_result_id,
                    expected_revision: record.base_revision,
                    current_revision,
                });
            }
            if let Some(latest) = latest.as_ref() {
                let latest_definition = revision_definition(latest);
                if !key_result_matches_definition(&key_result, &latest_definition) {
                    return Err(GoalsError::CommitmentConflict {
                        key_result_id,
                        expected_revision: record.base_revision,
                        current_revision,
                    });
                }
            }
            let definition = revision_definition(&record);
            let original = load_original_approved(conn, org_id, branch_id, key_result_id)?
                .map(|item| revision_definition(&item));
            let base_definition = latest
                .as_ref()
                .map(revision_definition)
                .unwrap_or_else(|| definition.clone());
            let now = Utc::now();
            let today = now.date_naive();
            let preview = compute_preview(
                conn,
                &objective,
                &key_result,
                original.as_ref(),
                Some(&base_definition),
                &definition,
                today,
            )?;
            let key_results = key_results_for(conn, &objective)?;
            let current_value = decimal_f64(&key_result.current_value);
            let original_definition = original.as_ref().unwrap_or(&base_definition);
            let original_score = definition_score(original_definition, current_value);
            pin_closed_period_before_revision(conn, &objective, &key_results, today)?;
            let previous_grade =
                historical_snapshot(conn, &objective, &key_results, today, Some(original_score))?;
            let effective_at = request.effective_at.clone().unwrap_or(now);
            record.status = "approved".to_string();
            record.approved_by = Some(user_id);
            record.approved_at = Some(now);
            record.rejected_by = None;
            record.rejected_at = None;
            record.effective_at = Some(effective_at);
            record.previous_grade = previous_grade;
            record.impact_snapshot = preview_value(&preview);
            save_revision(conn, &record)?;
            let updated = apply_definition_to_key_result(conn, &key_result, &definition)?;
            let changed = changed_fields(&base_definition, &definition);
            let target_moved = target_changed(&base_definition, &definition);
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, key_result.bot_id, branch_id, user_id),
                    OkrActivityType::CommitmentApproved,
                )
                .objective(objective.id)
                .key_result(key_result_id)
                .old_value(definition_activity_value(&base_definition))
                .new_value(definition_activity_value(&definition))
                .metadata(serde_json::json!({
                    "revision": record.revision,
                    "base_revision": record.base_revision,
                    "approver_id": user_id,
                    "effective_at": effective_at,
                    "target_changed": target_moved,
                    "changed_fields": changed,
                })),
            )?;
            let _ = super::super::recompute_objective(
                conn,
                &super::super::GradeContext {
                    org_id,
                    branch_id,
                    user_id,
                    today,
                },
                objective.id,
            )?;
            build_state(conn, &scope, &objective, &updated, true, "approved")
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    info!("Approved commitment revision {revision} for key result: {key_result_id}");
    Ok(Json(result))
}

pub async fn reject_commitment_revision(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((key_result_id, revision)): Path<(Uuid, i32)>,
    Json(_request): Json<CommitDecisionRequest>,
) -> Result<Json<CommitmentState>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = load_scope(&mut conn, org_id, branch_id, user_id, &viewer_ids, is_admin)?;
        conn.transaction::<CommitmentState, GoalsError, _>(|conn| {
            let key_result = load_key_result(conn, org_id, branch_id, key_result_id)?;
            let objective =
                load_objective_record(conn, org_id, branch_id, key_result.objective_id)?;
            ensure_writable(objective.id, objective.archived_at)?;
            if !can_manage_commitment(&scope, &objective, &key_result) {
                return Err(GoalsError::CommitmentForbidden {
                    reason: "approver_required",
                });
            }
            let mut record =
                load_revision_for_update(conn, org_id, branch_id, key_result_id, revision)?;
            if record.status == "rejected" {
                return build_state(conn, &scope, &objective, &key_result, false, "already_rejected");
            }
            if record.status != "pending" {
                return Err(GoalsError::CommitmentNotPending {
                    key_result_id,
                    revision,
                    status: record.status.clone(),
                });
            }
            let latest = load_latest_approved(conn, org_id, branch_id, key_result_id)?;
            let current_revision = latest.as_ref().map(|item| item.revision).unwrap_or(0);
            if record.base_revision != current_revision {
                return Err(GoalsError::CommitmentConflict {
                    key_result_id,
                    expected_revision: record.base_revision,
                    current_revision,
                });
            }
            let now = Utc::now();
            record.status = "rejected".to_string();
            record.rejected_by = Some(user_id);
            record.rejected_at = Some(now);
            record.approved_by = None;
            record.approved_at = None;
            save_revision(conn, &record)?;
            let definition = revision_definition(&record);
            let base_definition = latest
                .as_ref()
                .map(revision_definition)
                .unwrap_or_else(|| definition.clone());
            let changed = changed_fields(&base_definition, &definition);
            let target_moved = target_changed(&base_definition, &definition);
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, key_result.bot_id, branch_id, user_id),
                    OkrActivityType::CommitmentRejected,
                )
                .objective(objective.id)
                .key_result(key_result_id)
                .old_value(definition_activity_value(&base_definition))
                .new_value(definition_activity_value(&definition))
                .metadata(serde_json::json!({
                    "revision": record.revision,
                    "base_revision": record.base_revision,
                    "target_changed": target_moved,
                    "changed_fields": changed,
                })),
            )?;
            build_state(conn, &scope, &objective, &key_result, true, "rejected")
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    info!("Rejected commitment revision {revision} for key result: {key_result_id}");
    Ok(Json(result))
}
