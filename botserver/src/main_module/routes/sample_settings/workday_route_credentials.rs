//! Owner-only colleague credentials, revocation and confirmed reset (#4244).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use super::state::StoredSelection;
use super::workday_ops::{self, reset_run, run_summary, OpsError};
use super::workday_routes::{
    authorize_run, bad_request, forbidden, idempotency_key, no_store_json, not_found,
    parse_participant_id, parse_run_id, require_owner, resolve_actor, unauthorized,
};
use super::workday_store::{
    issue_credential, revoke_participant, CredentialFailure,
};

pub async fn handle_credentials(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((run_raw, participant_raw)): Path<(String, String)>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let participant_id = match parse_participant_id(&participant_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_owner(&actor) {
        return response;
    }
    let run = match authorize_run(&state, &actor, run_id) {
        Ok(run) => run,
        Err(response) => return response,
    };
    if run.status != "active" {
        return forbidden("sample run is not active");
    }
    let key = idempotency_key(&headers);
    match issue_credential(&state.conn, run_id, participant_id, key.as_deref()) {
        Ok(issue) => no_store_json(
            StatusCode::OK,
            json!({
                "ok": true,
                "participant": {
                    "id": issue.participant.id,
                    "role": issue.participant.role,
                    "display_name": issue.participant.display_name,
                    "job_title": issue.participant.job_title,
                    "email": issue.participant.email,
                    "credential_version": issue.participant.credential_version,
                    "expires_at": issue.expires_at.to_rfc3339()
                },
                "email": issue.participant.email,
                "password": issue.password,
                "expires_at": issue.expires_at.to_rfc3339(),
                "one_time_reveal": true
            }),
        ),
        Err(CredentialFailure::NotFound) => not_found("sample participant was not found"),
        Err(CredentialFailure::Replayed) => (
            StatusCode::CONFLICT,
            Json(json!({"error": "credential_replayed", "message": "This credential request was already processed. Issue a new credential to rotate it."})),
        )
            .into_response(),
        Err(CredentialFailure::Storage(error)) => {
            log::warn!("sample-workday credential issue failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "The training credential could not be issued"})),
            )
                .into_response()
        }
    }
}

pub async fn handle_revoke(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((run_raw, participant_raw)): Path<(String, String)>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let participant_id = match parse_participant_id(&participant_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_owner(&actor) {
        return response;
    }
    if let Err(response) = authorize_run(&state, &actor, run_id) {
        return response;
    }
    match revoke_participant(&state.conn, run_id, participant_id) {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({"ok": true, "participant_id": participant_id, "revoked": true})),
        )
            .into_response(),
        Ok(false) => not_found("sample participant was not found"),
        Err(error) => {
            log::warn!("sample-workday credential revoke failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "The training credential could not be revoked"})),
            )
                .into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct ResetBody {
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

pub async fn handle_reset(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
    Json(body): Json<ResetBody>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let owner_user_id = match require_owner(&actor) {
        Ok(owner) => owner,
        Err(response) => return response,
    };
    let run = match authorize_run(&state, &actor, run_id) {
        Ok(run) => run,
        Err(response) => return response,
    };
    if !body.confirm {
        return bad_request("confirmation_required", "Start over requires explicit confirmation");
    }
    if let Some(expected) = body.expected_revision {
        if expected != run.revision {
            return (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "conflict",
                    "message": "sample run revision changed",
                    "current_revision": run.revision
                })),
            )
                .into_response();
        }
    }
    match reset_run(&state, owner_user_id, &run).await {
        Ok(fresh) => {
            let groups: Vec<String> =
                serde_json::from_value(fresh.enabled_groups.clone()).unwrap_or_else(|_| Vec::new());
            let selection = StoredSelection {
                template: Some(fresh.template_id.clone()),
                groups,
                revision: fresh.revision.max(0) as u64,
                locale: Some(fresh.locale.clone()),
                last_template: Some(fresh.template_id.clone()),
            };
            workday_ops::persist_selection(&state.conn, owner_user_id, &selection);
            let summary = run_summary(&state, owner_user_id, &fresh);
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "revision": fresh.revision,
                    "run": summary,
                    "state": {
                        "template": selection.template,
                        "groups": selection.groups,
                        "revision": selection.revision,
                        "locale": selection.locale,
                        "last_template": selection.last_template
                    }
                })),
            )
                .into_response()
        }
        Err(error) => ops_error_response(error),
    }
}

fn ops_error_response(error: OpsError) -> Response {
    (
        error.status,
        Json(json!({"error": error.code, "message": error.message})),
    )
        .into_response()
}

