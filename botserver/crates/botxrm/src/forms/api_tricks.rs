//! Learned-trick listing handler.

use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use bigdecimal::ToPrimitive;
use serde::Deserialize;
use serde_json::Value;

use crate::CrateState;

use super::api::{db_err, scope};
use super::tricks;

#[derive(Debug, Deserialize)]
pub struct TrickQuery {
    pub vendor: Option<String>,
    pub url: Option<String>,
    pub fingerprint: Option<String>,
}

pub(super) async fn list_tricks(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TrickQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let vendor = query.vendor.unwrap_or_else(|| "native".to_string());
    let rows = tricks::lookup(
        &mut conn,
        org_id,
        branch_id,
        &vendor,
        query.url.as_deref().unwrap_or(""),
        query.fingerprint.as_deref().unwrap_or(""),
    )
    .map_err(db_err)?;
    let views: Vec<Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "vendor": row.vendor,
                "url_pattern": row.url_pattern,
                "field_selector": row.field_selector,
                "field_label": row.field_label,
                "canonical_key": row.canonical_key,
                "action": row.action,
                "confidence": row.confidence.to_f64().unwrap_or(0.0),
                "successes": row.successes,
                "failures": row.failures,
                "last_used_at": row.last_used_at,
                "source": row.source,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "tricks": views })))
}
