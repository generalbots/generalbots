//! #4721 (Q05) — handler-level release-gate tests for the Docs story-patch
//! writer: opt-in tenant allowance, tenant refusal, rollback stop and
//! invalid-config fail-closed behavior with zero storage writes on refusal.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botsecurity_core::office_release_gates::{
    decide, OfficeFormat, OfficeOperation, ReleaseRoute, OPT_IN_TENANTS_ENV,
};
use botsecurity_core::office_release_rollout::{
    ResolvedRolloutPolicy, CONFIG_INVALID_CODE, ROLLBACK_CODE, ROLLBACK_ENV,
};

use super::handle_patch_docx_story;
use super::test_support::*;
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_story::package_path;
use crate::storage_docx_story::test_support::story_package;

const FEATURE: &str = "GB_OFFICE_RELEASE_DOCS_SAVE";
const OPT_IN: &str = "GB_OFFICE_RELEASE_DOCS_SAVE_TEST_TENANTS";

fn rollout(tenant: &str, extra: &[(&str, &str)]) -> ResolvedRolloutPolicy {
    let mut pairs = vec![
        (FEATURE.to_string(), "true".to_string()),
        (OPT_IN.to_string(), "1".to_string()),
        (OPT_IN_TENANTS_ENV.to_string(), tenant.to_string()),
    ];
    for (key, value) in extra {
        pairs.push(((*key).to_string(), (*value).to_string()));
    }
    ResolvedRolloutPolicy::from_pairs(pairs)
}

#[tokio::test]
async fn opted_in_test_tenant_story_patch_is_allowed() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-allowed";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let state = state_with_story_store_and_rollout(Arc::clone(&drive), rollout(BUCKET, &[]));

    let response = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Second gated edit",
        )),
    )
    .await
    .map_err(|(status, Json(body))| format!("{status}: {body}"))?
    .0;
    assert!(response.changed);
    assert_eq!((response.previous_version, response.version), (4, 5));

    let stored = drive
        .read(BUCKET, &package_path(ALICE, doc_id))
        .ok_or("stored package missing")?;
    assert_ne!(stored, package);
    let reopened = convert_docx_to_html(&stored)?;
    assert!(reopened.contains("Second gated edit"));
    Ok(())
}

#[tokio::test]
async fn story_patch_refuses_non_opted_in_tenant_without_writes() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-wrong-tenant";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let before = drive.snapshot();
    let state =
        state_with_story_store_and_rollout(Arc::clone(&drive), rollout("tenant-other", &[]));

    let (status, Json(body)) = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Second denied edit",
        )),
    )
    .await
    .expect_err("non-opted-in tenant must be refused");
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "office_release_tenant_not_opted_in");
    assert_eq!(body["fallback_allowed"], false);
    assert_eq!(body["legacy_route_available"], true);
    assert_eq!(body["legacy_route"], "/api/docs/save");
    assert_eq!(drive.snapshot(), before, "refusal must not write any object");
    Ok(())
}

#[tokio::test]
async fn rollback_refuses_story_patch_and_keeps_legacy_route_available() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-rollback";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let before = drive.snapshot();
    let policy = rollout(BUCKET, &[(ROLLBACK_ENV, "1")]);
    assert!(decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Legacy,
        Some("docx"),
        &policy.context(Some(BUCKET)),
    )
    .write_allowed());
    let state = state_with_story_store_and_rollout(Arc::clone(&drive), policy);

    let (status, Json(body)) = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Second rolled back edit",
        )),
    )
    .await
    .expect_err("rollback must refuse the new Rust writer");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], ROLLBACK_CODE);
    assert_eq!(body["fallback_allowed"], false);
    assert_eq!(body["legacy_route_available"], true);
    assert_eq!(body["legacy_route"], "/api/docs/save");
    assert_eq!(drive.snapshot(), before, "rollback refusal must not write");
    Ok(())
}

#[tokio::test]
async fn invalid_release_config_fails_closed_without_writes() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-invalid";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let before = drive.snapshot();
    let policy = rollout(BUCKET, &[("GB_OFFICE_RELEASE_UNKNOWN_WRITER", "true")]);
    assert!(!policy.config_valid);
    let state = state_with_story_store_and_rollout(Arc::clone(&drive), policy);

    let (status, Json(body)) = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Second invalid config edit",
        )),
    )
    .await
    .expect_err("invalid rollout config must fail closed");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], CONFIG_INVALID_CODE);
    assert_eq!(body["fallback_allowed"], false);
    assert_eq!(body["legacy_route_available"], true);
    assert_eq!(body["legacy_route"], "/api/docs/save");
    assert!(!body.to_string().contains("UNKNOWN_WRITER"));
    assert_eq!(drive.snapshot(), before, "invalid config refusal must not write");
    Ok(())
}
