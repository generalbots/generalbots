//! Flagged queue review dispositions, persisted server-side with optimistic
//! revision checks so two reviewers cannot silently overwrite each other.

use crate::schema::prepare_branch;
use crate::types::ReviewDecisionRequest;
use crate::validation::{review_outcome, validate_review};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use diesel::prelude::*;
use diesel::OptionalExtension;
use std::sync::Arc;
use uuid::Uuid;

use super::error::{ApiError, ApiResult};
use super::state::{resolve_caller, FraudState};

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct EventStateRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    entity_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    entity_type: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    review_revision: i32,
}

pub async fn review_event(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(payload): Json<ReviewDecisionRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let decision = payload.decision.trim().to_ascii_lowercase();
    let reason = payload.reason.trim().to_string();
    validate_review(&decision, &reason)
        .map_err(|code| ApiError::bad_request(code, "invalid review decision"))?;

    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("review_event schema", err))?;

    let current = diesel::sql_query(
        "SELECT entity_id, entity_type, review_revision \
         FROM fraud_events WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .get_result::<EventStateRow>(&mut conn)
    .optional()
    .map_err(|err| ApiError::internal("review_event lookup", err))?
    .ok_or_else(ApiError::not_found)?;

    if payload
        .base_revision
        .is_some_and(|base_revision| base_revision != current.review_revision)
    {
        return Err(ApiError::conflict(
            "review_conflict",
            "another reviewer changed this decision",
        ));
    }

    let (tx_status, false_positive, action_taken) = review_outcome(&decision);
    let reviewed_by = caller.user_id;
    let changed = diesel::sql_query(
        "UPDATE fraud_events SET review_decision = $1, review_reason = $2, reviewed_by = $3, \
         reviewed_at = NOW(), review_revision = review_revision + 1, false_positive = $4, \
         action_taken = $5 \
         WHERE id = $6 AND branch_id = $7 AND review_revision = $8",
    )
    .bind::<diesel::sql_types::Text, _>(&decision)
    .bind::<diesel::sql_types::Text, _>(&reason)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(reviewed_by)
    .bind::<diesel::sql_types::Bool, _>(false_positive)
    .bind::<diesel::sql_types::Text, _>(action_taken)
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .bind::<diesel::sql_types::Integer, _>(current.review_revision)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("review_event update", err))?;
    if changed == 0 {
        return Err(ApiError::conflict(
            "review_conflict",
            "another reviewer changed this decision",
        ));
    }

    if current.entity_type == "transaction" {
        let changed_tx = diesel::sql_query(
            "UPDATE fraud_transactions SET status = $1, false_positive = $2, action_taken = $3, \
             reviewed_at = NOW(), reviewed_by = $4 \
             WHERE id = $5 AND branch_id = $6",
        )
        .bind::<diesel::sql_types::Text, _>(tx_status)
        .bind::<diesel::sql_types::Bool, _>(false_positive)
        .bind::<diesel::sql_types::Text, _>(action_taken)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(reviewed_by)
        .bind::<diesel::sql_types::Uuid, _>(current.entity_id)
        .bind::<diesel::sql_types::Uuid, _>(caller.branch)
        .execute(&mut conn)
        .map_err(|err| ApiError::internal("review_event transaction", err))?;
        if changed_tx == 0 {
            log::warn!(
                "fraud review {id} updated event but transaction {} was not found",
                current.entity_id
            );
        }
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "id": id,
        "decision": decision,
        "reason": reason,
        "reviewed_at": chrono::Utc::now(),
        "review_revision": current.review_revision + 1,
        "false_positive": false_positive,
        "transaction_status": tx_status,
        "action_taken": action_taken,
    })))
}
