//! Editable sample Drive listing, content and update routes (#4244).

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use super::workday_ops::mirror_after_drive_update;
use super::workday_routes::{
    authorize_run, bad_request, forbidden, idempotency_key, not_found, parse_run_id,
    resolve_actor, unauthorized,
};
use super::workday_store::{
    self, list_drive_objects, load_drive_content, run_has_group, update_drive_object,
    DriveUpdateFailure,
};

pub async fn handle_drive_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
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
    if !workday_store::run_has_group(&run, "collaboration") {
        return (
            StatusCode::OK,
            Json(json!({"ok": true, "run_id": run.id, "enabled": false, "files": [], "folders": []})),
        )
            .into_response();
    }
    match list_drive_objects(&state.conn, run.id) {
        Ok(rows) => {
            let mut folders: Vec<String> = Vec::new();
            for row in &rows {
                if !folders.contains(&row.folder) {
                    folders.push(row.folder.clone());
                }
            }
            let files: Vec<serde_json::Value> = rows
                .iter()
                .map(|row| {
                    json!({
                        "id": row.id,
                        "path": row.path,
                        "folder": row.folder,
                        "filename": row.filename,
                        "mime_type": row.mime_type,
                        "size": row.size,
                        "sha256": row.sha256,
                        "original_sha256": row.original_sha256,
                        "version": row.version,
                        "mirrored": row.drive_mirrored
                    })
                })
                .collect();
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "run_id": run.id,
                    "enabled": true,
                    "role": actor.role(),
                    "folders": folders,
                    "files": files
                })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("sample-workday drive list failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample drive is unavailable"})),
            )
                .into_response()
        }
    }
}

#[derive(Deserialize)]
pub(super) struct DriveQuery {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    id: Option<String>,
}

pub async fn handle_drive_content(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
    Query(query): Query<DriveQuery>,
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
    if !workday_store::run_has_group(&run, "collaboration") {
        return forbidden("Collaboration samples are disabled for this run");
    }
    let identifier = query
        .id
        .as_deref()
        .or(query.path.as_deref())
        .unwrap_or("");
    if identifier.trim().is_empty() {
        return bad_request("missing_path", "path or id is required");
    }
    match load_drive_content(&state.conn, run.id, identifier) {
        Ok(Some(content)) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "run_id": run.id,
                "id": content.id,
                "path": content.path,
                "filename": content.filename,
                "mime_type": content.mime_type,
                "sha256": content.sha256,
                "version": content.version,
                "content_base64": base64::engine::general_purpose::STANDARD.encode(&content.content)
            })),
        )
            .into_response(),
        Ok(None) => not_found("sample drive file was not found"),
        Err(error) => {
            log::warn!("sample-workday drive read failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample drive is unavailable"})),
            )
                .into_response()
        }
    }
}

#[derive(Deserialize)]
pub(super) struct DriveUpdateBody {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    content_text: Option<String>,
    #[serde(default)]
    content_base64: Option<String>,
    #[serde(default)]
    cell: Option<String>,
    #[serde(default)]
    value: Option<f64>,
}

pub async fn handle_drive_update(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
    Json(body): Json<DriveUpdateBody>,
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
    if !workday_store::run_has_group(&run, "collaboration") {
        return forbidden("Collaboration samples are disabled for this run");
    }
    let identifier = body
        .id
        .as_deref()
        .or(body.path.as_deref())
        .unwrap_or("");
    if identifier.trim().is_empty() {
        return bad_request("missing_path", "path or id is required");
    }
    let raw_content = if let Some(encoded) = body.content_base64.as_deref() {
        match base64::engine::general_purpose::STANDARD.decode(encoded) {
            Ok(bytes) => Some(bytes),
            Err(_) => return bad_request("invalid_content", "content_base64 is not valid base64"),
        }
    } else {
        body.content_text.as_ref().map(|text| text.as_bytes().to_vec())
    };
    if raw_content.is_none() && body.cell.is_none() {
        return bad_request("empty_update", "content or cell update is required");
    }
    let key = idempotency_key(&headers);
    let owner_user_id = run.owner_user_id;
    match update_drive_object(
        &state.conn,
        &run,
        identifier,
        raw_content,
        body.cell.as_deref(),
        body.value,
        actor.owner_user_id(),
        actor.participant_id(),
        actor.role(),
        key.as_deref(),
    ) {
        Ok(outcome) => {
            if let Err(error) = mirror_after_drive_update(&state, &run, owner_user_id, outcome.drive.id).await {
                log::warn!("sample-workday mirror update failed: {error}");
            }
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "duplicate": outcome.duplicate,
                    "file": {
                        "id": outcome.drive.id,
                        "path": outcome.drive.path,
                        "filename": outcome.drive.filename,
                        "mime_type": outcome.drive.mime_type,
                        "sha256": outcome.drive.sha256,
                        "version": outcome.drive.version
                    },
                    "content_base64": base64::engine::general_purpose::STANDARD.encode(&outcome.drive.content)
                })),
            )
                .into_response()
        }
        Err(DriveUpdateFailure::NotFound) => not_found("sample drive file was not found"),
        Err(DriveUpdateFailure::Forbidden) => forbidden("this role cannot edit the sample file"),
        Err(DriveUpdateFailure::Invalid(message)) => bad_request("invalid_update", &message),
        Err(DriveUpdateFailure::Storage(error)) => {
            log::warn!("sample-workday drive update failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample drive update could not be saved"})),
            )
                .into_response()
        }
    }
}

