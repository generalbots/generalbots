//! Key-result check-ins (#3215 form, #3221 audit trail).
//!
//! Split out of `update_key_result.rs` when the audit wiring pushed that file
//! toward the 450-line limit. A check-in inserts the `okr_checkins` row, moves
//! the key result's `current_value` and writes `check_in_recorded` — all three
//! in one transaction, so a failed audit rolls the progress change back.

use super::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use super::*;

pub async fn create_check_in(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(req): Json<CreateCheckInRequest>,
) -> Result<Json<CheckIn>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let now = Utc::now();

    let pool_clone = pool.clone();
    let eval_pool = pool.clone();
    let previous = tokio::task::spawn_blocking(move || {
        let mut conn = pool_clone.get().ok()?;
        okr_key_results::table
            .find(key_result_id)
            .select((
                okr_key_results::current_value,
                okr_key_results::objective_id,
            ))
            .first::<(BigDecimal, Uuid)>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();
    let (previous_value, objective_id) = match previous {
        Some((value, objective_id)) => (Some(value), Some(objective_id)),
        None => (None, None),
    };

    let bot_id = bot_for_branch(&pool, branch_id);
    let new_value = BigDecimal::try_from(req.new_value).unwrap_or_else(|_| BigDecimal::from(0));
    let new_checkin = CheckInRecord {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        key_result_id,
        user_id,
        previous_value,
        new_value: new_value.clone(),
        note: req.note.clone(),
        confidence: req.confidence.as_ref().map(|c| c.to_str().to_string()),
        blockers: req.blockers.clone(),
        source: "manual".to_string(),
        created_at: now,
        branch_id,
    };

    let record = new_checkin.clone();
    let activity_value = new_value.to_string();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            diesel::insert_into(okr_checkins::table)
                .values(&new_checkin)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            diesel::update(okr_key_results::table.find(key_result_id))
                .set((
                    okr_key_results::current_value.eq(&new_value),
                    okr_key_results::updated_at.eq(Utc::now()),
                ))
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            let mut draft = ActivityDraft::new(
                ActivityContext::new(org_id, bot_id, branch_id, user_id),
                OkrActivityType::CheckInRecorded,
            )
            .key_result(key_result_id)
            .new_value(serde_json::json!({ "value": activity_value }))
            .metadata(serde_json::json!({
                "confidence": new_checkin.confidence,
                "has_note": new_checkin.note.is_some(),
                "has_blockers": new_checkin.blockers.is_some(),
            }));
            if let Some(objective_id) = objective_id {
                draft = draft.objective(objective_id);
            }
            if let Some(previous) = &new_checkin.previous_value {
                draft = draft.old_value(serde_json::json!({ "value": previous.to_string() }));
            }
            insert_activity(conn, draft)?;
            // #3217 — a check-in clears the overdue reminder immediately; the
            // condition ("no check-in for N days") stopped being true.
            super::alerts_store::clear_check_in_alerts(
                conn,
                org_id,
                branch_id,
                key_result_id,
                Utc::now(),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Created check-in for key result: {key_result_id}");
    super::alerts_eval::evaluate_key_result_best_effort(&eval_pool, org_id, branch_id, key_result_id);
    Ok(Json(record_to_checkin(record)))
}

pub async fn get_check_in_history(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<Vec<CheckIn>>, GoalsError> {
    let (pool, _) = state;

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        okr_checkins::table
            .filter(okr_checkins::key_result_id.eq(key_result_id))
            .order(okr_checkins::created_at.desc())
            .load::<CheckInRecord>(&mut conn)
            .map_err(|e| GoalsError::Database(e.to_string()))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let history: Vec<CheckIn> = result.into_iter().map(record_to_checkin).collect();
    Ok(Json(history))
}
