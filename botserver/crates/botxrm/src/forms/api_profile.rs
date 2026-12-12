//! Canonical profile facts API.
//!
//! The autopilot scans and maps forms with these facts. Values are stored in
//! `xrm_profile_fields`; the list endpoint returns only the canonical key and
//! value, never a credential or a form submission.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde_json::Value;

use crate::CrateState;

use super::api::{db_err, scope};
use super::profile;

pub(super) async fn get_profile(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let facts = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "profile": facts })))
}

pub(super) async fn put_profile(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let object = body
        .get("values")
        .and_then(Value::as_object)
        .or_else(|| body.as_object())
        .cloned()
        .unwrap_or_default();
    let facts: HashMap<String, Value> = object.into_iter().collect();
    let written = profile::upsert(&mut conn, org_id, branch_id, &facts).map_err(db_err)?;
    let stored = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "written": written,
        "profile": stored,
    })))
}
