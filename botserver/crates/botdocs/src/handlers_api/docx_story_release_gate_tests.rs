//! #4721 (Q05) — handler-level release-gate tests for the Docs story-patch
//! writer: opt-in tenant allowance, tenant refusal, rollback stop and
//! invalid-config fail-closed behavior with zero storage writes on refusal.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::State;
use axum::http::{Method, Request, StatusCode};
use axum::{Json, Router};
use botsecurity_core::office_release_gates::{
    decide, OfficeFormat, OfficeOperation, ReleaseRoute, OPT_IN_TENANTS_ENV,
};
use botsecurity_core::office_release_rollout::{
    ResolvedRolloutPolicy, CONFIG_INVALID_CODE, ROLLBACK_CODE, ROLLBACK_ENV,
};
use serde_json::Value;
use tower::ServiceExt;

use super::handle_patch_docx_story;
use super::test_support::*;
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_core::remove_from_cache;
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_story::{doc_path, fingerprint_path, meta_path, package_path};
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
async fn feature_switch_off_refuses_story_patch_without_writes() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-feature-off";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let before = drive.snapshot();
    let policy = ResolvedRolloutPolicy::from_pairs(vec![
        (FEATURE.to_string(), "false".to_string()),
        (OPT_IN.to_string(), "1".to_string()),
        (OPT_IN_TENANTS_ENV.to_string(), BUCKET.to_string()),
    ]);
    let state = state_with_story_store_and_rollout(Arc::clone(&drive), policy);

    let (status, Json(body)) = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Second disabled-feature edit",
        )),
    )
    .await
    .expect_err("disabled feature switch must refuse the new writer");
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "office_release_feature_disabled");
    assert_eq!(body["fallback_allowed"], false);
    assert_eq!(body["legacy_route_available"], true);
    assert_eq!(body["legacy_route"], "/api/docs/save");
    assert_eq!(drive.snapshot(), before, "disabled feature must not write any object");
    Ok(())
}

#[tokio::test]
async fn unconfigured_story_patch_fails_closed_without_writes() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-unconfigured";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let before = drive.snapshot();
    let state = state_with_story_store(Arc::clone(&drive));

    let (status, Json(body)) = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request(
            doc_id,
            "word/document.xml",
            "BODY_B",
            "Unconfigured edit must not land",
        )),
    )
    .await
    .expect_err("unconfigured release flags must refuse the new writer");
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "office_release_feature_disabled");
    assert_eq!(body["fallback_allowed"], false);
    assert_eq!(body["legacy_route_available"], true);
    assert_eq!(body["legacy_route"], "/api/docs/save");
    assert_eq!(drive.snapshot(), before, "unconfigured refusal must not write any object");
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

fn router_app(state: Arc<DocState>) -> Router {
    crate::configure_docs_routes().with_state(state)
}

fn router_get(uri: &str, user: Option<DocUser>) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Body::empty())
        .expect("build request");
    if let Some(user) = user {
        request.extensions_mut().insert(user);
    }
    request
}

fn router_post(path: &str, body: &str, user: Option<DocUser>) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("build request");
    if let Some(user) = user {
        request.extensions_mut().insert(user);
    }
    request
}

async fn json_response(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

#[tokio::test]
async fn rollback_router_stops_new_writer_and_keeps_old_client_save_preserving_package()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "release-router-rollback";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    drive.seed(&doc_path(ALICE, doc_id), initial_html.as_bytes());
    let fingerprint_before =
        drive
            .read(BUCKET, &fingerprint_path(ALICE, doc_id))
            .ok_or("fingerprint missing")?;
    remove_from_cache(doc_id).await;
    let before = drive.snapshot();

    let policy = rollout(BUCKET, &[(ROLLBACK_ENV, "1")]);
    let state =
        state_with_story_store_and_rollout_for_router_proof(Arc::clone(&drive), policy);
    let app = router_app(Arc::clone(&state));

    let story_body = serde_json::json!({
        "id": doc_id,
        "part": "word/document.xml",
        "para_id": "BODY_B",
        "text": "Must not land under rollback",
    })
    .to_string();
    let response = app
        .clone()
        .oneshot(router_post(
            "/api/docs/docx/story-patch",
            &story_body,
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = json_response(response).await;
    assert_eq!(status, StatusCode::CONFLICT, "body: {body}");
    assert_eq!(body["code"].as_str(), Some(ROLLBACK_CODE));
    assert_eq!(body["fallback_allowed"].as_bool(), Some(false));
    assert_eq!(body["legacy_route_available"].as_bool(), Some(true));
    assert_eq!(body["legacy_route"].as_str(), Some("/api/docs/save"));
    assert_eq!(
        drive.snapshot(),
        before,
        "rollback refusal must leave every Drive object byte-identical"
    );

    let response = app
        .clone()
        .oneshot(router_get(
            &format!("/api/docs/load?id={doc_id}"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = json_response(response).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["id"].as_str(), Some(doc_id));
    assert_eq!(body["content"].as_str(), Some(initial_html.as_str()));
    assert_eq!(body["version"].as_u64(), Some(4));

    let expected_doc_path = doc_path(ALICE, doc_id);
    let expected_package_path = package_path(ALICE, doc_id);
    let old_client_body = "<p>Repeated </p><p>Second</p><p>Old client draft</p>";
    let save = serde_json::json!({
        "id": doc_id,
        "content": old_client_body,
    })
    .to_string();
    let response = app
        .oneshot(router_post("/api/docs/save", &save, Some(user(ALICE))))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = json_response(response).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["success"].as_bool(), Some(true));
    assert_eq!(
        body["target"]["path"].as_str(),
        Some(expected_doc_path.as_str())
    );
    assert_eq!(body["fidelity"].as_str(), Some("model_only"));
    assert_eq!(body["fidelity_reason"].as_str(), Some("docx_patch_refused"));
    assert_eq!(
        body["untouched_source"]["path"].as_str(),
        Some(expected_package_path.as_str())
    );

    assert_eq!(
        drive.read(BUCKET, &expected_doc_path).as_deref(),
        Some(old_client_body.as_bytes()),
        "legacy save must update the Docs copy"
    );
    assert_eq!(
        drive.read(BUCKET, &expected_package_path),
        Some(package.clone()),
        "legacy save must leave the stored DOCX package byte-identical"
    );
    assert_eq!(
        drive.read(BUCKET, &fingerprint_path(ALICE, doc_id)),
        Some(fingerprint_before),
        "a refused package refresh must not advance the fingerprint"
    );
    let metadata: Value = serde_json::from_slice(
        &drive
            .read(BUCKET, &meta_path(ALICE, doc_id))
            .ok_or("metadata missing")?,
    )
    .map_err(|error| format!("metadata json: {error}"))?;
    assert_eq!(metadata["version"].as_u64(), Some(5));

    // Cold reopen: a fresh state and a fresh parser read the preserved package
    // from Drive, never the in-process cache or the old-client body edit.
    remove_from_cache(doc_id).await;
    let cold_package = drive
        .read(BUCKET, &expected_package_path)
        .ok_or("cold package missing")?;
    assert_eq!(cold_package, package);
    let cold_html = convert_docx_to_html(&cold_package)?;
    assert_eq!(cold_html, initial_html);
    assert!(!cold_html.contains("Old client draft"));

    let cold_state = state_with_story_store_and_rollout_for_router_proof(
        Arc::clone(&drive),
        rollout(BUCKET, &[(ROLLBACK_ENV, "1")]),
    );
    let response = router_app(cold_state)
        .oneshot(router_get(
            &format!("/api/docs/load?id={doc_id}"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = json_response(response).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["version"].as_u64(), Some(5));
    assert_eq!(body["content"].as_str(), Some(old_client_body));
    Ok(())
}
