//! Private review-point HTTP handlers (issue #3612).
//!
//! The handlers only read identity from the authenticated session; the tenant,
//! case and actor are passed to the store, which keys every private note by
//! all three. This file is separate from `api.rs` so both remain under the
//! 450-line limit.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use super::api::{approvals, domain_error, principal, ApiResult};
use crate::ConsentService;

#[derive(Debug, Deserialize)]
pub struct NoteBody {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub decision_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct AcknowledgeBody {
    pub revision: String,
    #[serde(default)]
    pub decision_count: usize,
}

/// `GET /api/approvals/:id/review` — the caller's private review point:
/// their own note, the case revision, the comparison and the permitted
/// actions. Another reviewer's working text is never part of this response.
pub async fn review(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    let view = approvals(&service)
        .review(&caller.tenant, id, &caller.actor)
        .map_err(|e| domain_error(&e))?;
    Ok(Json(serde_json::json!({ "review": view })))
}

/// `PUT /api/approvals/:id/review/note` — saves only the caller's private
/// working note. `revision` and `decision_count` are the values the reviewer
/// had on screen; a mismatch is preserved and reported as a comparison.
pub async fn save_private_note(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<NoteBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    let view = approvals(&service)
        .save_private_note(
            &caller.tenant,
            id,
            &caller.actor,
            &body.text,
            &body.revision,
            body.decision_count,
        )
        .map_err(|e| domain_error(&e))?;
    Ok(Json(serde_json::json!({ "review": view })))
}

/// `DELETE /api/approvals/:id/review/note` — discards the caller's private
/// note without changing the case or its trail.
pub async fn clear_private_note(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    let view = approvals(&service)
        .clear_private_note(&caller.tenant, id, &caller.actor)
        .map_err(|e| domain_error(&e))?;
    Ok(Json(serde_json::json!({ "review": view })))
}

/// `POST /api/approvals/:id/review/acknowledge` — records that the reviewer
/// has seen exactly this revision and decision count. Any later peer decision
/// makes the acknowledgement stale and blocks a consequential action until the
/// comparison is reviewed again.
pub async fn acknowledge_review(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<AcknowledgeBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    let view = approvals(&service)
        .acknowledge_review(
            &caller.tenant,
            id,
            &caller.actor,
            &body.revision,
            body.decision_count,
        )
        .map_err(|e| domain_error(&e))?;
    Ok(Json(serde_json::json!({ "review": view })))
}
