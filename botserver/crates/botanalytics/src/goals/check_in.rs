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
    // #3248 — a check-in is the moment the key result moves, so the same read
    // also brings what its score needs (start/target/scoring/weight) and the
    // objective it belongs to. One row, one query.
    let target = tokio::task::spawn_blocking(move || {
        let mut conn = pool_clone.get().ok()?;
        okr_key_results::table
            .find(key_result_id)
            .select((
                okr_key_results::current_value,
                okr_key_results::objective_id,
                okr_key_results::start_value,
                okr_key_results::target_value,
                okr_key_results::weight,
                okr_key_results::scoring_type,
            ))
            .first::<(BigDecimal, Uuid, BigDecimal, BigDecimal, BigDecimal, String)>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();
    let (previous_value, objective_id) = match &target {
        Some((value, objective_id, ..)) => (Some(value.clone()), Some(*objective_id)),
        None => (None, None),
    };

    let bot_id = bot_for_branch(&pool, branch_id);
    let new_value = BigDecimal::try_from(req.new_value).unwrap_or_else(|_| BigDecimal::from(0));
    // The key result's badge follows its own score, so it cannot stay
    // "not_started" after a check-in moved it.
    let derived_status = target
        .as_ref()
        .map(|(_, _, start, target, weight, scoring)| {
            let input = KeyResultScoreInput::new(
                ScoringType::from_label(scoring),
                start.to_f64().unwrap_or(0.0),
                target.to_f64().unwrap_or(0.0),
                new_value.to_f64().unwrap_or(0.0),
                weight.to_f64().unwrap_or(1.0),
            );
            key_result_status_for_input(&input)
                .to_str()
                .to_string()
        });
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
        created_at: now.clone(),
        branch_id,
    };

    let record = new_checkin.clone();
    let activity_value = new_value.to_string();
    let write_time = now;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            // #3249 — an archived objective accepts no check-in, and neither do
            // the key results it owns. The refusal is a typed 409.
            if let Some(objective_id) = objective_id {
                writable_objective(conn, org_id, branch_id, objective_id)?;
            }
            diesel::insert_into(okr_checkins::table)
                .values(&new_checkin)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            match &derived_status {
                Some(status) => diesel::update(okr_key_results::table.find(key_result_id))
                    .set((
                        okr_key_results::current_value.eq(&new_value),
                        okr_key_results::status.eq(status),
                        okr_key_results::updated_at.eq(write_time.clone()),
                    ))
                    .execute(conn),
                None => diesel::update(okr_key_results::table.find(key_result_id))
                    .set((
                        okr_key_results::current_value.eq(&new_value),
                        okr_key_results::updated_at.eq(write_time.clone()),
                    ))
                    .execute(conn),
            }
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
                write_time.clone(),
            )?;
            // #3248 — the objective's score/progress and derived badge are
            // recomputed in the same transaction, so a check-in can never
            // leave a stale `progress` behind.
            if let Some(objective_id) = objective_id {
                let _ = super::recompute_objective(
                    conn,
                    &super::GradeContext {
                        org_id,
                        branch_id,
                        user_id,
                        today: write_time.date_naive(),
                    },
                    objective_id,
                )?;
            }
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Created check-in for key result: {key_result_id}");
    super::alerts_eval::evaluate_key_result_best_effort(
        &eval_pool,
        org_id,
        branch_id,
        key_result_id,
    );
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
