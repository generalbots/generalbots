//! Structural row insert/delete control tests (#3705).

use axum::extract::{Extension, State};
use axum::Json;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

use super::super::{handle as handle_control, Requester};
use super::super::super::anchors::StructuralOp;
use super::super::super::office_roundtrip_support::{alice, state, MemDrive};
use super::super::super::{
    get_presence, get_selections, SelectionInfo, SheetCollabFrame, SheetCollabReply,
    UserPresence,
};
use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::state::SheetState;
use crate::types::{
    ChartConfig, ChartOptions, ChartPosition, SheetProtection, ValidationRule, Worksheet,
};

fn requester<'a>(id: &'a str, name: &'a str) -> Requester<'a> {
    Requester {
        id,
        name,
        color: "#000000",
    }
}

fn cell(ws: &Worksheet, row: u32, col: u32) -> (Option<String>, Option<String>) {
    let Some(cell) = ws.data.get(&format!("{row},{col}")) else {
        return (None, None);
    };
    (cell.value.clone(), cell.formula.clone())
}

async fn fixture() -> (Arc<SheetState>, Arc<MemDrive>, String) {
    let (state, drive) = state();
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Rows".to_string()),
            rows: Some(json!([
                ["10", "=A1*2", ""],
                ["30", "=A2*2", ""],
                ["50", "=A3*2", ""]
            ])),
            styles: None,
            formats: None,
            merge: Some("A2:B3".to_string()),
            conditional: None,
        }),
    )
    .await
    .expect("create row fixture");
    let sheet_id = created.id;
    let session = state
        .sessions
        .get_or_load(&state, "u-alice", &sheet_id)
        .await
        .expect("session");
    {
        let mut sheet = session.sheet.write().await;
        let ws = &mut sheet.worksheets[0];
        ws.validations = Some(HashMap::from([(
            "1,0".to_string(),
            ValidationRule {
                validation_type: "number".to_string(),
                operator: Some("between".to_string()),
                value1: Some("1".to_string()),
                value2: Some("999".to_string()),
                allowed_values: None,
                list_source: None,
                list_expression: None,
                allow_blank: true,
                advisory: false,
                error_title: None,
                error_message: None,
                input_title: None,
                input_message: None,
            },
        )]));
        ws.charts = Some(vec![ChartConfig {
            id: "chart-1".to_string(),
            chart_type: "bar".to_string(),
            title: "Chart".to_string(),
            data_range: "A2:B3".to_string(),
            label_range: "A2:A3".to_string(),
            position: ChartPosition {
                row: 1,
                col: 3,
                width: 300,
                height: 200,
            },
            options: ChartOptions::default(),
            datasets: Vec::new(),
            labels: Vec::new(),
            definition: None,
        }]);
    }
    (state, drive, sheet_id)
}

async fn clear_collab_room(sheet_id: &str) {
    get_selections().write().await.remove(sheet_id);
    get_presence().write().await.remove(sheet_id);
}

#[tokio::test]
async fn row_insert_shifts_cells_formulas_meta_anchors_and_rebases_remote() {
    let (state, _drive, sheet_id) = fixture().await;
    clear_collab_room(&sheet_id).await;
    let created = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::AnchorCreate {
            worksheet_index: 0,
            row: 1,
            col: 0,
        },
    )
    .await;
    let anchor_id = match created.reply {
        SheetCollabReply::AnchorCreated { anchor_id, .. } => anchor_id,
        other => panic!("unexpected anchor reply: {other:?}"),
    };
    get_selections().write().await.insert(
        sheet_id.clone(),
        vec![SelectionInfo {
            user_id: "u-bob".to_string(),
            user_name: "Bob".to_string(),
            user_color: "#111111".to_string(),
            start_row: 1,
            start_col: 0,
            end_row: 2,
            end_col: 1,
            worksheet_index: 0,
        }],
    );
    get_presence().write().await.insert(
        sheet_id.clone(),
        vec![UserPresence {
            user_id: "u-bob".to_string(),
            user_name: "Bob".to_string(),
            user_color: "#111111".to_string(),
            current_cell: Some("A2".to_string()),
            current_worksheet: Some(0),
            last_active: chrono::Utc::now(),
            status: "active".to_string(),
        }],
    );

    let result = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::RowOp {
            op: StructuralOp::Insert,
            at: 1,
            count: Some(1),
            worksheet_index: 0,
            control_id: Some("ctl-insert-1".to_string()),
        },
    )
    .await;
    match &result.reply {
        SheetCollabReply::RowApplied {
            ok,
            control_id,
            op,
            at,
            count,
            changed,
            version,
            ..
        } => {
            assert!(*ok);
            assert_eq!(control_id.as_deref(), Some("ctl-insert-1"));
            assert_eq!(*op, StructuralOp::Insert);
            assert_eq!((*at, *count), (1, 1));
            assert!(*changed > 0);
            assert!(*version > 0);
        }
        other => panic!("unexpected row reply: {other:?}"),
    }
    assert_eq!(result.broadcasts.len(), 1);
    assert_eq!(result.broadcasts[0].msg_type, "row_op");
    let payload: serde_json::Value =
        serde_json::from_str(result.broadcasts[0].content.as_deref().unwrap_or("{}"))
            .expect("row broadcast json");
    assert_eq!(payload["control_id"], "ctl-insert-1");
    assert_eq!(payload["op"], "insert");
    assert_eq!(payload["at"], 1);
    assert_eq!(payload["count"], 1);

    let session = state
        .sessions
        .get_or_load(&state, "u-alice", &sheet_id)
        .await
        .expect("session");
    {
        let sheet = session.sheet.read().await;
        let ws = &sheet.worksheets[0];
        assert_eq!(cell(ws, 1, 0), (None, None), "inserted row is empty");
        assert_eq!(cell(ws, 0, 0), (Some("10".to_string()), None));
        assert_eq!(cell(ws, 0, 1).1.as_deref(), Some("=A1*2"));
        assert_eq!(cell(ws, 2, 0), (Some("30".to_string()), None));
        assert_eq!(cell(ws, 2, 1).1.as_deref(), Some("=A3*2"));
        assert_eq!(cell(ws, 2, 1).0.as_deref(), Some("60"));
        assert_eq!(cell(ws, 3, 0), (Some("50".to_string()), None));
        assert_eq!(cell(ws, 3, 1).1.as_deref(), Some("=A4*2"));
        assert_eq!(cell(ws, 3, 1).0.as_deref(), Some("100"));
        let merge = ws.merged_cells.as_ref().and_then(|m| m.first()).expect("merge");
        assert_eq!((merge.start_row, merge.end_row), (2, 3));
        assert_eq!(
            ws.validations.as_ref().and_then(|v| v.get("2,0")).map(|r| r.validation_type.as_str()),
            Some("number"),
            "validation moves with the row"
        );
        assert!(ws.validations.as_ref().is_some_and(|v| !v.contains_key("1,0")));
        let chart = ws.charts.as_ref().and_then(|c| c.first()).expect("chart");
        assert_eq!(chart.data_range, "A3:B4");
        assert_eq!(chart.label_range, "A3:A4");
        assert_eq!(chart.position.row, 2);
    }
    let anchors = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::AnchorList,
    )
    .await;
    match anchors.reply {
        SheetCollabReply::Anchors { anchors } => {
            let anchor = anchors.iter().find(|a| a.anchor_id == anchor_id).expect("anchor");
            assert_eq!((anchor.row, anchor.col), (2, 0), "anchor shifts with its row");
            assert_eq!(anchor.status, "live");
        }
        other => panic!("unexpected anchor list: {other:?}"),
    }
    {
        let selections = get_selections().read().await;
        let sel = selections
            .get(&sheet_id)
            .and_then(|list| list.first())
            .expect("selection kept");
        assert_eq!((sel.start_row, sel.end_row), (2, 3), "remote selection rebased");
    }
    {
        let presence = get_presence().read().await;
        let user = presence
            .get(&sheet_id)
            .and_then(|list| list.first())
            .expect("presence kept");
        assert_eq!(user.current_cell.as_deref(), Some("A3"), "remote cursor rebased");
    }

    // Undo by the same author reverts the inverse group (cells + formulas).
    let undo = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::Undo { target: None },
    )
    .await;
    match undo.reply {
        SheetCollabReply::UndoAck { ok, applied, .. } => {
            assert!(ok);
            assert!(!applied.is_empty(), "row op undo has inverse cells");
        }
        other => panic!("unexpected undo reply: {other:?}"),
    }
    {
        let sheet = session.sheet.read().await;
        let ws = &sheet.worksheets[0];
        assert_eq!(cell(ws, 1, 0), (Some("30".to_string()), None));
        assert_eq!(cell(ws, 1, 1).1.as_deref(), Some("=A2*2"));
        assert_eq!(cell(ws, 1, 1).0.as_deref(), Some("60"));
        assert_eq!(cell(ws, 2, 0), (Some("50".to_string()), None));
        assert_eq!(cell(ws, 2, 1).1.as_deref(), Some("=A3*2"));
        assert_eq!(cell(ws, 2, 1).0.as_deref(), Some("100"));
        assert_eq!(cell(ws, 3, 0).0.as_deref().unwrap_or(""), "");
    }

    // Another author cannot undo Alice's structural operation.
    let foreign = handle_control(
        &state,
        &sheet_id,
        requester("u-bob", "Bob"),
        SheetCollabFrame::Undo {
            target: Some("u-alice".to_string()),
        },
    )
    .await;
    match foreign.reply {
        SheetCollabReply::UndoRefused {
            ok,
            actor,
            reason,
            ..
        } => {
            assert!(!ok);
            assert_eq!(actor, "u-bob");
            assert_eq!(reason, "foreign_actor");
        }
        other => panic!("foreign undo must be refused, got {other:?}"),
    }
    {
        let sheet = session.sheet.read().await;
        assert_eq!(cell(&sheet.worksheets[0], 1, 0).0.as_deref(), Some("30"));
    }
    clear_collab_room(&sheet_id).await;
}

#[tokio::test]
async fn row_delete_shifts_up_invalidates_deleted_cursor_and_refuses_protection() {
    let (state, _drive, sheet_id) = fixture().await;
    clear_collab_room(&sheet_id).await;
    get_selections().write().await.insert(
        sheet_id.clone(),
        vec![SelectionInfo {
            user_id: "u-bob".to_string(),
            user_name: "Bob".to_string(),
            user_color: "#111111".to_string(),
            start_row: 1,
            start_col: 0,
            end_row: 1,
            end_col: 1,
            worksheet_index: 0,
        }],
    );
    get_presence().write().await.insert(
        sheet_id.clone(),
        vec![UserPresence {
            user_id: "u-bob".to_string(),
            user_name: "Bob".to_string(),
            user_color: "#111111".to_string(),
            current_cell: Some("A2".to_string()),
            current_worksheet: Some(0),
            last_active: chrono::Utc::now(),
            status: "active".to_string(),
        }],
    );
    let result = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::RowOp {
            op: StructuralOp::Delete,
            at: 1,
            count: Some(1),
            worksheet_index: 0,
            control_id: None,
        },
    )
    .await;
    match result.reply {
        SheetCollabReply::RowApplied {
            control_id, op, ..
        } => {
            assert_eq!(op, StructuralOp::Delete);
            assert!(control_id.is_some_and(|id| !id.is_empty()), "server assigns a stable control id");
        }
        other => panic!("unexpected delete reply: {other:?}"),
    }
    let session = state
        .sessions
        .get_or_load(&state, "u-alice", &sheet_id)
        .await
        .expect("session");
    {
        let sheet = session.sheet.read().await;
        let ws = &sheet.worksheets[0];
        assert_eq!(cell(ws, 1, 0), (Some("50".to_string()), None), "row below shifts up");
        assert_eq!(cell(ws, 1, 1).1.as_deref(), Some("=A2*2"), "formula shifts up");
        assert_eq!(cell(ws, 1, 1).0.as_deref(), Some("100"));
        assert_eq!(cell(ws, 2, 0), (None, None), "deleted row leaves no cell");
        assert!(ws.validations.as_ref().is_some_and(|v| !v.contains_key("1,0")));
    }
    {
        let selections = get_selections().read().await;
        assert!(
            selections.get(&sheet_id).map_or(true, Vec::is_empty),
            "selection wholly inside deleted row is invalidated"
        );
    }
    {
        let presence = get_presence().read().await;
        let user = presence
            .get(&sheet_id)
            .and_then(|list| list.first())
            .expect("presence kept");
        assert_eq!(user.current_cell, None, "cursor on deleted row is invalidated");
    }

    // Protected worksheet refuses without consuming a sequence number.
    {
        let mut sheet = session.sheet.write().await;
        let protection = SheetProtection {
            protected: true,
            ..SheetProtection::default()
        };
        sheet.worksheets[0].protection = Some(protection);
    }
    let before = session.latest_seq();
    let refused = handle_control(
        &state,
        &sheet_id,
        requester("u-alice", "Alice"),
        SheetCollabFrame::RowOp {
            op: StructuralOp::Insert,
            at: 0,
            count: Some(1),
            worksheet_index: 0,
            control_id: Some("blocked".to_string()),
        },
    )
    .await;
    match refused.reply {
        SheetCollabReply::Refused { code, .. } => assert_eq!(code, "worksheet_protected"),
        other => panic!("protected row op must be refused, got {other:?}"),
    }
    assert_eq!(session.latest_seq(), before, "refusal does not reserve seq");
    clear_collab_room(&sheet_id).await;
}

#[tokio::test]
async fn row_op_validation_requires_positive_count_and_bounds() {
    let frame = |text: &str| match super::super::super::parse_frame(text) {
        Some(Ok(frame)) => frame,
        other => panic!("expected frame, got {other:?}") };
    let bad_count = frame(r#"{"msg_type":"row_op","op":"insert","at":0,"count":0}"#);
    assert_eq!(
        super::super::super::validate(&bad_count),
        Err(super::super::super::ControlError::InvalidCount { count: 0 })
    );
    let out = frame(&format!(
        r#"{{"msg_type":"row_op","op":"delete","at":{},"count":1}}"#,
        crate::handlers::cell_ops::MAX_ROWS + 1
    ));
    assert_eq!(
        super::super::super::validate(&out),
        Err(super::super::super::ControlError::OutOfBounds {
            row: crate::handlers::cell_ops::MAX_ROWS + 1,
            col: 0
        })
    );
}
