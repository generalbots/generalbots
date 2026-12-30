//! #4792 — read-only no-op detection for an unchanged Docs save.
//!
//! The body, sidecar metadata and sibling DOCX package must all already
//! represent the requested content/title/extras. Only then may the save return
//! without revoking links, replacing objects or bumping the revision.

use super::{DriveSaveReport, DOC_META_EXTRAS};
use crate::docx_patch::DocxPatchReport;
use crate::state::DocState;
use crate::storage_docx_source::DocxPackage;
use crate::types::Document;
use serde::de::DeserializeOwned;

// Save-test seam: the revision contract must not require a live database.
pub(super) type RevokeLinks = fn(&DocState, &str) -> Result<(), String>;

/// GHSA-7g4m-qrx4-c49j — a public Drive link resolves bytes by `(bucket, key)`,
/// not by content, so a save-back that overwrites the key must first revoke the
/// file's live links. Fail closed: the save is refused when revocation fails,
/// otherwise the link would publish the new bytes to its old audience.
pub(super) fn revoke_public_links(state: &DocState, key: &str) -> Result<(), String> {
    #[cfg(test)]
    if state.skip_public_link_revocation {
        return Ok(());
    }
    botdrive::drive_handlers::revoke_links_for_pool(&state.pool, &state.bucket_name, key)
}

pub(super) async fn read_doc_meta(state: &DocState, meta_path: &str) -> serde_json::Value {
    match state.drive.get_object(&state.bucket_name, meta_path).await {
        Ok(bytes) => String::from_utf8(bytes)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(serde_json::Value::Null),
        Err(_) => serde_json::Value::Null,
    }
}

pub(super) fn meta_field<T: DeserializeOwned>(
    meta: &serde_json::Value,
    key: &str,
) -> Option<T> {
    meta.get(key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
}

pub(super) async fn unchanged_noop_report(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    doc_path: &str,
    title: &str,
    content: &str,
    document: Option<&Document>,
    existing: &serde_json::Value,
    previous_version: u64,
) -> Option<DriveSaveReport> {
    if existing.is_null() {
        return None;
    }
    if existing.get("title").and_then(serde_json::Value::as_str) != Some(title) {
        return None;
    }
    if let Some(document) = document {
        let value = serde_json::to_value(document).ok()?;
        for key in DOC_META_EXTRAS {
            if let Some(requested) = value.get(key) {
                if existing.get(key) != Some(requested) {
                    return None;
                }
            }
        }
    }
    let stored = state
        .drive
        .get_object(&state.bucket_name, doc_path)
        .await
        .ok()?;
    if stored.as_slice() != content.as_bytes() {
        return None;
    }
    if !crate::storage_docx_source::source_noop::package_matches_content_for_state(
        state,
        user_identifier,
        doc_id,
        content,
    )
    .await
    {
        return None;
    }
    Some(DriveSaveReport {
        path: doc_path.to_string(),
        version: previous_version,
        previous_version,
        size: content.len() as u64,
        overwrote: false,
        docx: Some(DocxPackage::Preserved(DocxPatchReport::default())),
    })
}
