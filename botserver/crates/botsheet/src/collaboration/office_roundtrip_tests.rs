//! Q03 (#4720) / Q01 (#4716) — handler-level Sheets round trip.
//!
//! Drives the real create/load/update/save/export handlers and the real
//! collaboration undo dispatch over an in-memory Drive. No database, browser,
//! server or sleeping debounce task is involved: every persistence boundary is
//! crossed through the same handler a client calls.

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::json;

use super::control_dispatch::{handle as handle_control, Requester};
use super::office_roundtrip_support::{
    alice, cell_at, edit_cell, load_as, save_flush, state, state_with, workbook_key,
};
use super::{SheetCollabFrame, SheetCollabReply};

use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::handlers::crud::handle_list_sheets;
use crate::handlers::export_import::handle_export_sheet;
use crate::types::{ExportRequest, Spreadsheet};

#[tokio::test]
async fn sheet_handlers_persist_export_cold_reopen_second_edit_and_undo() {
    let (state, drive) = state();
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Q3 Plan".to_string()),
            rows: Some(json!([
                ["Item", "Qty", "Total"],
                ["Widget", "2", "=B2*2"]
            ])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("create sheet through the handler");
    let sheet_id = created.id.clone();
    assert_eq!(created.owner_id, "u-alice");
    assert_eq!(cell_at(&created, 1, 2), (Some("4".to_string()), Some("=B2*2".to_string())));
    assert!(drive.bytes(&workbook_key(&sheet_id)).is_some(), "create publishes workbook JSON");

    // Open through the handler from a fresh session store sharing the Drive.
    let reopened_state = state_with(&drive);
    let opened = load_as(&reopened_state, &alice(), &sheet_id)
        .await
        .expect("cold open after create");
    assert_eq!(opened.name, "Q3 Plan");
    assert_eq!(cell_at(&opened, 1, 1), (Some("2".to_string()), None));
    assert_eq!(cell_at(&opened, 1, 2), (Some("4".to_string()), Some("=B2*2".to_string())));

    // One allowed edit: handler recalculates the dependent formula.
    let first = edit_cell(&reopened_state, &alice(), &sheet_id, 1, 1, "5", None)
        .await
        .expect("first edit accepted");
    assert!(first.success);
    let first_seq = first.seq.expect("accepted edit carries its version");
    let after_first = load_as(&reopened_state, &alice(), &sheet_id)
        .await
        .expect("load after first edit");
    assert_eq!(cell_at(&after_first, 1, 1), (Some("5".to_string()), None));
    assert_eq!(cell_at(&after_first, 1, 2), (Some("10".to_string()), Some("=B2*2".to_string())));

    // Publish the edited session through the real save handler.
    let saved = save_flush(&reopened_state, &alice(), &sheet_id)
        .await
        .expect("save flush succeeds");
    assert_eq!(saved["success"], json!(true));
    assert_eq!(saved["model_saved"], json!(true));
    let published = drive.bytes(&workbook_key(&sheet_id)).expect("published JSON");
    let published: Spreadsheet = serde_json::from_slice(&published).expect("stored JSON parses");
    assert_eq!(cell_at(&published, 1, 1), (Some("5".to_string()), None));
    assert_eq!(cell_at(&published, 1, 2), (Some("10".to_string()), Some("=B2*2".to_string())));

    // Cold reopen: a second state with an empty session store reads the saved
    // bytes from Drive through the load handler.
    let after_restart = state_with(&drive);
    let reopened = load_as(&after_restart, &alice(), &sheet_id)
        .await
        .expect("cold reopen after save");
    assert_eq!(cell_at(&reopened, 1, 1), (Some("5".to_string()), None));
    assert_eq!(cell_at(&reopened, 1, 2), (Some("10".to_string()), Some("=B2*2".to_string())));
    let Json(list) = handle_list_sheets(State(after_restart.clone()), Some(Extension(alice())))
        .await
        .expect("list after cold reopen");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, sheet_id);
    assert_eq!(list[0].name, "Q3 Plan");

    // A stale cursor is refused without mutating the reopened workbook.
    let stale = edit_cell(
        &after_restart,
        &alice(),
        &sheet_id,
        1,
        1,
        "999",
        Some(first_seq.saturating_sub(1)),
    )
    .await
    .expect_err("stale cursor must be refused");
    assert_eq!(stale.0, StatusCode::CONFLICT);
    assert_eq!(stale.1 .0["code"], "sheet_write_stale");
    let after_stale = load_as(&after_restart, &alice(), &sheet_id)
        .await
        .expect("load after stale refusal");
    assert_eq!(cell_at(&after_stale, 1, 1), (Some("5".to_string()), None));

    // Second edit on the reopened session, accepted against its cursor.
    let second = edit_cell(&after_restart, &alice(), &sheet_id, 1, 1, "7", Some(first_seq))
        .await
        .expect("second edit accepted");
    assert!(second.success);
    assert!(second.seq.unwrap_or(0) > first_seq);
    let after_second = load_as(&after_restart, &alice(), &sheet_id)
        .await
        .expect("load after second edit");
    assert_eq!(cell_at(&after_second, 1, 1), (Some("7".to_string()), None));
    assert_eq!(cell_at(&after_second, 1, 2), (Some("14".to_string()), Some("=B2*2".to_string())));
    let saved = save_flush(&after_restart, &alice(), &sheet_id)
        .await
        .expect("second save flush succeeds");
    assert_eq!(saved["success"], json!(true));

    // Export through the handler and reopen the exported xlsx bytes with a
    // fresh parser, independent of the live session.
    let (headers, xlsx) = handle_export_sheet(
        State(after_restart.clone()),
        Some(Extension(alice())),
        Json(ExportRequest {
            id: sheet_id.clone(),
            format: "xlsx".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await
    .expect("xlsx export succeeds");
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert_eq!(
        headers
            .get("x-gb-xlsx-fidelity")
            .and_then(|value| value.to_str().ok()),
        Some("regenerated"),
        "a new workbook with no retained package says it was regenerated"
    );
    assert_eq!(
        headers
            .get("x-gb-xlsx-fidelity-reason")
            .and_then(|value| value.to_str().ok()),
        Some("no-snapshot")
    );
    assert!(xlsx.starts_with(b"PK\x03\x04"), "exported xlsx is a package");
    let exported = crate::storage::import_spreadsheet_bytes(&xlsx, "export.xlsx", "u-alice")
        .expect("fresh xlsx parser reads exported bytes");
    assert_eq!(cell_at(&exported, 1, 1), (Some("7".to_string()), None));
    assert_eq!(cell_at(&exported, 1, 2), (Some("14".to_string()), Some("=B2*2".to_string())));

    let (_, csv) = handle_export_sheet(
        State(after_restart.clone()),
        Some(Extension(alice())),
        Json(ExportRequest {
            id: sheet_id.clone(),
            format: "csv".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await
    .expect("csv export succeeds");
    let csv = String::from_utf8_lossy(&csv);
    assert!(csv.contains("Widget"), "csv export: {csv}");
    assert!(csv.contains("7") && csv.contains("14"), "csv export: {csv}");

    // Undo the second edit through the real collaboration control dispatch.
    let result = handle_control(
        &after_restart,
        &sheet_id,
        Requester {
            id: "u-alice",
            name: "Alice",
            color: "#000000",
        },
        SheetCollabFrame::Undo { target: None },
    )
    .await;
    match result.reply {
        SheetCollabReply::UndoAck { ok, applied, .. } => {
            assert!(ok, "undo must be acknowledged");
            assert_eq!(applied.len(), 1, "undo restores B2");
        }
        other => panic!("unexpected undo reply: {other:?}"),
    }
    let after_undo = load_as(&after_restart, &alice(), &sheet_id)
        .await
        .expect("load after undo");
    assert_eq!(cell_at(&after_undo, 1, 1), (Some("5".to_string()), None));
    assert_eq!(cell_at(&after_undo, 1, 2), (Some("10".to_string()), Some("=B2*2".to_string())));
    let saved = save_flush(&after_restart, &alice(), &sheet_id)
        .await
        .expect("save after undo succeeds");
    assert_eq!(saved["success"], json!(true));

    // The undo is durable across another cold reopen.
    let final_state = state_with(&drive);
    let final_sheet = load_as(&final_state, &alice(), &sheet_id)
        .await
        .expect("cold reopen after undo");
    assert_eq!(cell_at(&final_sheet, 1, 1), (Some("5".to_string()), None));
    assert_eq!(cell_at(&final_sheet, 1, 2), (Some("10".to_string()), Some("=B2*2".to_string())));
}
