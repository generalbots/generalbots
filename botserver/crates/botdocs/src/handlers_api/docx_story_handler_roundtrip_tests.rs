//! #4681/#4792 — executable handler-level success/round-trip and refusal-code
//! parity tests for `POST /api/docs/docx/story-patch`.

use std::sync::Arc;

use axum::{http::StatusCode, Json};
use serde_json::Value;

use super::test_support::*;
use super::{error_response, handle_patch_docx_story_with_store};
use crate::docx_fidelity::StoryMapError;
use crate::docx_patch::{DocxPatchReport, DocxPatchWarning, StoryPatchError};
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_story::test_support::{
    assert_only_part_changed, story_package, zip_parts,
};
use crate::storage_docx_story::{
    doc_path, meta_path, package_path, DocxStorySaveError,
};
use crate::storage_save_version::DocsVersionConflict;

#[tokio::test]
async fn story_patch_handler_round_trip_preserves_package_and_updates_docs_copy()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "doc-roundtrip";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let store = DriveSourceStore(Arc::clone(&drive));

    let response = handle_patch_docx_story_with_store(
        &state,
        user(ALICE),
        request(doc_id, "word/document.xml", "BODY_B", "Second edited"),
        &store,
    )
    .await
    .map_err(|(status, Json(body))| format!("{status}: {body}"))?
    .0;
    assert_eq!(response.id, doc_id);
    assert!(response.changed);
    assert_eq!((response.previous_version, response.version), (4, 5));
    assert_eq!(response.docx_patch.re_emitted, 1);
    assert!(response.docx_patch.warnings.is_empty());

    let stored_package = drive
        .read(BUCKET, &package_path(ALICE, doc_id))
        .ok_or("stored package missing")?;
    let before = zip_parts(&package)?;
    let after = zip_parts(&stored_package)?;
    assert_only_part_changed(&before, &after, "word/document.xml");
    let document = String::from_utf8(after["word/document.xml"].clone())
        .map_err(|error| format!("document utf8: {error}"))?;
    assert!(document.contains("Second edited"));
    assert!(
        document.contains(r#"<w:p w14:paraId="BODY_A"><w:r><w:t xml:space="preserve">Repeated </w:t></w:r></w:p>"#),
        "sibling paragraph must stay byte-identical: {document}"
    );
    let reopened = convert_docx_to_html(&stored_package)?;
    assert!(reopened.contains("Second edited"));
    let body = String::from_utf8(
        drive
            .read(BUCKET, &doc_path(ALICE, doc_id))
            .ok_or("stored body missing")?,
    )
    .map_err(|error| format!("body utf8: {error}"))?;
    assert!(body.contains("Second edited"));
    let meta: Value = serde_json::from_slice(
        &drive
            .read(BUCKET, &meta_path(ALICE, doc_id))
            .ok_or("metadata missing")?,
    )
    .map_err(|error| format!("metadata json: {error}"))?;
    assert_eq!(meta["version"], 5);
    assert_eq!(meta["title"], "Story Report");

    // Idempotent retry of the same story edit is a no-op at the same revision.
    let noop = handle_patch_docx_story_with_store(
        &state,
        user(ALICE),
        request(doc_id, "word/document.xml", "BODY_B", "Second edited"),
        &store,
    )
    .await
    .map_err(|(status, Json(body))| format!("{status}: {body}"))?
    .0;
    assert!(!noop.changed);
    assert_eq!((noop.previous_version, noop.version), (5, 5));
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, doc_id)),
        Some(stored_package)
    );
    Ok(())
}

#[test]
fn story_patch_handler_error_codes_match_typed_contract() {
    let cases = [
        (
            DocxStorySaveError::DocumentNotFound,
            StatusCode::NOT_FOUND,
            "docx_story_document_not_found",
            None,
        ),
        (
            DocxStorySaveError::MissingPackage,
            StatusCode::NOT_FOUND,
            "docx_story_package_missing",
            None,
        ),
        (
            DocxStorySaveError::VersionConflict(Box::new(DocsVersionConflict {
                doc_id: "doc-1".to_string(),
                expected_version: 1,
                current_version: 2,
                current_title: None,
                current_content: None,
                current_updated_at: None,
            })),
            StatusCode::CONFLICT,
            "doc_save_version_conflict",
            None,
        ),
        (
            DocxStorySaveError::DriveBound {
                bucket: "bot".to_string(),
                key: "users/a/report.docx".to_string(),
            },
            StatusCode::CONFLICT,
            "docx_story_drive_bound",
            None,
        ),
        (
            DocxStorySaveError::Target(StoryPatchError::Story(
                StoryMapError::UnresolvableStory("missing".to_string()),
            )),
            StatusCode::NOT_FOUND,
            "docx_story_target_not_found",
            None,
        ),
        (
            DocxStorySaveError::Target(StoryPatchError::Story(
                StoryMapError::AmbiguousParagraphId("reused".to_string()),
            )),
            StatusCode::CONFLICT,
            "docx_story_target_ambiguous",
            None,
        ),
        (
            DocxStorySaveError::Target(StoryPatchError::UnsupportedTarget(
                "multi-line".to_string(),
            )),
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_target_unsupported",
            None,
        ),
        (
            DocxStorySaveError::Target(StoryPatchError::Package("bad zip".to_string())),
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_package_unreadable",
            None,
        ),
        (
            DocxStorySaveError::Target(StoryPatchError::PackageIntegrity(
                "other part changed".to_string(),
            )),
            StatusCode::CONFLICT,
            "docx_story_package_integrity",
            None,
        ),
        (
            DocxStorySaveError::Refused(DocxPatchReport::refused(
                DocxPatchWarning::PreservationConflict {
                    detail: "protected story boundary".to_string(),
                },
            )),
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_patch_refused",
            Some("docx_preservation_conflict"),
        ),
        (
            DocxStorySaveError::Conversion("render failed".to_string()),
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_conversion_failed",
            None,
        ),
        (
            DocxStorySaveError::Store("storage failed".to_string()),
            StatusCode::BAD_GATEWAY,
            "docx_story_storage_failed",
            None,
        ),
    ];
    for (error, status, code, warning) in cases {
        assert_eq!(error.code(), code, "{code} typed code mismatch");
        let (actual_status, Json(body)) = error_response(error);
        assert_eq!(actual_status, status, "{code} status mismatch");
        assert_eq!(body["code"], code, "{code} response code mismatch");
        if let Some(warning) = warning {
            assert_eq!(
                body["docx_patch"]["warnings"][0]["code"], warning,
                "{code} warning code mismatch"
            );
        }
    }
}
