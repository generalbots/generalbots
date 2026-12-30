//! #4681/#4792 — handler-level authorization and typed refusal tests for the
//! story-scoped DOCX save route.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;

use super::test_support::*;
use super::handle_patch_docx_story;
use crate::storage_docx_story::package_path;
use crate::storage_docx_story::test_support::{
    story_package, story_package_with_body,
};

#[tokio::test]
async fn unauthorized_caller_cannot_patch_another_users_story_package() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_document(&drive, DOC, Some(&package));
    let state = state(Arc::clone(&drive));
    let outcome = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user("bob"),
        Json(request(DOC, "word/document.xml", "BODY_B", "Hijacked")),
    )
    .await
    .expect_err("another user's document must be denied");
    assert_eq!(outcome.0, StatusCode::FORBIDDEN);
    assert_eq!(outcome.1 .0["code"], "docs_acl_denied");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, DOC)),
        Some(package),
        "denied request must not write the owner's package"
    );
    Ok(())
}

#[tokio::test]
async fn authorized_owner_gets_typed_missing_and_ambiguous_refusals() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_document(&drive, "doc-missing", Some(&package));
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let missing = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-missing", "word/document.xml", "NOPE", "Edited")),
    )
    .await
    .expect_err("unknown paraId must be a typed refusal");
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    assert_eq!(missing.1 .0["code"], "docx_story_target_not_found");

    let duplicate = story_package_with_body(concat!(
        r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#
    ))?;
    seed_document(&drive, "doc-dup", Some(&duplicate));
    let ambiguous = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-dup", "word/document.xml", "DUP", "Edited")),
    )
    .await
    .expect_err("reused paraId must be a typed refusal");
    assert_eq!(ambiguous.0, StatusCode::CONFLICT);
    assert_eq!(ambiguous.1 .0["code"], "docx_story_target_ambiguous");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "doc-dup")),
        Some(duplicate),
        "ambiguous target must leave the package untouched"
    );
    Ok(())
}

#[tokio::test]
async fn authorized_owner_without_a_package_gets_missing_package_refusal() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    seed_document(&drive, "doc-no-package", None);
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let outcome = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-no-package", "word/document.xml", "BODY_B", "Edited")),
    )
    .await
    .expect_err("missing source package must be refused");
    assert_eq!(outcome.0, StatusCode::NOT_FOUND);
    assert_eq!(outcome.1 .0["code"], "docx_story_package_missing");
    Ok(())
}

#[tokio::test]
async fn invalid_targets_are_rejected_before_storage_is_read() {
    let drive = Arc::new(MemoryDrive::default());
    let state = state(drive);
    for (doc_id, part, para_id, expected_code) in [
        ("current", "word/document.xml", "BODY_B", None),
        (
            "../escape",
            "word/document.xml",
            "BODY_B",
            Some("docx_story_invalid_document_id"),
        ),
        (
            "doc",
            "",
            "BODY_B",
            Some("docx_story_target_required"),
        ),
        (
            "doc",
            "word/document.xml",
            "",
            Some("docx_story_target_required"),
        ),
    ] {
        let outcome = handle_patch_docx_story(
            State(Arc::clone(&state)),
            user(ALICE),
            Json(request(doc_id, part, para_id, "Edited")),
        )
        .await
        .expect_err("invalid target must be rejected");
        assert_eq!(outcome.0, StatusCode::BAD_REQUEST);
        if let Some(code) = expected_code {
            assert_eq!(outcome.1 .0["code"], code);
        }
    }
}
