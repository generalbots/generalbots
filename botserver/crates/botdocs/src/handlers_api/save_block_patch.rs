//! #4828 — consume the compact block patch on the Docs save routes.
//!
//! #4833 added the client block diff and the all-or-nothing server patch
//! primitives, but the normal save and autosave handlers still required and
//! replaced the whole body from `content`. A virtualized editor's
//! `block_patch` payload therefore did not deserialize and every save still
//! sent the whole document. This module resolves that payload against the
//! stored document before the normal save/write-back path runs.

use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

use crate::semantic::model::BlockPatch;
use crate::state::DocState;
use crate::storage::load_document_from_drive;
use crate::storage_save_version::{versioned_block_patch, DocsSaveError};
use crate::types_core::DocsSaveRequest;

/// #2530 — byte estimate of an already-deserialized save body. A block patch
/// carries only the changed blocks, so the admission gate measures those
/// instead of charging the whole document body that is not on the wire.
pub(crate) fn request_payload_bytes(req: &DocsSaveRequest) -> u64 {
    let mut bytes = (req.content.len() as u64)
        .saturating_add(req.title.len() as u64)
        .saturating_add(req.mode.as_deref().map_or(0, str::len) as u64);
    if let Some(patch) = req.block_patch.as_ref() {
        bytes = bytes.saturating_add(16);
        for op in &patch.ops {
            bytes = bytes.saturating_add(16);
            for block in &op.blocks {
                bytes = bytes.saturating_add(block.len() as u64);
            }
        }
    }
    bytes
}

fn patch_invalid(doc_id: &str, detail: &str) -> (StatusCode, Json<Value>) {
    log::warn!("docs block patch refused for {doc_id}: {detail}");
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({
            "error": "Invalid block patch",
            "code": "doc_save_block_patch_invalid",
        })),
    )
}

/// Resolve one block patch against the stored document. Missing documents are
/// revision 0 with an empty body, matching the whole-body save contract, so a
/// patch that inserts the first block at version 0 can create one.
fn stored_patch_content(
    doc_id: &str,
    stored: Option<(&str, u64, &str, &str)>,
    expected_version: Option<u64>,
    patch: &BlockPatch,
) -> Result<String, DocsSaveError> {
    let (meta, body_exists, content) = match stored {
        Some((content, version, title, updated_at)) => (
            json!({
                "version": version,
                "title": title,
                "updated_at": updated_at,
            }),
            true,
            content,
        ),
        None => (Value::Null, false, ""),
    };
    versioned_block_patch(doc_id, &meta, body_exists, content, expected_version, patch)
        .map(|result| result.content)
}

/// Resolve the body a save request writes. Without a `block_patch` the caller
/// keeps the historical `content` (and `append`) behaviour; with one, only the
/// stored body and the versioned splice decide what is written.
pub(crate) async fn patch_content(
    state: &DocState,
    namespace: &str,
    doc_id: &str,
    req: &DocsSaveRequest,
) -> Result<String, (StatusCode, Json<Value>)> {
    let Some(patch) = req.block_patch.as_ref() else {
        return Ok(req.content.clone());
    };
    if req.mode.as_deref() == Some("append") {
        return Err(patch_invalid(
            doc_id,
            "block_patch cannot be combined with mode=append",
        ));
    }
    let stored = load_document_from_drive(state, namespace, doc_id)
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error,
                        "botdocs::save_block_patch",
                        None
                    ),
                })),
            )
        })?;
    let located = match stored.as_ref() {
        Some(doc) => {
            let updated_at = doc.updated_at.to_rfc3339();
            stored_patch_content(
                doc_id,
                Some((doc.content.as_str(), doc.version, doc.title.as_str(), updated_at.as_str())),
                req.expected_version,
                patch,
            )
        }
        None => stored_patch_content(doc_id, None, req.expected_version, patch),
    };
    located.map_err(|error| match error {
        DocsSaveError::VersionConflict(conflict) => (*conflict).into_response(),
        DocsSaveError::Failed(detail) => patch_invalid(doc_id, &detail),
    })
}

#[cfg(test)]
#[path = "save_block_patch_tests.rs"]
mod tests;
