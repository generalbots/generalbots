//! `GET /api/approvals/:id/revision` — the exact document revision bound to
//! one approval, together with the route it belongs to (issue #3476).
//!
//! The handler reuses the approvals identity/tenant resolution so a revision
//! can never be read across tenants, and returns no storage detail.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use std::sync::Arc;
use uuid::Uuid;

use super::api::{approvals, principal};
use super::errors::{domain_error, ApiResult};
use crate::ConsentService;

pub async fn get_revision(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    let view = approvals(&service)
        .revision(&caller.tenant, id, &caller.actor)
        .map_err(|e| domain_error(&e))?;
    Ok(Json(serde_json::json!({ "revision": view })))
}
