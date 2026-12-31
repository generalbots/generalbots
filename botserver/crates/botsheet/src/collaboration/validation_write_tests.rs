//! #4834 — WebSocket edit and offline replay validation enforcement.

use axum::extract::{Extension, State};
use axum::Json;
use serde_json::json;

use super::control_dispatch::{handle as handle_control, Requester};
use super::office_roundtrip_support::{alice, state, MemDrive};
use super::socket_edit::{apply_socket_edit, SocketEdit};
use super::{SheetCollabFrame, SheetCollabReply, WireEdit};
use crate::types::CollabMessage;

use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::handlers::validation::handle_data_validation;
use crate::types::DataValidationRequest;
use std::sync::Arc;

async fn fixture() -> (Arc<crate::state::SheetState>, Arc<MemDrive>, String) {
    let (state, drive) = state();
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Rules".to_string()),
            rows: Some(json!([["", "", ""], ["", "", ""], ["", "", ""]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("create sheet");
    let sheet_id = created.id;
    let mut list = DataValidationRequest {
        sheet_id: sheet_id.clone(),
        worksheet_index: 0,
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 0,
        range: Some("B2:B3".to_string()),
        validation_type: "list".to_string(),
        kind: None,
        values: None,
        operator: None,
        value1: None,
        value2: None,
        allowed_values: Some(vec!["Open".to_string(), "Closed".to_string()]),
        allow_blank: None,
        advisory: None,
        error_message: None,
    };
    handle_data_validation(State(state.clone()), Some(Extension(alice())), Json(list.clone()))
        .await
        .expect("list rule");
    list.range = Some("C2".to_string());
    list.validation_type = "number".to_string();
    list.allowed_values = None;
    list.operator = Some("between".to_string());
    list.value1 = Some("1".to_string());
    list.value2 = Some("10".to_string());
    handle_data_validation(State(state.clone()), Some(Extension(alice())), Json(list))
        .await
        .expect("number rule");
    (state, drive, sheet_id)
}

async fn counters(
    state: &Arc<crate::state::SheetState>,
    sheet_id: &str,
) -> (u64, usize, Option<String>) {
    let session = state
        .sessions
        .get_or_load(state, "u-alice", sheet_id)
        .await
        .expect("session");
    let sheet = session.sheet.read().await;
    let b2 = sheet.worksheets[0]
        .data
        .get("1,1")
        .and_then(|cell| cell.value.clone());
    drop(sheet);
    (session.latest_seq(), session.ops_since(0).len(), b2)
}

#[tokio::test]
async fn socket_edit_refuses_invalid_value_before_sequence_or_cell_write() {
    let (state, _drive, sheet_id) = fixture().await;
    let before = counters(&state, &sheet_id).await;
    let frame = apply_socket_edit(
        &state,
        SocketEdit {
            sheet_id: &sheet_id,
            user_id: "u-alice",
            user_name: "Alice",
            user_color: "#000000",
            row: 1,
            col: 1,
            worksheet_index: Some(0),
            content: "Pending",
            cursor: None,
        },
    )
    .await
    .expect("refusal frame");
    assert_eq!(frame.msg_type, "cell_refusal");
    let body: serde_json::Value =
        serde_json::from_str(frame.content.as_deref().unwrap_or("{}")).expect("refusal json");
    assert_eq!(body["code"], "sheet_validation_failed");
    assert_eq!(body["reason"], "not_in_list");
    assert_eq!(body["address"], "B2");
    assert!(body["worksheet"].as_str().is_some_and(|name| !name.is_empty()));
    assert_eq!(frame.target_user_id.as_deref(), Some("u-alice"));
    assert_eq!(before, counters(&state, &sheet_id).await);

    let ok = apply_socket_edit(
        &state,
        SocketEdit {
            sheet_id: &sheet_id,
            user_id: "u-alice",
            user_name: "Alice",
            user_color: "#000000",
            row: 1,
            col: 1,
            worksheet_index: Some(0),
            content: "Open",
            cursor: None,
        },
    )
    .await
    .expect("accepted frame");
    assert_eq!(ok.msg_type, "cell_update");
    assert!(ok.seq.is_some());
    let (seq_after, ops_after, value) = counters(&state, &sheet_id).await;
    assert!(seq_after > before.0);
    assert!(ops_after > before.1);
    assert_eq!(value.as_deref(), Some("Open"));
}

#[tokio::test]
async fn socket_edit_refusal_is_targeted_to_writer_and_not_broadcast() {
    use tokio::sync::broadcast::error::TryRecvError;

    let (state, _drive, sheet_id) = fixture().await;
    let before = counters(&state, &sheet_id).await;
    let generation = super::websocket::next_presence_generation();
    let mut owners = std::collections::HashMap::new();
    owners
        .entry(sheet_id.clone())
        .or_default()
        .insert("u-alice".to_string(), generation);
    let (tx, mut rx) = tokio::sync::broadcast::channel(8);
    let targeted = super::socket_frames::handle_message(
        &state,
        CollabMessage {
            msg_type: "edit".to_string(),
            sheet_id: sheet_id.clone(),
            user_id: "u-alice".to_string(),
            user_name: "Alice".to_string(),
            user_color: "#000000".to_string(),
            row: Some(1),
            col: Some(1),
            value: Some("Pending".to_string()),
            formula: None,
            display_value: None,
            content: None,
            worksheet_index: Some(0),
            seq: None,
            target_user_id: None,
            timestamp: chrono::Utc::now(),
        },
        &tx,
        &owners,
        generation,
    )
    .await
    .expect("targeted refusal frame");
    assert_eq!(targeted.msg_type, "cell_refusal");
    assert_eq!(targeted.target_user_id.as_deref(), Some("u-alice"));
    let body: serde_json::Value =
        serde_json::from_str(targeted.content.as_deref().unwrap_or("{}")).expect("refusal json");
    assert_eq!(body["code"], "sheet_validation_failed");
    assert_eq!(body["reason"], "not_in_list");
    assert_eq!(body["address"], "B2");
    assert!(
        matches!(rx.try_recv(), Err(TryRecvError::Empty)),
        "refusal reaches only the writer's reply queue"
    );
    assert_eq!(before, counters(&state, &sheet_id).await);
}

#[tokio::test]
async fn offline_replay_refuses_the_whole_batch_before_history_or_register_mutation() {
    let (state, _drive, sheet_id) = fixture().await;
    let before_bad = counters(&state, &sheet_id).await;
    let bad = handle_control(
        &state,
        &sheet_id,
        Requester {
            id: "u-alice",
            name: "Alice",
            color: "#000000",
        },
        SheetCollabFrame::OfflineReplay {
            since: 0,
            ops: vec![
                WireEdit {
                    worksheet_index: 0,
                    row: 1,
                    col: 1,
                    value: Some("Open".to_string()),
                    clock: 1,
                },
                WireEdit {
                    worksheet_index: 0,
                    row: 2,
                    col: 1,
                    value: Some("Pending".to_string()),
                    clock: 2,
                },
            ],
        },
    )
    .await;
    match bad.reply {
        SheetCollabReply::Refused {
            code,
            worksheet,
            address,
            reason,
            current_value,
            ..
        } => {
            assert_eq!(code, "sheet_validation_failed");
            assert!(worksheet.is_some());
            assert_eq!(address.as_deref(), Some("B3"));
            assert_eq!(reason.as_deref(), Some("not_in_list"));
            assert_eq!(current_value, None);
        }
        other => panic!("expected validation refusal, got {other:?}"),
    }
    let after_bad = counters(&state, &sheet_id).await;
    assert_eq!(after_bad, before_bad, "no mutation, seq or log entry");
    assert_eq!(after_bad.2, None, "B2 was not written");
    assert!(bad.broadcasts.is_empty());

    let good = handle_control(
        &state,
        &sheet_id,
        Requester {
            id: "u-alice",
            name: "Alice",
            color: "#000000",
        },
        SheetCollabFrame::OfflineReplay {
            since: 0,
            ops: vec![
                WireEdit {
                    worksheet_index: 0,
                    row: 1,
                    col: 1,
                    value: Some("Open".to_string()),
                    clock: 3,
                },
                WireEdit {
                    worksheet_index: 0,
                    row: 2,
                    col: 1,
                    value: Some("Closed".to_string()),
                    clock: 4,
                },
            ],
        },
    )
    .await;
    match good.reply {
        SheetCollabReply::OfflineMerged { applied, .. } => {
            assert_eq!(applied.len(), 2, "valid replay commits both cells once");
        }
        other => panic!("expected offline merge, got {other:?}"),
    }
    assert_eq!(good.broadcasts.len(), 2);
    let (seq_after, ops_after, value) = counters(&state, &sheet_id).await;
    assert!(seq_after > before_bad.0 && ops_after == before_bad.1 + 2);
    assert_eq!(value.as_deref(), Some("Open"));

    // A formula result is evaluated by the native server before replaying.
    let formula = handle_control(
        &state,
        &sheet_id,
        Requester {
            id: "u-alice",
            name: "Alice",
            color: "#000000",
        },
        SheetCollabFrame::OfflineReplay {
            since: 0,
            ops: vec![WireEdit {
                worksheet_index: 0,
                row: 1,
                col: 2,
                value: Some("=5+6".to_string()),
                clock: 5,
            }],
        },
    )
    .await;
    match formula.reply {
        SheetCollabReply::Refused { address, reason, .. } => {
            assert_eq!(address.as_deref(), Some("C2"));
            assert_eq!(reason.as_deref(), Some("out_of_range"));
        }
        other => panic!("expected formula refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn socket_formula_edit_carries_cached_display_and_formula() {
    let (state, _drive, sheet_id) = fixture().await;
    let frame = apply_socket_edit(
        &state,
        SocketEdit {
            sheet_id: &sheet_id,
            user_id: "u-alice",
            user_name: "Alice",
            user_color: "#000000",
            row: 1,
            col: 2,
            worksheet_index: Some(0),
            content: "=1+2",
            cursor: None,
        },
    )
    .await
    .expect("formula cell update frame");
    assert_eq!(frame.msg_type, "cell_update");
    assert_eq!(frame.value.as_deref(), Some("=1+2"));
    assert_eq!(frame.formula.as_deref(), Some("=1+2"));
    assert_eq!(frame.display_value.as_deref(), Some("3"));

    let session = state
        .sessions
        .get_or_load(&state, "u-alice", &sheet_id)
        .await
        .expect("session");
    let sheet = session.sheet.read().await;
    let cell = sheet.worksheets[0]
        .data
        .get("1,2")
        .expect("formula cell stored");
    assert_eq!(cell.value.as_deref(), Some("3"));
    assert_eq!(cell.formula.as_deref(), Some("=1+2"));
}
