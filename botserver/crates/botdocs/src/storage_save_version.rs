//! #3710 — optional optimistic concurrency for whole-document Docs saves.
//!
//! The editor sends the whole article on every autosave. Before this gate two
//! editors saving the same document simply replaced one another. A caller may
//! now send `expected_version` — the sidecar `version` it loaded — and the save
//! is written only when the stored version still matches it. A stale value is
//! refused with `409` and the current revision, so the client can merge that
//! body and retry instead of silently losing the other editor's paragraph.
//!
//! An absent `expected_version` keeps the historical unconditional write: old
//! callers (the chat `docs.update` verb, imports, comments) never send it and
//! must keep working unchanged.
//!
//! The gate is honest about its limit: the object store has no compare-and-set
//! over HTTP, so this is check-then-write serialized per document inside this
//! process. Two replicas writing the same document at the same instant are not
//! ordered by it; the version still moves forward, and the next stale save is
//! refused. A store-level `If-Match` is the only way to close that window and
//! is not implemented here.

use axum::{http::StatusCode, Json};
use serde_json::{Value, json};

use crate::semantic::model::{BlockPatch, BlockPatchResult};
use crate::semantic::patch::apply_block_patch;

/// The sidecar version of a stored document. A missing sidecar is version 0:
/// nothing has been written yet, so only `expected_version: 0` may create it.
/// A sidecar written before versioning existed has no field but is still a
/// document, and `load_document_from_drive` reports it as version 1; this
/// helper must agree or the first save of a legacy document would be refused.
pub fn stored_version(meta: &Value) -> u64 {
    if meta.is_null() {
        return 0;
    }
    meta.get("version").and_then(Value::as_u64).unwrap_or(1)
}

/// The durable revision a save must compare against.
///
/// `stored_version` alone is wrong for a body whose sidecar is missing: the
/// body exists, `load_document_from_drive` reports it as revision 1, and a save
/// that treated it as revision 0 would write a second revision 1. The caller
/// passes whether the body object exists so load and save agree on one
/// revision before the write.
pub fn stored_revision(meta: &Value, body_exists: bool) -> u64 {
    if meta.is_null() {
        return if body_exists { 1 } else { 0 };
    }
    stored_version(meta)
}

/// The stored title, when the sidecar carries a non-empty one.
pub fn stored_title(meta: &Value) -> Option<String> {
    meta.get("title")
        .and_then(Value::as_str)
        .filter(|title| !title.trim().is_empty())
        .map(str::to_string)
}

/// The stored `updated_at` stamp, echoed on a refusal for diagnostics.
pub fn stored_updated_at(meta: &Value) -> Option<String> {
    meta.get("updated_at")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// May this save proceed? An absent precondition always may (old callers).
pub fn version_allows(expected_version: Option<u64>, stored_version: u64) -> bool {
    match expected_version {
        Some(expected) => expected == stored_version,
        None => true,
    }
}

/// A save whose `expected_version` no longer matches the stored document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocsVersionConflict {
    pub doc_id: String,
    pub expected_version: u64,
    pub current_version: u64,
    /// Read from the current sidecar, so the client can keep it too.
    pub current_title: Option<String>,
    /// The body the save refused to overwrite. Absent only when the current
    /// body could not be read; the client then reloads it by id.
    pub current_content: Option<String>,
    pub current_updated_at: Option<String>,
}

impl DocsVersionConflict {
    /// Stable machine code for the editor and the API docs.
    pub fn code(&self) -> &'static str {
        "doc_save_version_conflict"
    }

    /// Machine-built sentence; the UI maps the code, it never needs this text.
    pub fn message(&self) -> &'static str {
        "The document changed since you loaded it"
    }

    /// JSON body. `current_version`/`current_content` are the flat fields the
    /// #3710 conflict guard reads to merge and retry; the rest is metadata.
    pub fn body(&self) -> Value {
        let mut body = json!({
            "error": self.message(),
            "code": self.code(),
            "id": self.doc_id,
            "expected_version": self.expected_version,
            "current_version": self.current_version,
            "retry_with": { "expected_version": self.current_version },
        });
        if let Some(title) = &self.current_title {
            body["current_title"] = json!(title);
        }
        if let Some(content) = &self.current_content {
            body["current_content"] = json!(content);
        }
        if let Some(updated_at) = &self.current_updated_at {
            body["current_updated_at"] = json!(updated_at);
        }
        body
    }

    /// HTTP 409 for the axum handler.
    pub fn into_response(self) -> (StatusCode, Json<Value>) {
        (StatusCode::CONFLICT, Json(self.body()))
    }
}

/// Why a Docs-copy write did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocsSaveError {
    /// #3710 — the caller's base revision was stale; nothing was written.
    VersionConflict(Box<DocsVersionConflict>),
    /// Any other storage failure, already a human-readable message.
    Failed(String),
}

impl DocsSaveError {
    /// Legacy callers only understand a string; keep their error path intact.
    pub fn into_message(self) -> String {
        match self {
            Self::VersionConflict(conflict) => format!(
                "Failed to save document: expected version {}, found {}",
                conflict.expected_version, conflict.current_version
            ),
            Self::Failed(message) => message,
        }
    }
}

/// #4833 — apply a small block-aligned save to the stored body only when the
/// caller's base revision still matches the sidecar. A stale patch is refused
/// with the same `DocsVersionConflict` body as a whole-document save, so the
/// existing 409 merge path keeps working; a valid patch advances the version
/// by one and leaves every untouched block byte-identical.
pub fn versioned_block_patch(
    doc_id: &str,
    meta: &Value,
    body_exists: bool,
    stored_content: &str,
    expected_version: Option<u64>,
    patch: &BlockPatch,
) -> Result<BlockPatchResult, DocsSaveError> {
    let previous_version = stored_revision(meta, body_exists);
    if !version_allows(expected_version, previous_version) {
        return Err(DocsSaveError::VersionConflict(Box::new(
            DocsVersionConflict {
                doc_id: doc_id.to_string(),
                expected_version: expected_version.unwrap_or(previous_version),
                current_version: previous_version,
                current_title: stored_title(meta),
                current_content: Some(stored_content.to_string()),
                current_updated_at: stored_updated_at(meta),
            },
        )));
    }
    apply_block_patch(
        stored_content,
        previous_version,
        previous_version,
        patch,
    )
    .map_err(|error| DocsSaveError::Failed(format!("Failed to apply block patch: {error}")))
}

#[cfg(test)]
#[path = "storage_save_version_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "storage_save_version_block_patch_tests.rs"]
mod block_patch_tests;
