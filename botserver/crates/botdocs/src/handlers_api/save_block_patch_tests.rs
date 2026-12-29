//! #4828 — server save-route integration for compact Docs block patches.

use super::{patch_content, request_payload_bytes, stored_patch_content};
use crate::semantic::model::{BlockPatch, BlockPatchOp};
use crate::storage_save_version::DocsSaveError;
use crate::types_core::DocsSaveRequest;
use crate::Document;
use axum::http::StatusCode;
use axum::Json;

fn replace_block(index: usize, html: &str) -> BlockPatch {
    BlockPatch {
        ops: vec![BlockPatchOp {
            index,
            delete: 1,
            blocks: vec![html.to_string()],
        }],
        client_revision: Some(9),
    }
}

fn insert_block(index: usize, html: &str) -> BlockPatch {
    BlockPatch {
        ops: vec![BlockPatchOp {
            index,
            delete: 0,
            blocks: vec![html.to_string()],
        }],
        client_revision: Some(1),
    }
}

fn stored_document(content: &str, version: u64) -> Document {
    serde_json::from_value(serde_json::json!({
        "id": "doc-1",
        "title": "Big",
        "content": content,
        "owner_id": "alice",
        "storage_path": "users/alice/docs/doc-1.html",
        "created_at": chrono::Utc::now(),
        "updated_at": chrono::Utc::now(),
        "version": version
    }))
    .expect("valid stored document")
}

#[test]
fn a_block_patch_request_deserializes_without_the_whole_body() {
    let raw = r#"{
        "id": "doc-1",
        "title": "Big",
        "expected_version": 7,
        "block_patch": {
            "ops": [{"index": 1501, "delete": 1, "blocks": ["<p>EDITED</p>"]}],
            "client_revision": 12
        }
    }"#;
    let request: DocsSaveRequest = match serde_json::from_str(raw) {
        Ok(request) => request,
        Err(error) => panic!("block patch request must deserialize: {error}"),
    };
    assert_eq!(request.content, "");
    assert_eq!(request.expected_version, Some(7));
    let patch = match request.block_patch.as_ref() {
        Some(patch) => patch,
        None => panic!("block_patch must be present"),
    };
    assert_eq!(patch.ops.len(), 1);
    assert_eq!(patch.ops[0].index, 1501);
    assert_eq!(patch.ops[0].delete, 1);
    assert_eq!(patch.ops[0].blocks, vec!["<p>EDITED</p>".to_string()]);
}

#[test]
fn a_whole_body_request_keeps_its_historical_shape() {
    let raw = r#"{"id":"doc-1","title":"Report","content":"<p>typed</p>"}"#;
    let request: DocsSaveRequest = match serde_json::from_str(raw) {
        Ok(request) => request,
        Err(error) => panic!("whole body request must deserialize: {error}"),
    };
    assert_eq!(request.content, "<p>typed</p>");
    assert!(request.block_patch.is_none());
}

#[test]
fn payload_bytes_charge_the_patch_blocks_not_the_stored_body() {
    let request: DocsSaveRequest = match serde_json::from_str(
        r#"{
            "id": "doc-big",
            "title": "Big",
            "expected_version": 7,
            "block_patch": {"ops": [{"index": 10, "delete": 1, "blocks": ["<p>small</p>"]}]}
        }"#,
    ) {
        Ok(request) => request,
        Err(error) => panic!("request must deserialize: {error}"),
    };
    let bytes = request_payload_bytes(&request);
    assert!(bytes < 200, "patch admission must not charge the omitted body: {bytes}");
}

#[test]
fn matching_version_splices_only_the_changed_block() {
    let stored = (
        "<h1>Title</h1><p>Old</p><p>Tail</p>",
        4_u64,
        "Report",
        "2026-12-27T00:00:00Z",
    );
    let patch = replace_block(1, "<p>New <em>text</em></p>");
    let content = match stored_patch_content("d-1", Some(stored), Some(4), &patch) {
        Ok(content) => content,
        Err(error) => panic!("matching version must apply: {error:?}"),
    };
    assert_eq!(content, "<h1>Title</h1><p>New <em>text</em></p><p>Tail</p>");
}

#[test]
fn stale_version_returns_the_docs_409_conflict_body() {
    let stored = (
        "<p>Other editor</p>",
        5_u64,
        "Report",
        "2026-12-27T00:00:00Z",
    );
    let patch = replace_block(0, "<p>Mine</p>");
    match stored_patch_content("d-1", Some(stored), Some(4), &patch) {
        Err(DocsSaveError::VersionConflict(conflict)) => {
            let (status, Json(body)) = (*conflict).into_response();
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body["code"], "doc_save_version_conflict");
            assert_eq!(body["expected_version"], 4);
            assert_eq!(body["current_version"], 5);
            assert_eq!(body["current_content"], "<p>Other editor</p>");
        }
        other => panic!("expected a version conflict, got {other:?}"),
    }
}

#[test]
fn an_out_of_range_patch_is_refused_without_touching_the_body() {
    let stored = ("<p>Only</p>", 2_u64, "Report", "2026-12-27T00:00:00Z");
    let patch = replace_block(9, "<p>Gone</p>");
    assert!(matches!(
        stored_patch_content("d-1", Some(stored), Some(2), &patch),
        Err(DocsSaveError::Failed(_))
    ));
}

#[test]
fn patch_content_uses_the_preloaded_stored_document_without_a_reload() {
    let stored = stored_document("<p>First</p><p>Old</p><p>Tail</p>", 7);
    let req: DocsSaveRequest = serde_json::from_str(
        r#"{"id":"doc-1","expected_version":7,"block_patch":{"ops":[{"index":1,"delete":1,"blocks":["<p>New</p>"]}]}}"#,
    )
    .expect("request");
    let content = patch_content("doc-1", &req, Some(&stored)).expect("patch applies to preloaded body");
    assert_eq!(content, "<p>First</p><p>New</p><p>Tail</p>");

    let stale: DocsSaveRequest = serde_json::from_str(
        r#"{"id":"doc-1","expected_version":6,"block_patch":{"ops":[{"index":1,"delete":1,"blocks":["<p>New</p>"]}]}}"#,
    )
    .expect("request");
    let (status, Json(body)) =
        patch_content("doc-1", &stale, Some(&stored)).expect_err("stale base refuses");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["current_version"], 7);
}

#[test]
fn an_empty_document_is_revision_zero_for_the_first_block_patch() {
    let patch = insert_block(0, "<p>First</p>");
    let content = match stored_patch_content("d-new", None, Some(0), &patch) {
        Ok(content) => content,
        Err(error) => panic!("revision-zero insert must apply: {error:?}"),
    };
    assert_eq!(content, "<p>First</p>");
    let refused = stored_patch_content("d-new", None, Some(1), &patch);
    assert!(matches!(refused, Err(DocsSaveError::VersionConflict(_))));
}
