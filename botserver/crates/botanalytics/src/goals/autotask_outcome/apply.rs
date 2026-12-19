//! `POST /api/goals/key-results/:id/autotask/apply` (#3375).

use super::scope as outcome_scope;
use super::types::{CheckpointJoinRow, CurrentRow, UuidRow};
use crate::goals::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use crate::goals::{recompute_objective, GradeContext};
use super::{marker, types, CHECKIN_SOURCE_CORRECTION, CHECKIN_SOURCE_REVIEW};
use crate::goals::*;
use diesel::sql_types::{BigInt, Double, Nullable, Text, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct ApplyBody {
    pub run_id: String,
    pub slot: i64,
    /// A corrected number shown to the owner; omitted or equal to the measured
    /// value approves the measurement as-is.
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Persists one confirmed outcome as a check-in, idempotent per `(run, slot)`.
pub async fn apply_autotask_outcome(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result): Path<Uuid>,
    Json(body): Json<ApplyBody>,
) -> Result<Json<Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let requested_run = body.run_id.trim();
    if requested_run.is_empty() {
        return Err(GoalsError::Validation("run_required".to_string()));
    }
    // Canonicalize the UUID so a replayed approval with different casing or
    // braces derives the same `goal-run:<run>:<slot>` marker (#3375).
    let run_id = requested_run
        .parse::<Uuid>()
        .map_err(|_| GoalsError::Validation("invalid_run_id".to_string()))?
        .to_string();
    let marker_text = marker(&run_id, body.slot);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = outcome_scope::load_scope(&mut conn, org_id, branch_id, key_result)?
            .ok_or_else(|| GoalsError::NotFound(key_result.to_string()))?;
        if scope.archived_at.is_some() {
            return Err(GoalsError::ArchivedReadOnly {
                objective_id: scope.objective_id,
            });
        }
        if !types::can_apply(&scope, user_id, is_admin) {
            return Err(GoalsError::Forbidden("review_not_authorized".to_string()));
        }
        let checkpoint = diesel::sql_query(
            "SELECT c.outcome, c.value::double precision AS value, c.output, c.finished_at, \
                    c.checkin_source, r.objective_id \
               FROM goal_run_checkpoints c JOIN goal_runs r ON r.id = c.run_id \
              WHERE c.run_id = $1::uuid AND c.slot = $2 AND r.key_result_id = $3",
        )
        .bind::<Text, _>(&run_id)
        .bind::<BigInt, _>(body.slot)
        .bind::<SqlUuid, _>(key_result)
        .get_result::<CheckpointJoinRow>(&mut conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("checkpoint".to_string()))?;
        if checkpoint.objective_id != scope.objective_id {
            return Err(GoalsError::Forbidden("cross_objective_run".to_string()));
        }
        if checkpoint.outcome != "succeeded" || checkpoint.finished_at.is_none() {
            return Err(GoalsError::Validation("checkpoint_not_confirmed".to_string()));
        }
        if checkpoint.checkin_source.is_some() {
            return Err(GoalsError::Validation("already_applied".to_string()));
        }
        let measured = checkpoint
            .value
            .ok_or_else(|| GoalsError::Validation("no_measured_value".to_string()))?;
        let new_value = body.value.unwrap_or(measured);
        if !new_value.is_finite() {
            return Err(GoalsError::Validation("invalid_value".to_string()));
        }
        // Sending the measured number back is an approval, not a correction;
        // only a value that differs is audited as `review_correction` (#3375).
        let corrected = new_value != measured;
        let output = checkpoint
            .output
            .clone()
            .unwrap_or_default()
            .chars()
            .take(400)
            .collect::<String>();
        let note = match body.note.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            Some(extra) => format!("{marker_text} reviewed: {extra}"),
            None => format!("{marker_text} reviewed AutoTask outcome: {output}"),
        };
        let bot_id = bot_for_branch(&pool, branch_id);
        let source = if corrected {
            CHECKIN_SOURCE_CORRECTION
        } else {
            CHECKIN_SOURCE_REVIEW
        };
        let inserted = conn
            .transaction::<Uuid, GoalsError, _>(|conn| {
                diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
                    .bind::<Text, _>(&marker_text)
                    .execute(conn)
                    .map_err(|error| GoalsError::Database(error.to_string()))?;
                if outcome_scope::marker_exists(conn, key_result, &marker_text)?.is_some() {
                    return Err(GoalsError::Validation("already_applied".to_string()));
                }
                let current = diesel::sql_query(
                    "SELECT current_value::double precision AS current_value \
                       FROM okr_key_results WHERE id = $1",
                )
                .bind::<SqlUuid, _>(key_result)
                .get_result::<CurrentRow>(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?
                .current_value;
                let id = diesel::sql_query(
                    "INSERT INTO okr_checkins \
                        (org_id, branch_id, bot_id, key_result_id, user_id, previous_value, \
                         new_value, note, source, commitment_revision) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                             COALESCE((SELECT MAX(revision) FROM okr_commitment_revisions \
                                       WHERE key_result_id = $4 AND status = 'approved'), 0)) \
                     RETURNING id",
                )
                .bind::<SqlUuid, _>(org_id)
                .bind::<SqlUuid, _>(branch_id)
                .bind::<SqlUuid, _>(bot_id)
                .bind::<SqlUuid, _>(key_result)
                .bind::<SqlUuid, _>(user_id)
                .bind::<Nullable<Double>, _>(Some(current))
                .bind::<Double, _>(new_value)
                .bind::<Text, _>(&note)
                .bind::<Text, _>(source)
                .get_result::<UuidRow>(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?
                .id;
                // The ledger slot owns the applied state too, so a proposal
                // cannot come back after the note scrolls out of the history
                // window and the pre-check above keeps answering `already_applied` (#3375).
                diesel::sql_query(
                    "UPDATE goal_run_checkpoints SET checkin_source = $3 \
                      WHERE run_id = $1::uuid AND slot = $2",
                )
                .bind::<Text, _>(&run_id)
                .bind::<BigInt, _>(body.slot)
                .bind::<Text, _>(source)
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
                diesel::sql_query(
                    "UPDATE okr_key_results SET current_value = $2, status = $3, \
                            updated_at = NOW() WHERE id = $1",
                )
                .bind::<SqlUuid, _>(key_result)
                .bind::<Double, _>(new_value)
                .bind::<Text, _>(types::status_for(&scope, new_value))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
                let draft = ActivityDraft::new(
                    ActivityContext::new(org_id, bot_id, branch_id, user_id),
                    OkrActivityType::CheckInRecorded,
                )
                .key_result(key_result)
                .objective(scope.objective_id)
                .old_value(json!({ "value": current.to_string() }))
                .new_value(json!({ "value": new_value.to_string() }))
                .metadata(json!({
                    "source": source,
                    "run_id": run_id.clone(),
                    "slot": body.slot,
                    "corrected": corrected,
                    "evidence": output.clone(),
                }));
                insert_activity(conn, draft)?;
                // The objective's score/progress is recomputed in the same
                // transaction as the key result it derives from.
                recompute_objective(
                    conn,
                    &GradeContext {
                        org_id,
                        branch_id,
                        user_id,
                        today: Utc::now().date_naive(),
                    },
                    scope.objective_id,
                )?;
                Ok(id)
            })?;
        Ok::<_, GoalsError>(json!({
            "check_in_id": inserted,
            "source": source,
            "value": new_value,
            "confirmed_outcome": true,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    Ok(Json(result))
}
