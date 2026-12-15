//! #4130 — sharing a saved workbook must never answer the generic
//! "content not found". The toolbar used to post the `current` placeholder;
//! the handler resolves it through the caller's own catalogue, and a catalogue
//! row whose workbook is gone is a recoverable conflict, not a 404.

use std::sync::Arc;

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{ShareRequest, SpreadsheetMetadata};
use chrono::Utc;
use serde_json::json;

use super::policy_test_support::*;
use crate::handlers::crud::handle_share_sheet;
use crate::state::DriveOps;

#[tokio::test]
async fn sharing_current_resolves_the_saved_workbook() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;

    let reply = handle_share_sheet(
        State(state),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: "current".to_string(),
            email: "bob@example.com".to_string(),
            permission: "edit".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect("the placeholder resolves to the saved workbook");

    assert_eq!(reply.0["id"], json!(sheet_id));
    assert!(
        reply.0["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Shared with bob@example.com"),
        "the owner sees the confirmed invitation: {reply:?}"
    );
}

#[tokio::test]
async fn a_catalogue_row_without_its_workbook_is_a_recoverable_conflict() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive.clone());
    let stale_id = "33333333-3333-3333-3333-333333333333";
    let meta = SpreadsheetMetadata {
        id: stale_id.to_string(),
        name: "Deleted but still listed".to_string(),
        owner_id: alice().id,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        worksheet_count: 1,
        acl: Default::default(),
    };
    let key = format!("{}/{stale_id}.meta.json", botsheet_core::state::get_user_sheets_path(&alice().id));
    drive
        .put_object(
            "gbo",
            &key,
            serde_json::to_vec(&meta).expect("sidecar encodes"),
            "application/json",
        )
        .await
        .expect("sidecar stored");

    let error = handle_share_sheet(
        State(state),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: "current".to_string(),
            email: "bob@example.com".to_string(),
            permission: "edit".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect_err("a listed workbook that cannot load must not be shared");

    assert_eq!(error.0, StatusCode::CONFLICT, "not the generic 404");
    assert_eq!(code(&error.1), "sheet_not_saved");
}
