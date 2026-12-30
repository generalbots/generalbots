//! #4684 D06 — router/handler tests for Docs history restore/undo/redo,
//! revision validation, process-local cold reload, and the no-op save
//! response/revision contract through the HTTP save route.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::support::*;
use super::{capture_snapshot_for_owner, record_loaded_document};
use crate::types_core::Document;

#[path = "history_support_tests.rs"]
mod support;

#[tokio::test]
async fn history_route_requires_post_auth_and_valid_action() {
    let drive = Arc::new(TestDrive::default());
    seed_doc(&drive, "route-history", "<p>v1</p>", 1);
    let app = app(state_with_drive(Arc::clone(&drive)));

    let response = app
        .clone()
        .oneshot(get("/api/docs/history?id=route-history", Some(user(ALICE))))
        .await
        .expect("GET probe");
    assert_eq!(
        response.status(),
        StatusCode::METHOD_NOT_ALLOWED,
        "history is a POST endpoint; a GET probe must not look like success"
    );

    let response = app
        .clone()
        .oneshot(post_json(
            "/api/docs/history",
            json!({"id": "route-history", "action": "undo"}),
            None,
        ))
        .await
        .expect("anonymous history");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let (status, body) = history(
        &app,
        json!({"id": "   ", "action": "undo"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "docs_history_id_required");

    let (status, body) = history(
        &app,
        json!({"id": "route-history", "action": "rewind"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "docs_history_invalid_action");

    let (status, body) = history(
        &app,
        json!({"id": "route-history", "action": "undo"}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "cold history is empty: {body}");
}

#[tokio::test]
async fn history_restore_undo_redo_walks_versions_without_mutating_stored_doc() {
    let drive = Arc::new(TestDrive::default());
    let doc_id = "history-walk";
    seed_doc(&drive, doc_id, "<p>v1</p>", 1);
    let app = app(state_with_drive(Arc::clone(&drive)));

    let loaded = load_doc(&app, doc_id).await;
    assert_eq!(loaded["version"].as_u64(), Some(1));
    let saved2 = save(&app, doc_id, "<p>v2</p>", Some(1)).await;
    assert_eq!(saved2["new_version"], "2");
    let saved3 = save(&app, doc_id, "<p>v3</p>", Some(2)).await;
    assert_eq!(saved3["new_version"], "3");

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v2</p>");
    assert_eq!(body["version"].as_u64(), Some(2));
    assert_eq!(body["owner_id"], ALICE, "snapshot stays scoped to its owner");

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v1</p>");
    assert_eq!(body["version"].as_u64(), Some(1));

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "redo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v2</p>");

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "restore", "version": 3, "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v3</p>");
    assert_eq!(body["version"].as_u64(), Some(3));

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "restore", "version": 1, "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v1</p>");

    let (status, _) = history(
        &app,
        json!({"id": doc_id, "action": "restore", "version": 99, "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "unknown version is not fabricated");

    let base = get_user_docs_path(ALICE);
    assert_eq!(
        drive.read(&format!("{base}/{doc_id}.html")).as_deref(),
        Some(b"<p>v3</p>"),
        "history walking never writes the durable document"
    );
}

#[tokio::test]
async fn history_refuses_stale_expected_revision_and_stale_history_head() {
    let drive = Arc::new(TestDrive::default());
    let doc_id = "history-conflict";
    seed_doc(&drive, doc_id, "<p>v1</p>", 1);
    let app = app(state_with_drive(Arc::clone(&drive)));
    load_doc(&app, doc_id).await;
    save(&app, doc_id, "<p>v2</p>", Some(1)).await;

    // Another writer advanced the durable copy beyond the in-memory history.
    seed_doc(&drive, doc_id, "<p>v3 elsewhere</p>", 3);
    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "doc_save_version_conflict");
    assert_eq!(body["current_version"].as_u64(), Some(3));
    assert_eq!(body["history_version"].as_u64(), Some(2));

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["expected_version"].as_u64(), Some(1));
    assert_eq!(body["current_version"].as_u64(), Some(3));
}

#[tokio::test]
async fn history_is_process_local_and_refused_saves_do_not_corrupt_the_stack() {
    let drive = Arc::new(TestDrive::default());
    let doc_id = "history-cold-reload";
    seed_doc(&drive, doc_id, "<p>v1</p>", 1);
    let warm = app(state_with_drive(Arc::clone(&drive)));
    load_doc(&warm, doc_id).await;
    save(&warm, doc_id, "<p>v2</p>", Some(1)).await;

    // Cold process over the same durable store: history is honestly empty.
    let cold = app(state_with_drive(Arc::clone(&drive)));
    let (status, body) = history(
        &cold,
        json!({"id": doc_id, "action": "undo", "expected_version": 2}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "cold history must not pretend to persist: {body}");

    load_doc(&cold, doc_id).await;
    save(&cold, doc_id, "<p>v3</p>", Some(2)).await;

    // A refused stale save must not capture its rejected body as history.
    let response = cold
        .clone()
        .oneshot(post_json(
            "/api/docs/save",
            save_body(doc_id, "<p>rejected stale</p>", Some(2)),
            Some(user(ALICE)),
        ))
        .await
        .expect("stale save");
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "doc_save_version_conflict");

    let (status, body) = history(
        &cold,
        json!({"id": doc_id, "action": "undo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["content"], "<p>v2</p>",
        "undo returns the last persisted previous revision, not the refused body"
    );
    assert_eq!(body["version"].as_u64(), Some(2));

    let (status, body) = history(
        &cold,
        json!({"id": doc_id, "action": "redo", "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v3</p>");
}

#[tokio::test]
async fn history_restore_version_walks_both_stacks() -> Result<(), String> {
    let drive = Arc::new(TestDrive::default());
    let doc_id = "history-restore-stack";
    seed_doc(&drive, doc_id, "<p>v3</p>", 3);
    let state = state_with_drive(Arc::clone(&drive));
    let mut first: Document = crate::handlers_api::history::test_document("<p>v1</p>");
    first.id = doc_id.to_string();
    first.version = 1;
    record_loaded_document(&state, ALICE, &first).await;
    for (version, content) in [(2_u64, "<p>v2</p>"), (3, "<p>v3</p>")] {
        capture_snapshot_for_owner(&state, ALICE, doc_id, "Report", content, version).await;
    }
    let app = app(Arc::clone(&state));
    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "restore", "version": 1, "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["content"], "<p>v1</p>");
    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "restore", "version": 3, "expected_version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], "<p>v3</p>");
    Ok(())
}

#[tokio::test]
async fn noop_save_endpoint_keeps_version_and_then_a_real_edit_patches_and_bumps() -> Result<(), String> {
    let drive = Arc::new(TestDrive::default());
    let doc_id = "noop-endpoint";
    let original = sample_docx("Imported report")?;
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return Ok(());
    };
    seed_imported_doc(&drive, doc_id, &html, &original);
    crate::storage_core::remove_from_cache(doc_id).await;
    let state = state_with_drive(Arc::clone(&drive));
    capture_snapshot_for_owner(&state, ALICE, doc_id, "Report", &html, 1).await;
    let app = app(Arc::clone(&state));
    drive.clear_writes();
    let base = get_user_docs_path(ALICE);
    let body_key = format!("{base}/{doc_id}.html");
    let meta_key = format!("{base}/{doc_id}.meta.json");
    let package_key = format!("{base}/{doc_id}.docx");
    let fingerprint_key = format!("{base}/{doc_id}.docx.source.json");
    let body_before = drive.read(&body_key);
    let meta_before = drive.read(&meta_key);
    let package_before = drive.read(&package_key);
    let fingerprint_before = drive.read(&fingerprint_key);

    let noop_response = save(&app, doc_id, &html, Some(1)).await;
    assert_eq!(noop_response["success"].as_bool(), Some(true));
    assert_eq!(noop_response["id"], doc_id);
    assert_eq!(noop_response["overwrote"].as_bool(), Some(false));
    assert_eq!(noop_response["previous_version"], "1");
    assert_eq!(noop_response["new_version"], "1");
    assert_eq!(noop_response["fidelity"], "preserved");
    let message = noop_response["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("No changes to save"),
        "no-op message must be honest: {message}"
    );
    assert!(
        drive.write_log().is_empty(),
        "a no-op creates no replacement object: {:?}",
        drive.write_log()
    );
    assert_eq!(drive.read(&body_key), body_before);
    assert_eq!(drive.read(&meta_key), meta_before);
    assert_eq!(drive.read(&package_key), package_before);
    assert_eq!(drive.read(&fingerprint_key), fingerprint_before);

    let (status, _) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "a no-op adds no undo step");

    drive.clear_writes();
    let edited = html.replace("Imported report", "Imported report EDITED");
    assert_ne!(edited, html, "fixture text must be editable");
    let edited_response = save(&app, doc_id, &edited, Some(1)).await;
    assert_eq!(edited_response["success"].as_bool(), Some(true));
    assert_eq!(edited_response["overwrote"].as_bool(), Some(true));
    assert_eq!(edited_response["previous_version"], "1");
    assert_eq!(edited_response["new_version"], "2");
    assert_eq!(edited_response["fidelity"], "preserved");
    let edited_message = edited_response["message"].as_str().unwrap_or_default();
    assert!(
        edited_message.contains("Saved to") && !edited_message.contains("No changes"),
        "a real edit reports a write: {edited_message}"
    );
    let writes = drive.write_log();
    for key in [&body_key, &meta_key, &package_key, &fingerprint_key] {
        assert!(
            writes.iter().any(|written| written == key),
            "edit must write {key}: {writes:?}"
        );
    }
    let meta: Value = serde_json::from_slice(
        &drive.read(&meta_key).expect("meta after edit"),
    )
    .map_err(|error| error.to_string())?;
    assert_eq!(meta["version"].as_u64(), Some(2));
    let package_after = drive.read(&package_key).expect("package after edit");
    assert_ne!(package_after, original);
    let reopened_package =
        crate::storage_docx::convert_docx_to_html(&package_after).map_err(|error| error.to_string())?;
    assert!(
        reopened_package.contains("Imported report EDITED"),
        "the patched package reopens with the edit: {reopened_package}"
    );
    let reopened = app(state_with_drive(Arc::clone(&drive)));
    let reopened_doc = load_doc(&reopened, doc_id).await;
    assert_eq!(
        reopened_doc["version"].as_u64(),
        Some(2),
        "a cold reopen sees the bumped revision"
    );
    assert_eq!(reopened_doc["content"], edited);

    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "undo", "expected_version": 2}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], html);
    assert_eq!(body["version"].as_u64(), Some(1));
    let (status, body) = history(
        &app,
        json!({"id": doc_id, "action": "redo", "expected_version": 2}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["content"], edited);
    assert_eq!(body["version"].as_u64(), Some(2));
    Ok(())
}
