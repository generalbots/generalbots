//! `POST /api/goals/key-results/:id/autotask/reverse` (#3375).
//!
//! Reversal is a new audited check-in that restores the value the approved
//! outcome replaced. The original row is never edited, so the history keeps the
//! approval and its reversal next to each other.

use super::scope as outcome_scope;
use super::types::{ReverseRow, UuidRow};
use crate::goals::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use crate::goals::{recompute_objective, GradeContext};
use super::{types, CHECKIN_SOURCE_CORRECTION, CHECKIN_SOURCE_REVIEW, CHECKIN_SOURCE_REVERSAL};
use crate::goals::*;
use diesel::sql_types::{Double, Nullable, Text, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct ReverseBody {
    pub check_in_id: Uuid,
    #[serde(default)]
    pub note: Option<String>,
}

pub async fn reverse_autotask_outcome(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result): Path<Uuid>,
    Json(body): Json<ReverseBody>,
) -> Result<Json<Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let is_admin = user.is_admin();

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
        let original = diesel::sql_query(
            "SELECT previous_value::double precision AS previous_value, \
                    new_value::double precision AS new_value, source, note \
               FROM okr_checkins WHERE id = $1 AND key_result_id = $2",
        )
        .bind::<SqlUuid, _>(body.check_in_id)
        .bind::<SqlUuid, _>(key_result)
        .get_result::<ReverseRow>(&mut conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("check_in".to_string()))?;
        if original.source != CHECKIN_SOURCE_REVIEW
            && original.source != CHECKIN_SOURCE_CORRECTION
            && original.source != "auto"
        {
            return Err(GoalsError::Validation("reversal_not_allowed".to_string()));
        }
        let restore = original.previous_value.unwrap_or(0.0);
        let reversal_marker = format!("reversal-of:{}", body.check_in_id);
        let bot_id = bot_for_branch(&pool, branch_id);
        let note = match body.note.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            Some(extra) => format!("{reversal_marker} {extra}"),
            None => format!("{reversal_marker} reversal of an AutoTask outcome"),
        };
        let inserted = conn
            .transaction::<Uuid, GoalsError, _>(|conn| {
                diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
                    .bind::<Text, _>(&reversal_marker)
                    .execute(conn)
                    .map_err(|error| GoalsError::Database(error.to_string()))?;
                if outcome_scope::marker_exists(conn, key_result, &reversal_marker)?.is_some() {
                    return Err(GoalsError::Validation("already_reversed".to_string()));
                }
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
                .bind::<Nullable<Double>, _>(Some(original.new_value))
                .bind::<Double, _>(restore)
                .bind::<Text, _>(&note)
                .bind::<Text, _>(CHECKIN_SOURCE_REVERSAL)
                .get_result::<UuidRow>(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?
                .id;
                diesel::sql_query(
                    "UPDATE okr_key_results SET current_value = $2, status = $3, \
                            updated_at = NOW() WHERE id = $1",
                )
                .bind::<SqlUuid, _>(key_result)
                .bind::<Double, _>(restore)
                .bind::<Text, _>(types::status_for(&scope, restore))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
                let draft = ActivityDraft::new(
                    ActivityContext::new(org_id, bot_id, branch_id, user_id),
                    OkrActivityType::CheckInRecorded,
                )
                .key_result(key_result)
                .objective(scope.objective_id)
                .old_value(json!({ "value": original.new_value.to_string() }))
                .new_value(json!({ "value": restore.to_string() }))
                .metadata(json!({
                    "source": CHECKIN_SOURCE_REVERSAL,
                    "reversal_of": body.check_in_id,
                    "original_note": original.note.clone(),
                }));
                insert_activity(conn, draft)?;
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
            "source": CHECKIN_SOURCE_REVERSAL,
            "value": restore,
            "reversal_of": body.check_in_id,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    Ok(Json(result))
}
