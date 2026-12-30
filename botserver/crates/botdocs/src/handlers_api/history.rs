//! Server-side per-document undo/redo (#1138).
//!
//! History is an in-memory, process-local convenience over the durable Docs
//! copy: the save/load path calls [`capture_snapshot_for_owner`] with the
//! successful revision, and `POST /api/docs/history {id, action}` walks the
//! stacks. A cold process starts empty and answers `204` honestly until the
//! document is loaded or saved again. Every restore is a local editor change,
//! never a claim that a new server revision was written.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{extract::State, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_save_version::stored_revision;
use crate::Document;

#[derive(Deserialize)]
pub struct HistoryRequest {
    pub id: String,
    pub action: String,
    /// Base revision the editor believes is stored, when known.
    #[serde(default)]
    pub expected_version: Option<u64>,
    /// Target revision for `action: "restore"`.
    #[serde(default)]
    pub version: Option<u64>,
}

fn history_key(owner_id: &str, doc_id: &str) -> String {
    if owner_id.is_empty() {
        doc_id.to_string()
    } else {
        format!("{owner_id}/{doc_id}")
    }
}

/// Called after a successful save/load with the persisted revision.
pub async fn capture_snapshot_for_owner(
    state: &Arc<DocState>,
    owner_id: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    version: u64,
) {
    let now = chrono::Utc::now();
    // #4833 — build the snapshot directly instead of serializing the whole
    // body through a JSON value and parsing it back on every autosave.
    let doc = Document {
        id: doc_id.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        owner_id: owner_id.to_string(),
        storage_path: String::new(),
        created_at: now,
        updated_at: now,
        collaborators: Vec::new(),
        version,
        track_changes: None,
        comments: None,
        footnotes: None,
        endnotes: None,
        styles: None,
        toc: None,
        track_changes_enabled: false,
        classification: None,
    };
    let key = history_key(owner_id, doc_id);
    let mut map = state.history.lock().await;
    map.entry(key).or_default().capture(doc);
}

/// Legacy/unit seam: unscoped snapshot without a persisted revision.
pub async fn capture_snapshot(state: &Arc<DocState>, doc_id: &str, title: &str, content: &str) {
    capture_snapshot_for_owner(state, "", doc_id, title, content, 0).await;
}

/// Record a successful save response: the snapshot carries the revision the
/// server actually returned. Refused saves never call this.
pub async fn record_saved_document(
    state: &Arc<DocState>,
    owner_id: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    response: &crate::DocsSaveResponse,
) {
    let version = response
        .new_version
        .as_deref()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    capture_snapshot_for_owner(state, owner_id, doc_id, title, content, version).await;
}

/// Seed the stack with the document revision the editor just loaded.
pub async fn record_loaded_document(state: &Arc<DocState>, owner_id: &str, doc: &Document) {
    capture_snapshot_for_owner(
        state,
        owner_id,
        &doc.id,
        &doc.title,
        &doc.content,
        doc.version,
    )
    .await;
}

/// Test-only fixture: builds a minimal document with the given content.
#[cfg(test)]
#[doc(hidden)]
pub fn test_document(content: &str) -> Document {
    serde_json::from_value(serde_json::json!({
        "id": "d1", "title": "T", "content": content,
        "owner_id": "", "storage_path": "",
        "created_at": chrono::Utc::now(),
        "updated_at": chrono::Utc::now()
    }))
    .expect("valid test document")
}

fn history_error(status: StatusCode, code: &str, message: &str) -> (StatusCode, Json<Value>) {
    (
        status,
        Json(json!({
            "error": message,
            "code": code,
        })),
    )
}

fn history_conflict(
    doc_id: &str,
    expected_version: u64,
    current_version: u64,
    history_version: Option<u64>,
) -> (StatusCode, Json<Value>) {
    let mut body = json!({
        "error": "The document changed since this history snapshot was recorded",
        "code": "doc_save_version_conflict",
        "id": doc_id,
        "expected_version": expected_version,
        "current_version": current_version,
        "retry_with": { "expected_version": current_version },
    });
    if let Some(version) = history_version {
        body["history_version"] = json!(version);
    }
    (StatusCode::CONFLICT, Json(body))
}

async fn stored_revision_for(state: &DocState, namespace: &str, doc_id: &str) -> Option<u64> {
    let base = get_user_docs_path(namespace);
    let meta_key = format!("{base}/{doc_id}.meta.json");
    let body_key = format!("{base}/{doc_id}.html");
    let meta = match state.drive.get_object(&state.bucket_name, &meta_key).await {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(value) => value,
            Err(_) => return None,
        },
        Err(_) => Value::Null,
    };
    let body_exists = matches!(
        state.drive.object_exists(&state.bucket_name, &body_key).await,
        Ok(true)
    );
    if meta.is_null() && !body_exists {
        return None;
    }
    Some(stored_revision(&meta, body_exists))
}

/// POST /api/docs/history { id, action: "undo" | "redo" | "restore", expected_version? }
/// → restored Document. 204 when history is empty or the requested snapshot
/// does not exist. A stale `expected_version` or stale history head is refused
/// with 409 instead of returning a snapshot that is no longer safe to apply.
pub async fn handle_history(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<HistoryRequest>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let doc_id = req.id.trim();
    if doc_id.is_empty() || doc_id == "current" {
        return Err(history_error(
            StatusCode::BAD_REQUEST,
            "docs_history_id_required",
            "A valid document id is required",
        ));
    }
    let action = req.action.trim().to_ascii_lowercase();
    if !matches!(action.as_str(), "undo" | "redo" | "restore") {
        return Err(history_error(
            StatusCode::BAD_REQUEST,
            "docs_history_invalid_action",
            "History action must be undo, redo or restore",
        ));
    }

    let own_key = history_key(user.id(), doc_id);
    let has_own = { state.history.lock().await.contains_key(&own_key) };
    let mut namespace = user.id().to_string();
    if !has_own {
        if let Some((resolved, _)) =
            super::save_prepare::save_namespace_with_stored(&state, &user, doc_id).await
        {
            namespace = resolved;
        }
    }
    let scoped_key = history_key(&namespace, doc_id);
    let legacy_key = doc_id.to_string();
    let stored_version = stored_revision_for(&state, &namespace, doc_id).await;

    let mut map = state.history.lock().await;
    let legacy_entry = map.get(&legacy_key).is_some_and(|entry| {
        entry
            .current()
            .map(|doc| doc.owner_id.is_empty())
            .unwrap_or(false)
    });
    let key = if map.contains_key(&scoped_key) {
        scoped_key
    } else if legacy_entry {
        legacy_key
    } else {
        scoped_key
    };

    if let (Some(expected), Some(current)) = (req.expected_version, stored_version) {
        if expected != current {
            let history_version = map
                .get(&key)
                .map(|entry| entry.head_version())
                .filter(|version| *version > 0);
            return Err(history_conflict(
                doc_id,
                expected,
                current,
                history_version,
            ));
        }
    }

    let Some(entry) = map.get_mut(&key) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let head_version = entry.head_version();
    if head_version > 0 {
        if let Some(current) = stored_version {
            if head_version != current {
                return Err(history_conflict(
                    doc_id,
                    req.expected_version.unwrap_or(current),
                    current,
                    Some(head_version),
                ));
            }
        }
    }

    let restored = match action.as_str() {
        "undo" => entry.undo(),
        "redo" => entry.redo(),
        "restore" => match req.version {
            Some(version) => entry.restore_version(version),
            None => entry.current(),
        },
        _ => None,
    };
    Ok(match restored {
        Some(doc) => Json(doc).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
