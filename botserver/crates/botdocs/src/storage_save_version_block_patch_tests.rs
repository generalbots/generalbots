//! #4833 — optimistic version gate for block-aligned Docs saves.

use super::{DocsSaveError, versioned_block_patch};
use crate::semantic::model::{BlockPatch, BlockPatchOp};
use axum::{http::StatusCode, Json};
use serde_json::json;

fn replace_block(index: usize, html: &str) -> BlockPatch {
    BlockPatch {
        ops: vec![BlockPatchOp {
            index,
            delete: 1,
            blocks: vec![html.to_string()],
        }],
        client_revision: Some(12),
    }
}

#[test]
fn matching_version_applies_the_block_patch_and_advances_one_revision() -> Result<(), String> {
    let meta = json!({
        "version": 4,
        "title": "Quarterly report",
        "updated_at": "2026-12-15T09:30:00Z"
    });
    let stored = "<h1>Title</h1><p>Old</p><p>Tail</p>";
    let patch = replace_block(1, "<p>New <em>text</em></p>");
    let result = match versioned_block_patch("d-1", &meta, true, stored, Some(4), &patch) {
        Ok(result) => result,
        Err(error) => return Err(format!("matching version must apply: {error:?}")),
    };
    assert_eq!(result.previous_version, 4);
    assert_eq!(result.new_version, 5);
    assert_eq!(result.blocks, 3);
    assert_eq!(result.content, "<h1>Title</h1><p>New <em>text</em></p><p>Tail</p>");
    Ok(())
}

#[test]
fn stale_version_returns_the_existing_conflict_with_the_current_body() -> Result<(), String> {
    let meta = json!({
        "version": 5,
        "title": "Quarterly report",
        "updated_at": "2026-12-15T09:30:00Z"
    });
    let stored = "<p>Other editor</p>";
    let patch = replace_block(0, "<p>Mine</p>");
    match versioned_block_patch("d-1", &meta, true, stored, Some(4), &patch) {
        Err(DocsSaveError::VersionConflict(conflict)) => {
            let (status, Json(body)) = (*conflict).into_response();
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body["code"], "doc_save_version_conflict");
            assert_eq!(body["id"], "d-1");
            assert_eq!(body["expected_version"], 4);
            assert_eq!(body["current_version"], 5);
            assert_eq!(body["current_content"], stored);
            assert_eq!(body["current_title"], "Quarterly report");
            assert_eq!(body["current_updated_at"], "2026-12-15T09:30:00Z");
            assert_eq!(body["retry_with"]["expected_version"], 5);
            Ok(())
        }
        other => Err(format!("expected a version conflict, got {other:?}")),
    }
}

#[test]
fn legacy_body_without_sidecar_is_revision_one_and_empty_patch_is_refused() {
    let missing = json!(null);
    let stored = "<p>Legacy body</p>";
    let empty = BlockPatch::default();
    let refused = versioned_block_patch("d-legacy", &missing, true, stored, Some(1), &empty);
    assert!(matches!(refused, Err(DocsSaveError::Failed(_))));
    let stale = versioned_block_patch("d-legacy", &missing, true, stored, Some(0), &replace_block(0, "<p>X</p>"));
    assert!(matches!(
        stale,
        Err(DocsSaveError::VersionConflict(_))
    ));
}

#[test]
fn out_of_range_block_patch_is_a_safe_failure_without_writing() -> Result<(), String> {
    let meta = json!({"version": 2});
    let stored = "<p>Only</p>";
    let patch = replace_block(9, "<p>Gone</p>");
    match versioned_block_patch("d-1", &meta, true, stored, Some(2), &patch) {
        Err(DocsSaveError::Failed(message)) => {
            assert!(message.contains("Failed to apply block patch"), "{message}");
            Ok(())
        }
        other => Err(format!("expected a safe failure, got {other:?}")),
    }
}
