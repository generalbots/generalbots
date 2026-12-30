//! #4681/#4792 — router/HTTP-level tests for `POST /api/docs/docx/story-patch`
//! through the real Axum route table, `DocUser` extractor and handlers.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use serde_json::Value;
use tower::ServiceExt;

use super::test_support::*;
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_story::package_path;
use crate::storage_docx_story::test_support::{
    assert_only_part_changed, story_package, story_package_with_body, zip_parts,
};

const STORY_PATH: &str = "/api/docs/docx/story-patch";

fn app(state: Arc<DocState>) -> Router {
    crate::configure_docs_routes().with_state(state)
}

fn post_request(path: &str, body: &str, user: Option<DocUser>) -> Request<Body> {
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

async fn response_json(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

fn story_body(doc_id: &str, para_id: &str, text: &str) -> String {
    serde_json::json!({
        "id": doc_id,
        "part": "word/document.xml",
        "para_id": para_id,
        "text": text,
    })
    .to_string()
}

#[tokio::test]
async fn router_story_patch_success_projects_contract_and_preserves_package()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let doc_id = "router-doc";
    seed_story_document(&drive, doc_id, &package, &initial_html, 4);
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let app = app(Arc::clone(&state));

    let response = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body(doc_id, "BODY_B", "Second via HTTP"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["id"], doc_id);
    assert_eq!(body["part"], "word/document.xml");
    assert_eq!(body["para_id"], "BODY_B");
    assert_eq!(body["changed"], true);
    assert_eq!(body["previous_version"], 4);
    assert_eq!(body["version"], 5);
    assert_eq!(body["docx_patch"]["re_emitted"], 1);
    assert_eq!(body["docx_patch"]["warnings"], serde_json::json!([]));

    let stored = drive
        .read(BUCKET, &package_path(ALICE, doc_id))
        .ok_or("stored package missing")?;
    let before = zip_parts(&package)?;
    let after = zip_parts(&stored)?;
    assert_only_part_changed(&before, &after, "word/document.xml");
    let document = String::from_utf8(after["word/document.xml"].clone())
        .map_err(|error| format!("document utf8: {error}"))?;
    assert!(document.contains("Second via HTTP"));

    let retry = app
        .oneshot(post_request(
            STORY_PATH,
            &story_body(doc_id, "BODY_B", "Second via HTTP"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router retry error: {error}"))?;
    let (status, body) = response_json(retry).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["changed"], false);
    assert_eq!(body["previous_version"], 5);
    assert_eq!(body["version"], 5);
    Ok(())
}

#[tokio::test]
async fn router_story_patch_rejects_unauthenticated_and_unauthorized_requests()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(
        &drive,
        "router-auth",
        &package,
        "<p>Repeated </p><p>Second</p>",
        1,
    );
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    let anonymous = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("router-auth", "BODY_B", "Edited"),
            None,
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    let intruder = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("router-auth", "BODY_B", "Edited"),
            Some(user("bob")),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(intruder).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "body: {body}");
    assert_eq!(body["code"], "docs_acl_denied");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "router-auth")),
        Some(package),
        "denied HTTP request must not write the owner's package"
    );
    Ok(())
}

#[tokio::test]
async fn router_story_patch_rejects_malformed_json_traversal_ids_and_paths()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(
        &drive,
        "router-invalid",
        &package,
        "<p>Repeated </p><p>Second</p>",
        1,
    );
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    let malformed = app
        .clone()
        .oneshot(post_request(STORY_PATH, "{", Some(user(ALICE))))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let status = malformed.status();
    assert!(
        matches!(status, StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY),
        "malformed JSON must be a client error, got {status}"
    );

    let traversal = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("../escape", "BODY_B", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(traversal).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "body: {body}");
    assert_eq!(body["code"], "docx_story_invalid_document_id");

    let reserved = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("current", "BODY_B", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    assert_eq!(reserved.status(), StatusCode::BAD_REQUEST);

    let wrong_path = app
        .oneshot(post_request(
            "/api/docs/docx/story-patch/extra",
            &story_body("router-invalid", "BODY_B", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    assert_eq!(wrong_path.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "router-invalid")),
        Some(package)
    );
    Ok(())
}

#[tokio::test]
async fn router_story_patch_projects_missing_ambiguous_and_missing_package_codes()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(
        &drive,
        "router-missing",
        &package,
        "<p>Repeated </p><p>Second</p>",
        1,
    );
    let duplicate = story_package_with_body(concat!(
        r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#
    ))?;
    seed_story_document(
        &drive,
        "router-dup",
        &duplicate,
        "<p>One</p><p>Two</p>",
        1,
    );
    seed_document(&drive, "router-no-package", None);
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let app = app(Arc::clone(&state));

    let missing = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("router-missing", "NOPE", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(missing).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "body: {body}");
    assert_eq!(body["code"], "docx_story_target_not_found");

    let ambiguous = app
        .clone()
        .oneshot(post_request(
            STORY_PATH,
            &story_body("router-dup", "DUP", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(ambiguous).await;
    assert_eq!(status, StatusCode::CONFLICT, "body: {body}");
    assert_eq!(body["code"], "docx_story_target_ambiguous");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "router-dup")),
        Some(duplicate)
    );

    let no_package = app
        .oneshot(post_request(
            STORY_PATH,
            &story_body("router-no-package", "BODY_B", "Edited"),
            Some(user(ALICE)),
        ))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(no_package).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "body: {body}");
    assert_eq!(body["code"], "docx_story_package_missing");
    Ok(())
}

#[tokio::test]
async fn router_docs_save_and_story_patch_share_auth_refusal_parity() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(
        &drive,
        "router-save-parity",
        &package,
        "<p>Repeated </p><p>Second</p>",
        1,
    );
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));
    let save_body = serde_json::json!({
        "id": "router-save-parity",
        "content": "<p>Changed</p>",
    })
    .to_string();
    let save_current = serde_json::json!({
        "id": "current",
        "content": "<p>Changed</p>",
    })
    .to_string();
    let story = story_body("router-save-parity", "BODY_B", "Edited");
    let story_current = story_body("current", "BODY_B", "Edited");

    for (path, body, current_body) in [
        ("/api/docs/save", save_body.as_str(), save_current.as_str()),
        (STORY_PATH, story.as_str(), story_current.as_str()),
    ] {
        let anonymous = app
            .clone()
            .oneshot(post_request(path, body, None))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{path} anonymous");

        let intruder = app
            .clone()
            .oneshot(post_request(path, body, Some(user("bob"))))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        let (status, value) = response_json(intruder).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {value}");
        assert_eq!(value["code"], "docs_acl_denied", "{path}");

        let malformed = app
            .clone()
            .oneshot(post_request(path, "{", Some(user(ALICE))))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        assert!(
            matches!(
                malformed.status(),
                StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
            ),
            "{path} malformed JSON must be a client error"
        );

        let reserved = app
            .clone()
            .oneshot(post_request(path, current_body, Some(user(ALICE))))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        assert_eq!(reserved.status(), StatusCode::BAD_REQUEST, "{path} current id");
    }
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "router-save-parity")),
        Some(package),
        "auth refusals must leave the package untouched"
    );
    Ok(())
}
