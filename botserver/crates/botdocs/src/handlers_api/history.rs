//! Server-side per-document undo/redo (#1138).
//! The save path calls [`capture_snapshot`] BEFORE persisting, archiving the
//! previous version; `POST /api/docs/history {id, action}` walks the stacks.

use axum::{extract::State, Json};
use serde::Deserialize;
use std::sync::Arc;

use crate::state::DocState;
use crate::Document;
use axum::http::StatusCode;

#[derive(Deserialize)]
pub struct HistoryRequest {
    pub id: String,
    pub action: String,
}

/// Called by the save path BEFORE persisting the new content.
pub async fn capture_snapshot(state: &Arc<DocState>, doc_id: &str, title: &str, content: &str) {
    let now = chrono::Utc::now();
    // #4833 — build the snapshot directly instead of serializing the whole
    // body through a JSON value and parsing it back on every autosave.
    let doc = Document {
        id: doc_id.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        owner_id: String::new(),
        storage_path: String::new(),
        created_at: now,
        updated_at: now,
        collaborators: Vec::new(),
        version: 0,
        track_changes: None,
        comments: None,
        footnotes: None,
        endnotes: None,
        styles: None,
        toc: None,
        track_changes_enabled: false,
        classification: None,
    };
    let mut map = state.history.lock().await;
    let entry = map.entry(doc_id.to_string()).or_default();
    entry.capture(doc);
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

/// POST /api/docs/history { id, action: "undo" | "redo" } → restored Document.
/// 204 when there is nothing to walk.
pub async fn handle_history(
    State(state): State<Arc<DocState>>,
    Json(req): Json<HistoryRequest>,
) -> Result<Json<Document>, StatusCode> {
    let mut map = state.history.lock().await;
    let entry = map.entry(req.id.clone()).or_default();
    let restored = match req.action.as_str() {
        "undo" => entry.undo(),
        "redo" => entry.redo(),
        _ => None,
    };
    restored.map(Json).ok_or(StatusCode::NO_CONTENT)
}
