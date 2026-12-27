//! Typed sample record listing and workflow transition routes (#4244).

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use super::workday_routes::{
    authorize_run, bad_request, forbidden, idempotency_key, not_found, parse_run_id,
    resolve_actor, unauthorized,
};
use super::workday_store::{
    list_records_for_actor, transition_record, TransitionFailure,
};

#[derive(Deserialize)]
pub struct RecordsQuery {
    #[serde(default)]
    pub app: Option<String>,
}

pub async fn handle_records(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
    Query(query): Query<RecordsQuery>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let run = match authorize_run(&state, &actor, run_id) {
        Ok(run) => run,
        Err(response) => return response,
    };
    let groups: Vec<String> =
        serde_json::from_value(run.enabled_groups.clone()).unwrap_or_else(|_| Vec::new());
    match list_records_for_actor(
        &state.conn,
        run.id,
        &groups,
        query.app.as_deref(),
        actor.role(),
        actor.participant_id(),
        actor.email(),
    ) {
        Ok(rows) => {
            let records: Vec<serde_json::Value> = rows
                .iter()
                .map(|row| {
                    json!({
                        "id": row.id,
                        "app_id": row.app_id,
                        "group_id": row.group_id,
                        "key": row.record_key,
                        "record_type": row.record_type,
                        "payload": row.payload,
                        "owner_participant_id": row.owner_participant_id,
                        "version": row.version,
                        "updated_at": row.updated_at.to_rfc3339()
                    })
                })
                .collect();
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "run_id": run.id,
                    "revision": run.revision,
                    "role": actor.role(),
                    "count": records.len(),
                    "records": records
                })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("sample-workday records failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample records are unavailable"})),
            )
                .into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct TransitionBody {
    pub action: String,
    #[serde(default)]
    pub comment: String,
}

pub async fn handle_transition(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((run_raw, record_key)): Path<(String, String)>,
    Json(body): Json<TransitionBody>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let run = match authorize_run(&state, &actor, run_id) {
        Ok(run) => run,
        Err(response) => return response,
    };
    if run.status != "active" {
        return forbidden("sample run is not active");
    }
    let key = idempotency_key(&headers);
    match transition_record(
        &state.conn,
        &run,
        &record_key,
        actor.role(),
        actor.owner_user_id(),
        actor.participant_id(),
        actor.email(),
        body.action.trim(),
        body.comment.trim(),
        key.as_deref(),
    ) {
        Ok(outcome) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "duplicate": outcome.duplicate,
                "record": {
                    "id": outcome.record.id,
                    "app_id": outcome.record.app_id,
                    "key": outcome.record.record_key,
                    "record_type": outcome.record.record_type,
                    "payload": outcome.record.payload,
                    "version": outcome.record.version
                }
            })),
        )
            .into_response(),
        Err(TransitionFailure::NotFound) => not_found("sample record was not found"),
        Err(TransitionFailure::Forbidden) => forbidden("this role cannot take that review action"),
        Err(TransitionFailure::Invalid(message)) => bad_request("invalid_transition", &message),
        Err(TransitionFailure::Storage(error)) => {
            log::warn!("sample-workday transition failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample transition could not be saved"})),
            )
                .into_response()
        }
    }
}

