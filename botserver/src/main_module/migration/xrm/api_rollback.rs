//! Record a rollback only against the cutover revision the operator reviewed.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::api::{audit, authorize, bad_request, conflict, Body};
use super::api_cutover::mutate_cutover;
use super::cutover::{self, CutoverDocument};
use super::ApiError;

pub async fn post_rollback(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let raw_reason = body.0.get("reason").and_then(Value::as_str).unwrap_or("");
    if raw_reason.trim().is_empty() {
        return Err(bad_request("xrm_rollback_reason_required"));
    }
    let reason: String = raw_reason.trim().chars().take(500).collect();
    let waived = body
        .0
        .get("waived")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let impact_revision = body.0.get("impact_revision").and_then(Value::as_str);
    let reviewed = body.0.get("impact_observation").and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok());
    let mut candidate = {
        let mut conn = state.conn.get()
            .map_err(|error| super::api_error_internal("rollback review pool", error))?;
        let row = super::store::load_cutover(&mut conn, ctx.job_id)
            .map_err(|error| super::api_error_internal("rollback review", error))?;
        if matches!(row.state.as_str(), "switched" | "verified") {
            cutover::check_rollback_revision(&row, impact_revision).map_err(conflict)?;
            cutover::rollback_impact(&row)
        } else {
            None
        }
    };
    if let Some(impact) = candidate.as_mut() {
        if let Some(ledger) = super::rollback_connectors::refresh(&ctx, impact).await {
            super::rollback_ledger::enrich(impact, ledger);
        }
        if reviewed != impact.observation_id {
            return Err(conflict("xrm_cutover_revision_changed"));
        }
    }
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        if matches!(row.state.as_str(), "switched" | "verified") {
            cutover::check_rollback_revision(row, impact_revision)
                .map_err(conflict)?;
        }
        let at = chrono::Utc::now().to_rfc3339();
        row.rollback = json!({
            "recorded_at": at,
            "waived": waived,
            "reason": reason,
            "state": if waived { "waived" } else { "drilled" },
        });
        if !waived {
            row.state = if matches!(row.state.as_str(), "switched" | "verified") {
                "rolled_back".to_string()
            } else {
                "drill_recorded".to_string()
            };
        }
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.rollback",
        &json!({ "waived": waived }),
    );
    Ok(Json(doc))
}
