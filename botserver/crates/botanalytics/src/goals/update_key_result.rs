//! Key-result writes and reads (#3221 audit trail).
//!
//! `get_dashboard` and the check-in handlers moved to `dashboard.rs` and
//! `check_in.rs` so the file stays well under the 450-line limit. Every write
//! here now writes exactly one `okr_activity_log` row inside the same
//! transaction as the change itself.

use super::activity::{
    insert_activity, key_result_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::metric_source::KeyResultDetail;
use super::metric_source_handlers::{run_detail, DetailRequest, RefreshPolicy};
use super::*;

pub async fn update_key_result(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(req): Json<UpdateKeyResultRequest>,
) -> Result<Json<KeyResult>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let eval_pool = pool.clone();
    validate_update_values(&req)?;

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<KeyResultRecord, GoalsError, _>(|conn| {
            let mut kr = okr_key_results::table
                .find(key_result_id)
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .first::<KeyResultRecord>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))?;

            // #3249 — a key result of an archived objective is read-only.
            writable_objective(conn, org_id, branch_id, kr.objective_id)?;

            // #4280 — once a commitment is approved, its definition fields move
            // only through a reasoned revision. A project forecast or ordinary
            // edit can never silently relax the approved target/weight/deadline.
            if super::commitment::active_commitment_revision(
                conn, org_id, branch_id, key_result_id,
            )? > 0
            {
                let target_changed = req.target_value.map(|target| {
                    (target - kr.target_value.to_f64().unwrap_or(0.0)).abs() > 1e-9
                }).unwrap_or(false);
                let weight_changed = req.weight.map(|weight| {
                    (f64::from(weight) - kr.weight.to_f64().unwrap_or(1.0)).abs() > 1e-6
                }).unwrap_or(false);
                let deadline_changed = req.due_date.is_some()
                    && req.due_date.flatten() != kr.due_date;
                if target_changed || weight_changed || deadline_changed {
                    return Err(GoalsError::CommitmentLocked { key_result_id });
                }
                let baseline_changed = req.start_value.map(|start| {
                    (start - kr.start_value.to_f64().unwrap_or(0.0)).abs() > 1e-9
                }).unwrap_or(false);
                let mode_changed = req.scoring_type
                    .map(|mode| mode.as_str() != kr.scoring_type)
                    .unwrap_or(false);
                let metric_changed = req
                    .metric_type
                    .as_ref()
                    .map(|metric| metric.to_str() != kr.metric_type)
                    .unwrap_or(false);
                let unit_changed = req.unit.as_deref().map(|unit| {
                    let normalized = unit.trim();
                    let next = if normalized.is_empty() { None } else { Some(normalized) };
                    next != kr.unit.as_deref()
                }).unwrap_or(false);
                if baseline_changed || mode_changed || metric_changed || unit_changed {
                    return Err(GoalsError::CommitmentLocked { key_result_id });
                }
            }

            let before = key_result_activity_value(&kr);

            if let Some(title) = req.title {
                kr.title = title;
            }
            if let Some(description) = req.description {
                kr.description = Some(description);
            }
            if let Some(metric_type) = req.metric_type {
                kr.metric_type = metric_type.to_str().to_string();
            }
            if let Some(start_value) = req.start_value {
                kr.start_value =
                    BigDecimal::try_from(start_value).unwrap_or_else(|_| BigDecimal::from(0));
            }
            if let Some(target_value) = req.target_value {
                kr.target_value =
                    BigDecimal::try_from(target_value).unwrap_or_else(|_| BigDecimal::from(0));
            }
            if let Some(current_value) = req.current_value {
                kr.current_value =
                    BigDecimal::try_from(current_value).unwrap_or_else(|_| BigDecimal::from(0));
            }
            if let Some(unit) = req.unit {
                let normalized = unit.trim();
                kr.unit = if normalized.is_empty() {
                    None
                } else {
                    Some(normalized.to_string())
                };
            }
            if let Some(weight) = req.weight {
                kr.weight =
                    BigDecimal::try_from(weight as f64).unwrap_or_else(|_| BigDecimal::from(1));
            }
            if let Some(due_date) = req.due_date {
                kr.due_date = due_date;
            }
            if let Some(scoring_type) = req.scoring_type {
                kr.scoring_type = scoring_type.as_str().to_string();
            }
            if let Some(status) = req.status {
                kr.status = status.to_str().to_string();
            }
            kr.updated_at = Utc::now();

            diesel::update(okr_key_results::table.find(key_result_id))
                .set(&kr)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, kr.bot_id, branch_id, actor_id),
                    OkrActivityType::KeyResultUpdated,
                )
                .objective(kr.objective_id)
                .key_result(key_result_id)
                .old_value(before)
                .new_value(key_result_activity_value(&kr)),
            )?;

            // #3248 — moving a key result moves the objective score. Refresh
            // the stored progress/status in the same transaction.
            let _ = super::recompute_objective(
                conn,
                &super::GradeContext {
                    org_id,
                    branch_id,
                    user_id: actor_id,
                    today: Utc::now().date_naive(),
                },
                kr.objective_id,
            )?;

            Ok(kr)
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Updated key result: {} ({})", result.title, result.id);
    // #3217 — a status/value change is a crossing opportunity: refresh the
    // alerts for this key result before answering, so the owner sees the alert
    // in the same round-trip that caused it.
    super::alerts_eval::evaluate_key_result_best_effort(
        &eval_pool,
        org_id,
        branch_id,
        key_result_id,
    );
    Ok(Json(record_to_key_result(result)))
}

pub async fn delete_key_result(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            let record = okr_key_results::table
                .find(key_result_id)
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .first::<KeyResultRecord>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))?;

            // #3249 — deleting a key result is an edit of the objective that
            // owns it, so an archived objective keeps its key results.
            writable_objective(conn, org_id, branch_id, record.objective_id)?;

            diesel::delete(okr_key_results::table.find(key_result_id))
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            // `key_result_id` cascades with the row, so the delete entry keeps
            // the id in metadata and leaves the column empty.
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                    OkrActivityType::KeyResultDeleted,
                )
                .objective(record.objective_id)
                .old_value(key_result_activity_value(&record))
                .metadata(serde_json::json!({
                    "key_result_id": record.id,
                    "title": record.title,
                })),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Deleted key result: {key_result_id}");
    Ok(Json(serde_json::json!({ "success": true })))
}

/// `GET /api/goals/key-results/:id` — the key result, the source feeding it,
/// its pace against the objective period and its latest audit entries.
///
/// #3216: when the key result has a due SQL source and the caller is an admin,
/// the read refreshes it first (one bounded, read-only statement). A source
/// failure is returned as `source.status = failed` with the last good value,
/// never as an error status.
pub async fn get_key_result(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<KeyResultDetail>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let request = DetailRequest {
        org_id,
        branch_id,
        viewer_id: user.user_id,
        actor_id: user.user_id,
        is_admin: user.is_admin(),
        key_result_id,
        refresh: RefreshPolicy::WhenDue,
    };
    let detail = run_detail(pool, request).await?;
    Ok(Json(detail))
}

pub async fn list_key_results(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<Vec<KeyResult>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        okr_key_results::table
            .filter(okr_key_results::objective_id.eq(objective_id))
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .order(okr_key_results::created_at.asc())
            .load::<KeyResultRecord>(&mut conn)
            .map_err(|e| GoalsError::Database(e.to_string()))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let key_results: Vec<KeyResult> = result.into_iter().map(record_to_key_result).collect();
    Ok(Json(key_results))
}

pub async fn create_key_result(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
    Json(req): Json<CreateKeyResultRequest>,
) -> Result<Json<KeyResult>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let owner_id = user.user_id;
    let now = Utc::now();
    validate_create_values(&req)?;

    let start_value = req.start_value.unwrap_or(0.0);
    let unit = req
        .unit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let scoring_type = req.scoring_type.unwrap_or(ScoringType::Linear);
    let bot_id = bot_for_branch(&pool, branch_id);
    let new_kr = KeyResultRecord {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        objective_id,
        owner_id,
        title: req.title.trim().to_string(),
        description: req.description.clone(),
        metric_type: req.metric_type.to_str().to_string(),
        start_value: BigDecimal::try_from(start_value).unwrap_or_else(|_| BigDecimal::from(0)),
        target_value: BigDecimal::try_from(req.target_value)
            .unwrap_or_else(|_| BigDecimal::from(0)),
        current_value: BigDecimal::try_from(start_value).unwrap_or_else(|_| BigDecimal::from(0)),
        unit,
        weight: BigDecimal::try_from(req.weight.unwrap_or(1.0) as f64)
            .unwrap_or_else(|_| BigDecimal::from(1)),
        status: "not_started".to_string(),
        due_date: req.due_date,
        scoring_type: scoring_type.as_str().to_string(),
        created_at: now,
        updated_at: now,
        branch_id,
    };

    let record = new_kr.clone();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            // A key result may only hang off an objective in the caller's own
            // org/branch; the previous code trusted the path parameter. #3249 —
            // an archived objective accepts no new key result.
            let archived_at = okr_objectives::table
                .find(objective_id)
                .filter(okr_objectives::org_id.eq(org_id))
                .filter(okr_objectives::branch_id.eq(branch_id))
                .select(okr_objectives::archived_at)
                .first::<Option<DateTime<Utc>>>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
            ensure_writable(objective_id, archived_at)?;

            diesel::insert_into(okr_key_results::table)
                .values(&new_kr)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, bot_id, branch_id, actor_id),
                    OkrActivityType::KeyResultCreated,
                )
                .objective(objective_id)
                .key_result(new_kr.id)
                .new_value(key_result_activity_value(&new_kr))
                .metadata(serde_json::json!({ "title": new_kr.title })),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Created key result: {} ({})", record.title, record.id);
    Ok(Json(record_to_key_result(record)))
}

fn validate_finite(value: Option<f64>, field: &str) -> Result<(), GoalsError> {
    match value {
        Some(value) if !value.is_finite() => {
            Err(GoalsError::Validation(format!("{field}_not_finite")))
        }
        _ => Ok(()),
    }
}

fn validate_weight(value: Option<f32>) -> Result<(), GoalsError> {
    match value {
        Some(value) if !value.is_finite() || value <= 0.0 => {
            Err(GoalsError::Validation("weight_invalid".to_string()))
        }
        _ => Ok(()),
    }
}

fn validate_create_values(req: &CreateKeyResultRequest) -> Result<(), GoalsError> {
    if req.title.trim().is_empty() {
        return Err(GoalsError::Validation("title_required".to_string()));
    }
    validate_finite(Some(req.target_value), "target_value")?;
    validate_finite(req.start_value, "start_value")?;
    validate_weight(req.weight)
}

fn validate_update_values(req: &UpdateKeyResultRequest) -> Result<(), GoalsError> {
    validate_finite(req.target_value, "target_value")?;
    validate_finite(req.start_value, "start_value")?;
    validate_finite(req.current_value, "current_value")?;
    validate_weight(req.weight)
}
