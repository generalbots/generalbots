//! Aggregate statistics endpoint.

use crate::schema::prepare_branch;
use crate::types::*;
use axum::{
    extract::State,
    http::HeaderMap,
    Json,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use super::error::{ApiError, ApiResult};
use super::rows::CountRow;
use super::state::{resolve_caller, FraudState};

pub async fn stats(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
) -> ApiResult<Json<FraudStats>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("stats schema", err))?;
    let branch = caller.branch;
    let total = count_sql(&mut conn, "SELECT COUNT(*) FROM fraud_events WHERE branch_id = $1", branch)
        .map_err(|err| ApiError::internal("stats total", err))?;
    let blocked = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_events WHERE action_taken = 'block' AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats blocked", err))?;
    let flagged = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_events WHERE action_taken = 'flag' AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats flagged", err))?;
    let reviewed = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_events WHERE reviewed_at IS NOT NULL AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats reviewed", err))?;
    let high_risk = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_events WHERE risk_level IN ('high','critical') AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats high_risk", err))?;
    let rules_active = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_rules WHERE is_active = true AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats rules_active", err))?;
    let false_positive = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_transactions WHERE false_positive = true AND branch_id = $1",
        branch,
    )
    .map_err(|err| ApiError::internal("stats false_positive", err))?;
    let pending_review = count_sql(
        &mut conn,
        "SELECT COUNT(*) FROM fraud_events WHERE branch_id = $1 \
         AND action_taken IN ('flag','review','block') \
         AND COALESCE(review_decision, '') NOT IN ('approve','dismiss')",
        branch,
    )
    .map_err(|err| ApiError::internal("stats pending_review", err))?;

    Ok(Json(FraudStats {
        total_events: total,
        blocked_count: blocked,
        flagged_count: flagged,
        reviewed_count: reviewed,
        high_risk_count: high_risk,
        rules_active,
        false_positive_count: false_positive,
        pending_review_count: pending_review,
    }))
}

pub fn count_sql(
    conn: &mut PgConnection,
    sql: &str,
    branch: Uuid,
) -> Result<i64, diesel::result::Error> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<CountRow>(conn)
        .map(|r| r.count)
}
