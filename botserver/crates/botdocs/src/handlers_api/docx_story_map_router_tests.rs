//! #4681/#4792 — router/HTTP-level tests for `GET /api/docs/docx/stories`.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::{Json, Router};
use serde_json::Value;
use tower::ServiceExt;

use super::error_response;
use crate::auth::DocUser;
use crate::handlers_api::docx_story::test_support::*;
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_docx_story::test_support::story_package;
use crate::storage_docx_story::{doc_path, fingerprint_path, meta_path, package_path};
use crate::storage_docx_story_map::DocxStoryMapError;

const STORIES_PATH: &str = "/api/docs/docx/stories";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

fn app(state: Arc<DocState>) -> Router {
    crate::configure_docs_routes().with_state(state)
}

fn get_request(doc_id: Option<&str>, user: Option<DocUser>) -> Request<Body> {
    let uri = match doc_id {
        Some(id) => format!("{STORIES_PATH}?id={id}"),
        None => STORIES_PATH.to_string(),
    };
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

async fn response_json(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

fn story_package_with_notes() -> Result<Vec<u8>, String> {
    let base = story_package()?;
    let footnotes = format!(
        concat!(
            r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14_NS}"><w:footnote w:id="2">"#,
            r#"<w:p w14:paraId="FN_ONCE"><w:r><w:t>Footnote text</w:t></w:r></w:p>"#,
            r#"</w:footnote></w:footnotes>"#
        ),
        W14_NS = W14_NS
    );
    let endnotes = format!(
        concat!(
            r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14_NS}"><w:endnote w:id="3">"#,
            r#"<w:p w14:paraId="EN_ONCE"><w:r><w:t>Endnote text</w:t></w:r></w:p>"#,
            r#"</w:endnote></w:endnotes>"#
        ),
        W14_NS = W14_NS
    );
    let mut edits = botcore::office_zip::PackageEdits::new();
    edits.put("word/footnotes.xml", footnotes.into_bytes());
    edits.add("word/endnotes.xml", endnotes.into_bytes());
    botcore::office_zip::rewrite_package_editing(&base, &edits)
}

fn find_node<'a>(body: &'a Value, part: &str, para_id: &str) -> Option<&'a Value> {
    body["nodes"].as_array()?.iter().find(|node| {
        node["handle"]["part"] == part && node["handle"]["paragraph_id"] == para_id
    })
}

#[tokio::test]
async fn router_story_map_returns_all_story_handles_boundaries_and_protected_status()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package_with_notes()?;
    let initial_html = "<p>Repeated </p><p>Second</p>";
    let doc_id = "map-doc";
    seed_story_document(&drive, doc_id, &package, initial_html, 4);
    let before_body = drive.read(BUCKET, &doc_path(ALICE, doc_id));
    let before_meta = drive.read(BUCKET, &meta_path(ALICE, doc_id));
    let before_package = drive.read(BUCKET, &package_path(ALICE, doc_id));
    let before_fingerprint = drive.read(BUCKET, &fingerprint_path(ALICE, doc_id));
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    let response = app
        .oneshot(get_request(Some(doc_id), Some(user(ALICE))))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["id"], doc_id);
    assert_eq!(body["version"], 4);
    assert!(body["protected_node_count"].as_u64().unwrap_or(0) >= 1);

    let stories = body["stories"].as_array().ok_or("stories array missing")?;
    for (part, story) in [
        ("word/document.xml", "document"),
        ("word/header1.xml", "header"),
        ("word/footer1.xml", "footer"),
        ("word/footnotes.xml", "footnote"),
        ("word/endnotes.xml", "endnote"),
    ] {
        assert!(
            stories
                .iter()
                .any(|entry| entry["part"] == part && entry["story"] == story),
            "missing {part}/{story} in stories: {stories:?}"
        );
    }
    let document_summary = stories
        .iter()
        .find(|entry| entry["part"] == "word/document.xml")
        .ok_or("document summary missing")?;
    assert!(document_summary["paragraph_count"].as_u64().unwrap_or(0) >= 2);
    assert!(
        document_summary["editable_paragraph_count"]
            .as_u64()
            .unwrap_or(0)
            >= 2
    );

    let body_a = find_node(&body, "word/document.xml", "BODY_A").ok_or("BODY_A handle missing")?;
    assert_eq!(body_a["handle"]["story"], "document");
    assert_eq!(body_a["handle"]["kind"], "paragraph");
    assert_eq!(body_a["editable"], true);
    assert_eq!(
        body_a["handle"]["path"],
        serde_json::json!([]),
        "a root-level paragraph has no structural ancestors"
    );
    let body_b = find_node(&body, "word/document.xml", "BODY_B").ok_or("BODY_B handle missing")?;
    assert_eq!(body_b["handle"]["story"], "document");
    let header = find_node(&body, "word/header1.xml", "HDR_ONCE")
        .ok_or("header paragraph handle missing")?;
    assert_eq!(header["handle"]["story"], "header");
    assert_eq!(header["editable"], true);
    let footnote = find_node(&body, "word/footnotes.xml", "FN_ONCE")
        .ok_or("footnote paragraph handle missing")?;
    assert_eq!(footnote["handle"]["story"], "footnote");
    let endnote = find_node(&body, "word/endnotes.xml", "EN_ONCE")
        .ok_or("endnote paragraph handle missing")?;
    assert_eq!(endnote["handle"]["story"], "endnote");

    let boundaries = body["boundaries"].as_array().ok_or("boundaries missing")?;
    assert!(
        boundaries.iter().any(|boundary| {
            boundary["part"] == "word/header1.xml"
                && boundary["kind"] == "field"
                && boundary["protected"] == true
        }),
        "protected field boundary missing: {boundaries:?}"
    );
    assert!(
        body["nodes"].as_array().is_some_and(|nodes| nodes
            .iter()
            .any(|node| node["handle"]["part"] == "word/header1.xml"
                && node["editable"] == false)),
        "protected field node must be marked non-editable"
    );

    assert_eq!(drive.read(BUCKET, &doc_path(ALICE, doc_id)), before_body);
    assert_eq!(drive.read(BUCKET, &meta_path(ALICE, doc_id)), before_meta);
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, doc_id)),
        before_package,
        "read-only story map must not rewrite the package"
    );
    assert_eq!(
        drive.read(BUCKET, &fingerprint_path(ALICE, doc_id)),
        before_fingerprint
    );
    Ok(())
}

#[tokio::test]
async fn router_story_map_requires_authentication_and_document_access() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(&drive, "map-auth", &package, "<p>Repeated </p><p>Second</p>", 1);
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    let anonymous = app
        .clone()
        .oneshot(get_request(Some("map-auth"), None))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    let intruder = app
        .oneshot(get_request(Some("map-auth"), Some(user("bob"))))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(intruder).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "body: {body}");
    assert_eq!(body["code"], "docs_acl_denied");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "map-auth")),
        Some(package)
    );
    Ok(())
}

#[tokio::test]
async fn router_story_map_rejects_invalid_ids_and_unknown_paths() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_story_document(&drive, "map-invalid", &package, "<p>Repeated </p><p>Second</p>", 1);
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    for (doc_id, expected_code) in [
        (None, Some("docx_story_invalid_document_id")),
        (Some("../escape"), Some("docx_story_invalid_document_id")),
        (Some("current"), None),
    ] {
        let response = app
            .clone()
            .oneshot(get_request(doc_id, Some(user(ALICE))))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        let (status, body) = response_json(response).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "id {doc_id:?}: {body}");
        if let Some(code) = expected_code {
            assert_eq!(body["code"], code, "id {doc_id:?}");
        }
    }

    let mut request = Request::builder()
        .method(Method::GET)
        .uri("/api/docs/docx/stories/extra?id=map-invalid")
        .body(Body::empty())
        .expect("build request");
    request.extensions_mut().insert(user(ALICE));
    let missing = app
        .oneshot(request)
        .await
        .map_err(|error| format!("router error: {error}"))?;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "map-invalid")),
        Some(package)
    );
    Ok(())
}

#[tokio::test]
async fn router_story_map_projects_package_bound_typed_errors() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    seed_document(&drive, "map-no-package", None);
    seed_story_document(
        &drive,
        "map-corrupt",
        b"not a zip package",
        "<p>Corrupt</p>",
        1,
    );
    let package = story_package()?;
    seed_story_document(
        &drive,
        "map-bound",
        &package,
        "<p>Repeated </p><p>Second</p>",
        1,
    );
    let binding_key = format!(
        "{}/{}.source.json",
        get_user_docs_path(ALICE),
        "map-bound"
    );
    let binding = serde_json::json!({
        "bucket": BUCKET,
        "key": "users/alice/.gbdrive/report.docx",
        "version": "\"v1\"",
        "size": package.len(),
    });
    drive.seed(&binding_key, binding.to_string().as_bytes());
    let state = state_with_story_store(Arc::clone(&drive));
    let app = app(Arc::clone(&state));

    for (doc_id, status, code) in [
        ("map-no-package", StatusCode::NOT_FOUND, "docx_story_package_missing"),
        (
            "map-corrupt",
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_package_unreadable",
        ),
        ("map-bound", StatusCode::CONFLICT, "docx_story_drive_bound"),
    ] {
        let response = app
            .clone()
            .oneshot(get_request(Some(doc_id), Some(user(ALICE))))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        let (actual, body) = response_json(response).await;
        assert_eq!(actual, status, "{doc_id}: {body}");
        assert_eq!(body["code"], code, "{doc_id}: {body}");
    }
    Ok(())
}

#[test]
fn story_map_error_codes_match_typed_contract() {
    let cases = [
        (
            DocxStoryMapError::DocumentNotFound,
            StatusCode::NOT_FOUND,
            "docx_story_document_not_found",
        ),
        (
            DocxStoryMapError::MissingPackage,
            StatusCode::NOT_FOUND,
            "docx_story_package_missing",
        ),
        (
            DocxStoryMapError::DriveBound {
                bucket: "bot".to_string(),
                key: "users/a/report.docx".to_string(),
            },
            StatusCode::CONFLICT,
            "docx_story_drive_bound",
        ),
        (
            DocxStoryMapError::CorruptPackage("bad zip".to_string()),
            StatusCode::UNPROCESSABLE_ENTITY,
            "docx_story_package_unreadable",
        ),
        (
            DocxStoryMapError::Store("storage down".to_string()),
            StatusCode::BAD_GATEWAY,
            "docx_story_storage_failed",
        ),
    ];
    for (error, status, code) in cases {
        assert_eq!(error.code(), code, "{code} typed code mismatch");
        let (actual_status, Json(body)) = error_response(error);
        assert_eq!(actual_status, status, "{code} status mismatch");
        assert_eq!(body["code"], code, "{code} response code mismatch");
    }
}
