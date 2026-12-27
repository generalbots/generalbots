//! Router wiring and the assessment endpoint.

use crate::engine::FraudEngineError;
use crate::schema::prepare_branch;
use crate::types::*;
use crate::validation::validate_assessment;
use axum::{extract::State, http::HeaderMap, routing::get, routing::post, Json, Router};
use std::sync::Arc;

use super::error::{ApiError, ApiResult};
use super::review::review_event;
use super::reports::{generate_report, list_reports, FRAUD_REPORTS_PATH};
use super::rule_handlers::{
    add_blocklist, create_rule, list_blocklist, list_events, list_rules, remove_blocklist,
    toggle_rule,
};
use super::state::{resolve_caller, FraudState};
use super::stats::stats;
use super::transactions::{create_transaction, list_transactions};

pub fn configure_fraud_routes() -> Router<Arc<FraudState>> {
    Router::new()
        .route("/api/fraud/assess", post(assess))
        .route("/api/fraud/transactions", get(list_transactions).post(create_transaction))
        .route("/api/fraud/rules", get(list_rules).post(create_rule))
        .route("/api/fraud/rules/:id", axum::routing::put(toggle_rule))
        .route("/api/fraud/events", get(list_events))
        .route("/api/fraud/events/:id/review", post(review_event))
        .route("/api/fraud/blocklist", get(list_blocklist).post(add_blocklist))
        .route("/api/fraud/blocklist/:id", axum::routing::delete(remove_blocklist))
        .route("/api/fraud/stats", get(stats))
        .route(FRAUD_REPORTS_PATH, get(list_reports).post(generate_report))
}

async fn assess(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Json(payload): Json<FraudAssessmentRequest>,
) -> ApiResult<Json<FraudAssessmentResult>> {
    validate_assessment(&payload.event_type, &payload.entity_type, &payload.details)
        .map_err(|code| ApiError::bad_request(code, "invalid assessment payload"))?;
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("assess schema", err))?;
    let result = state
        .engine
        .assess(caller.branch, &payload)
        .await
        .map_err(|err| match err {
            FraudEngineError::Unavailable => ApiError::service_unavailable(),
            FraudEngineError::Database(err) => ApiError::internal("assess", err),
        })?;
    Ok(Json(result))
}
