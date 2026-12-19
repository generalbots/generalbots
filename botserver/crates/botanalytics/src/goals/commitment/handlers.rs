//! HTTP handlers for versioned approved commitments (#4280).
//!
//! * `GET  /api/goals/key-results/:id/commitment`
//! * `POST /api/goals/key-results/:id/commitment/approve` — initial freeze
//! * `POST /api/goals/key-results/:id/commitment/revisions` — propose change

use super::draft::{build_revision, key_results_for, load_scope, preview_value, RevisionDraft};
use super::model::*;
use super::preview::compute_preview;
use super::state::{build_state, default_definition_for_initial};
use super::store::*;
use super::types::*;
use super::validate::*;
use super::super::activity::{
    insert_activity, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::super::*;

pub async fn get_commitment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<CommitmentState>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        if !super::super::target_visible(
            &mut conn,
            super::super::ActivityTarget::KeyResult(key_result_id),
            org_id,
            branch_id,
            viewer_id,
            is_admin,
        )? {
            return Err(GoalsError::NotFound("Key result not found".to_string()));
        }
        let key_result = load_key_result(&mut conn, org_id, branch_id, key_result_id)?;
        let objective = load_objective_record(&mut conn, org_id, branch_id, key_result.objective_id)?;
        let scope = load_scope(
            &mut conn,
            org_id,
            branch_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        build_state(&mut conn, &scope, &objective, &key_result, false, "ok")
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(result))
}

pub async fn approve_commitment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(request): Json<ApproveCommitmentRequest>,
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
            if load_latest_approved(conn, org_id, branch_id, key_result_id)?.is_some() {
                return build_state(conn, &scope, &objective, &key_result, false, "already_approved");
            }
            let now = Utc::now();
            let today = now.date_naive();
            let base_definition =
                default_definition_for_initial(conn, &objective, &key_result);
            let definition = apply_definition_patch(
                base_definition.clone(),
                DefinitionPatch::from_approve(&request),
            )?;
            let reason = optional_trimmed_reason(request.reason.clone());
            let evidence = optional_trimmed_reason(request.evidence.clone());
            let key_results = key_results_for(conn, &objective)?;
            let current_value = decimal_f64(&key_result.current_value);
            let original_score = definition_score(&base_definition, current_value);
            pin_closed_period_before_revision(conn, &objective, &key_results, today)?;
            let previous_grade =
                historical_snapshot(conn, &objective, &key_results, today, Some(original_score))?;
            let preview = compute_preview(
                conn,
                &objective,
                &key_result,
                Some(&base_definition),
                None,
                &definition,
                today,
            )?;
            let changed = changed_fields(&base_definition, &definition);
            let target_moved = target_changed(&base_definition, &definition);
            let effective_at = request.effective_at.clone().unwrap_or(now);
            let record = build_revision(RevisionDraft {
                org_id,
                bot_id: key_result.bot_id,
                branch_id,
                objective_id: objective.id,
                key_result_id,
                revision: 1,
                status: "approved",
                definition: &definition,
                reason,
                evidence,
                proposed_by: user_id,
                proposed_at: now,
                approved_by: Some(user_id),
                approved_at: Some(now),
                rejected_by: None,
                rejected_at: None,
                effective_at: Some(effective_at),
                base_revision: 0,
                previous_grade,
                impact_snapshot: preview_value(&preview),
            });
            insert_revision(conn, &record)?;
            let updated = apply_definition_to_key_result(conn, &key_result, &definition)?;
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
                    "revision": 1,
                    "base_revision": 0,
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
    info!("Approved commitment for key result: {key_result_id}");
    Ok(Json(result))
}

pub async fn propose_commitment_change(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(request): Json<ProposeCommitmentRequest>,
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
        let (reason, evidence) =
            validate_proposal_reason(request.reason.as_deref(), request.evidence.as_deref())?;
        conn.transaction::<CommitmentState, GoalsError, _>(|conn| {
            let key_result = load_key_result(conn, org_id, branch_id, key_result_id)?;
            let objective =
                load_objective_record(conn, org_id, branch_id, key_result.objective_id)?;
            ensure_writable(objective.id, objective.archived_at)?;
            if !can_manage_commitment(&scope, &objective, &key_result) {
                return Err(GoalsError::CommitmentForbidden {
                    reason: "proposer_required",
                });
            }
            let latest = load_latest_approved(conn, org_id, branch_id, key_result_id)?
                .ok_or_else(|| GoalsError::Validation("commitment_not_approved".to_string()))?;
            if let Some(expected) = request.expected_revision {
                if expected != latest.revision {
                    return Err(GoalsError::CommitmentConflict {
                        key_result_id,
                        expected_revision: expected,
                        current_revision: latest.revision,
                    });
                }
            }
            let base_definition = revision_definition(&latest);
            let proposed = apply_definition_patch(
                base_definition.clone(),
                DefinitionPatch::from_propose(&request),
            )?;
            let original = load_original_approved(conn, org_id, branch_id, key_result_id)?
                .map(|record| revision_definition(&record));
            let now = Utc::now();
            let today = now.date_naive();
            let preview = compute_preview(
                conn,
                &objective,
                &key_result,
                original.as_ref(),
                Some(&base_definition),
                &proposed,
                today,
            )?;
            let key_results = key_results_for(conn, &objective)?;
            let current_value = decimal_f64(&key_result.current_value);
            let original_definition = original.as_ref().unwrap_or(&base_definition);
            let original_score = definition_score(original_definition, current_value);
            let previous_grade =
                historical_snapshot(conn, &objective, &key_results, today, Some(original_score))?;
            let changed = changed_fields(&base_definition, &proposed);
            let target_moved = target_changed(&base_definition, &proposed);
            let next_revision = latest_revision_number(conn, org_id, branch_id, key_result_id)? + 1;
            let record = build_revision(RevisionDraft {
                org_id,
                bot_id: key_result.bot_id,
                branch_id,
                objective_id: objective.id,
                key_result_id,
                revision: next_revision,
                status: "pending",
                definition: &proposed,
                reason: Some(reason),
                evidence: Some(evidence),
                proposed_by: user_id,
                proposed_at: now,
                approved_by: None,
                approved_at: None,
                rejected_by: None,
                rejected_at: None,
                effective_at: None,
                base_revision: latest.revision,
                previous_grade,
                impact_snapshot: preview_value(&preview),
            });
            insert_revision(conn, &record)?;
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, key_result.bot_id, branch_id, user_id),
                    OkrActivityType::CommitmentProposed,
                )
                .objective(objective.id)
                .key_result(key_result_id)
                .old_value(definition_activity_value(&base_definition))
                .new_value(definition_activity_value(&proposed))
                .metadata(serde_json::json!({
                    "revision": next_revision,
                    "base_revision": latest.revision,
                    "target_changed": target_moved,
                    "changed_fields": changed,
                })),
            )?;
            build_state(conn, &scope, &objective, &key_result, true, "proposed")
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    info!("Proposed commitment revision for key result: {key_result_id}");
    Ok(Json(result))
}
