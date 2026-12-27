//! #3710 — the version precondition: absent keeps old callers, a stale value is
//! refused with the current revision and body, and the body is what the client
//! guard reads.

use super::*;
use crate::types_core::DocsSaveRequest;

fn request(raw: &str) -> DocsSaveRequest {
    match serde_json::from_str(raw) {
        Ok(request) => request,
        Err(error) => panic!("the save request must deserialize: {error}"),
    }
}

#[test]
fn an_old_autosave_deserializes_without_a_precondition() {
    let body = request(r#"{"id":"d-1","content":"<p>typed</p>"}"#);
    assert_eq!(body.expected_version, None);
}

#[test]
fn a_null_precondition_matches_the_old_shape() {
    // `JSON.stringify({expected_version: null})` is what a client with no base
    // revision sends; it must not be read as `0`.
    let body = request(r#"{"id":"d-1","content":"<p>x</p>","expected_version":null}"#);
    assert_eq!(body.expected_version, None);
}

#[test]
fn a_numeric_precondition_is_read_as_the_base_revision() {
    let body = request(r#"{"id":"d-1","content":"<p>x</p>","expected_version":7}"#);
    assert_eq!(body.expected_version, Some(7));
}

#[test]
fn a_block_patch_request_does_not_require_content() {
    let body = request(
        r#"{"id":"d-1","expected_version":7,"block_patch":{"ops":[{"index":0,"delete":1,"blocks":["<p>new</p>"]}]}}"#,
    );
    assert_eq!(body.content, "");
    let patch = match body.block_patch.as_ref() {
        Some(patch) => patch,
        None => panic!("block_patch must deserialize on the save request"),
    };
    assert_eq!(patch.ops.len(), 1);
    assert_eq!(patch.ops[0].index, 0);
    assert_eq!(patch.ops[0].delete, 1);
}

#[test]
fn a_fractional_precondition_is_rejected() {
    // A revision is a whole sidecar version; accepting 7.5 would silently
    // compare against nothing, so serde must fail the body.
    let parsed: Result<DocsSaveRequest, _> =
        serde_json::from_str(r#"{"id":"d-1","content":"x","expected_version":7.5}"#);
    assert!(parsed.is_err(), "a fractional version must not deserialize");
}

#[test]
fn absent_precondition_keeps_the_unconditional_write() {
    assert!(version_allows(None, 0));
    assert!(version_allows(None, 12));
}

#[test]
fn matching_precondition_allows_the_write() {
    assert!(version_allows(Some(3), 3));
}

#[test]
fn stale_precondition_is_refused() {
    assert!(!version_allows(Some(3), 4));
    assert!(!version_allows(Some(0), 1));
    assert!(!version_allows(Some(4), 0));
}

#[test]
fn sidecar_metadata_defaults_are_version_zero() {
    let missing = serde_json::json!(null);
    assert_eq!(stored_version(&missing), 0);
    assert_eq!(stored_title(&missing), None);
    assert_eq!(stored_updated_at(&missing), None);

    let meta = serde_json::json!({
        "version": 9,
        "title": "Quarterly report",
        "updated_at": "2026-12-15T09:30:00Z"
    });
    assert_eq!(stored_version(&meta), 9);
    assert_eq!(stored_title(&meta).as_deref(), Some("Quarterly report"));
    assert_eq!(stored_updated_at(&meta).as_deref(), Some("2026-12-15T09:30:00Z"));
}

#[test]
fn a_body_without_a_sidecar_is_revision_one_not_zero() {
    // Load reports an existing body with no sidecar as revision 1; the save
    // gate must see the same number or it writes a duplicate revision 1.
    let missing = serde_json::json!(null);
    assert_eq!(stored_revision(&missing, true), 1);
    assert_eq!(stored_revision(&missing, false), 0);
    assert!(version_allows(Some(1), stored_revision(&missing, true)));
    let next = stored_revision(&missing, true).saturating_add(1);
    assert_eq!(next, 2, "the migrated body must advance to revision 2");
}

#[test]
fn a_legacy_sidecar_without_a_version_matches_what_load_reports() {
    // `load_document_from_drive` reports a stored document as version 1 when
    // the sidecar predates versioning; the gate must not refuse that editor's
    // first save with a phantom mismatch.
    let legacy = serde_json::json!({"id": "d-1", "title": "Old"});
    assert_eq!(stored_version(&legacy), 1);
    assert!(version_allows(Some(1), stored_version(&legacy)));
}

#[test]
fn an_empty_sidecar_title_is_not_a_title() {
    let meta = serde_json::json!({"title": "   "});
    assert_eq!(stored_title(&meta), None);
}

#[test]
fn the_refusal_is_a_409_naming_the_current_revision_and_body() {
    let conflict = DocsVersionConflict {
        doc_id: "d-1".to_string(),
        expected_version: 3,
        current_version: 5,
        current_title: Some("Quarterly report".to_string()),
        current_content: Some("<p>other editor</p>".to_string()),
        current_updated_at: Some("2026-12-15T09:30:00Z".to_string()),
    };
    let (status, Json(body)) = conflict.clone().into_response();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "doc_save_version_conflict");
    assert_eq!(body["id"], "d-1");
    assert_eq!(body["expected_version"], 3);
    assert_eq!(body["current_version"], 5);
    assert_eq!(body["current_content"], "<p>other editor</p>");
    assert_eq!(body["current_title"], "Quarterly report");
    assert_eq!(body["current_updated_at"], "2026-12-15T09:30:00Z");
    assert_eq!(body["retry_with"]["expected_version"], 5);
}

#[test]
fn an_unreadable_current_body_is_omitted_for_the_client_to_reload() {
    let conflict = DocsVersionConflict {
        doc_id: "d-1".to_string(),
        expected_version: 1,
        current_version: 2,
        current_title: None,
        current_content: None,
        current_updated_at: None,
    };
    let body = conflict.body();
    assert_eq!(body["current_version"], 2);
    assert!(
        body.get("current_content").is_none(),
        "an unread body must not be invented: {body}"
    );
}

#[test]
fn a_storage_request_without_a_precondition_defaults_to_unconditional() {
    // The chat `docs.update` verb, imports and comments build this request
    // without touching `expected_version`; they must keep the old write.
    let request = crate::storage_save_back::SaveBackRequest::default();
    assert_eq!(request.expected_version, None);
}

#[test]
fn legacy_callers_get_a_message_instead_of_an_http_body() {
    let failed = DocsSaveError::Failed("Failed to save document: disk".to_string());
    assert_eq!(failed.into_message(), "Failed to save document: disk");

    let conflict = DocsSaveError::VersionConflict(Box::new(DocsVersionConflict {
        doc_id: "d-1".to_string(),
        expected_version: 3,
        current_version: 5,
        current_title: None,
        current_content: None,
        current_updated_at: None,
    }));
    let message = conflict.into_message();
    assert!(message.contains("expected version 3"), "{message}");
    assert!(message.contains("found 5"), "{message}");
}
