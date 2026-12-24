//! Q03 (#4720) / Q01 (#4716) — handler-level Sheets refusal and isolation.
//!
//! Runs the real create/save/load/list/export/update handlers and collaboration
//! undo dispatch against a shared in-memory Drive. Bob and anonymous callers
//! must be refused without creating, mutating or deleting Alice's objects.

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::json;

use super::control_dispatch::{handle as handle_control, Requester};
use super::office_roundtrip_support::{
    alice, bob, cell_at, edit_cell, load_as, save_flush, state, state_with, workbook_key,
};
use super::{SheetCollabFrame, SheetCollabReply};

use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::handlers::crud::{handle_list_sheets, handle_save_sheet};
use crate::handlers::export_import::handle_export_sheet;
use crate::types::{ExportRequest, SaveRequest};

#[tokio::test]
async fn sheet_handlers_refuse_cross_tenant_and_anonymous_access_without_writes() {
    let (state, drive) = state();
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Alice private plan".to_string()),
            rows: Some(json!([["Item", "Value"], ["Private", "42"]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("create alice workbook");
    let sheet_id = created.id.clone();
    let saved = save_flush(&state, &alice(), &sheet_id)
        .await
        .expect("alice saves");
    assert_eq!(saved["success"], json!(true));
    let key = workbook_key(&sheet_id);
    let before = drive.bytes(&key).expect("alice workbook exists");
    let keys_before = drive.keys();

    // Bob has an independent state over the same Drive, so this is the real
    // storage-boundary isolation path rather than a cache hit.
    let bob_state = state_with(&drive);
    let Json(bob_list) = handle_list_sheets(State(bob_state.clone()), Some(Extension(bob())))
        .await
        .expect("bob lists his own namespace");
    assert!(bob_list.is_empty(), "bob must not list alice's workbook");
    let bob_load = load_as(&bob_state, &bob(), &sheet_id).await;
    let load_error = bob_load.expect_err("bob must not load alice's workbook");
    assert_eq!(load_error.0, StatusCode::NOT_FOUND);
    let bob_export = handle_export_sheet(
        State(bob_state.clone()),
        Some(Extension(bob())),
        Json(ExportRequest {
            id: sheet_id.clone(),
            format: "csv".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await;
    assert!(bob_export.is_err(), "bob must not export alice's workbook");

    // Bob editing through the shared live state is refused and leaves the
    // workbook untouched.
    let bob_edit = edit_cell(&state, &bob(), &sheet_id, 1, 1, "stolen", None).await;
    assert!(bob_edit.is_err(), "bob must not edit alice's live workbook");

    // Bob cannot undo Alice's live session either; the control dispatcher
    // refuses before touching Alice's stack or workbook.
    let bob_undo = handle_control(
        &state,
        &sheet_id,
        Requester {
            id: "u-bob",
            name: "Bob",
            color: "#000000",
        },
        SheetCollabFrame::Undo { target: None },
    )
    .await;
    assert!(
        matches!(bob_undo.reply, SheetCollabReply::Refused { .. }),
        "bob's undo must be refused"
    );

    // Anonymous saves are refused before any storage access.
    let anonymous = handle_save_sheet(
        State(state.clone()),
        None,
        Json(SaveRequest {
            id: Some(sheet_id.clone()),
            name: Some("hijacked".to_string()),
            worksheets: Vec::new(),
            action: None,
        }),
    )
    .await;
    let anonymous_error = anonymous.expect_err("anonymous save must be refused");
    assert_eq!(anonymous_error.0, StatusCode::UNAUTHORIZED);

    assert_eq!(
        drive.bytes(&key).expect("alice workbook still exists"),
        before,
        "refused requests must not mutate alice's workbook"
    );
    assert_eq!(drive.keys(), keys_before, "refused requests must not create objects");
    let alice_after = load_as(&state, &alice(), &sheet_id)
        .await
        .expect("alice still reads her workbook");
    assert_eq!(cell_at(&alice_after, 1, 1), (Some("42".to_string()), None));
}
