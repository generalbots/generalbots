use crate::state::PaperState;
use crate::storage::{
    load_document_from_drive, save_document_to_drive_with_history,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;

use super::auth::PaperUser;
use super::handlers::{document_response, wants_json};
use super::history::{list_versions, load_version};
use super::models::Document;
use super::utils::format_error;

fn failure(headers: &HeaderMap, status: StatusCode, key: &str, message: &str) -> Response {
    if wants_json(headers) {
        (status, Json(json!({ "error_key": key, "error": message }))).into_response()
    } else {
        (status, axum::response::Html(format_error(message))).into_response()
    }
}

pub async fn handle_list_versions(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let owner = user.owner_id().to_string();
    match list_versions(&state, &owner, &id).await {
        Ok(versions) => (StatusCode::OK, Json(versions)).into_response(),
        Err(error) => {
            log::warn!("paper history list failed for {id}: {error}");
            failure(
                &headers,
                StatusCode::BAD_REQUEST,
                "paper-history-load-failed",
                "Could not load version history.",
            )
        }
    }
}

pub async fn handle_get_version(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Path((id, version)): Path<(String, String)>,
) -> Response {
    let owner = user.owner_id().to_string();
    match load_version(&state, &owner, &id, &version).await {
        Ok(Some(found)) => (StatusCode::OK, Json(found)).into_response(),
        Ok(None) => failure(
            &headers,
            StatusCode::NOT_FOUND,
            "paper-document-not-found",
            "Document version not found",
        ),
        Err(error) => {
            log::warn!("paper version load failed for {id}/{version}: {error}");
            failure(
                &headers,
                StatusCode::BAD_REQUEST,
                "paper-history-load-failed",
                "Could not load the document version.",
            )
        }
    }
}

pub async fn handle_restore_version(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Path((id, version)): Path<(String, String)>,
) -> Response {
    let owner = user.owner_id().to_string();
    let found = match load_version(&state, &owner, &id, &version).await {
        Ok(Some(found)) => found,
        Ok(None) => {
            return failure(
                &headers,
                StatusCode::NOT_FOUND,
                "paper-document-not-found",
                "Document version not found",
            )
        }
        Err(error) => {
            log::warn!("paper restore read failed for {id}/{version}: {error}");
            return failure(
                &headers,
                StatusCode::BAD_REQUEST,
                "paper-history-restore-failed",
                "Could not restore this version.",
            );
        }
    };
    match save_document_to_drive_with_history(
        &state,
        &owner,
        &id,
        &found.title,
        &found.content,
        false,
        true,
    )
    .await
    {
        Ok(path) => {
            let loaded = load_document_from_drive(&state, &owner, &id).await.ok().flatten();
            let now = Utc::now();
            let doc = loaded.unwrap_or(Document {
                id: id.clone(),
                title: found.title,
                content: found.content,
                owner_id: owner,
                storage_path: path,
                created_at: now,
                updated_at: now,
            });
            (StatusCode::OK, Json(json!({ "ok": true, "document": document_response(&doc) })))
                .into_response()
        }
        Err(error) => {
            log::error!("paper restore save failed for {id}/{version}: {error}");
            failure(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-history-restore-failed",
                "Could not restore this version.",
            )
        }
    }
}
