//! Wire contract of the control frames (#3210).
//!
//! Covers what the browser side depends on: the frame shapes it sends, the
//! typed refusal it can render, and the reply tags it dispatches on. The
//! register-level behaviour (undo against a concurrent peer, anchor stability)
//! is exercised on [`SheetCollab`] itself, without a socket or a workbook.

use super::super::anchors::{AnchorRegistry, AnchorStatus, GridPoint};
use super::super::merge::{CellKey, CellOp};
use super::super::undo::{UndoManager, UndoOutcome};
use super::super::SheetCollab;
use super::{
    parse_frame, validate, ControlError, SheetCollabFrame, SheetCollabReply, WireCellValue,
    WireEdit, MAX_REPLAY_OPS,
};

fn frame(text: &str) -> SheetCollabFrame {
    match parse_frame(text) {
        Some(Ok(frame)) => frame,
        other => panic!("expected a control frame, got {other:?}"),
    }
}

fn refusal(text: &str) -> ControlError {
    match parse_frame(text) {
        Some(Err(error)) => error,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn undo_and_redo_frames_parse_with_and_without_a_target() {
    assert_eq!(
        frame(r#"{"msg_type":"undo"}"#),
        SheetCollabFrame::Undo { target: None }
    );
    assert_eq!(
        frame(r#"{"msg_type":"redo","target":"bob"}"#),
        SheetCollabFrame::Redo {
            target: Some("bob".to_string())
        }
    );
    assert_eq!(frame(r#"{"msg_type":"undo"}"#).msg_type(), "undo");
}

#[test]
fn anchor_and_offline_frames_parse() {
    assert_eq!(
        frame(r#"{"msg_type":"anchor_create","row":3,"col":2}"#),
        SheetCollabFrame::AnchorCreate {
            worksheet_index: 0,
            row: 3,
            col: 2
        }
    );
    assert_eq!(
        frame(r#"{"msg_type":"anchor_shift","axis":"row","op":"insert","at":4}"#),
        SheetCollabFrame::AnchorShift {
            axis: super::super::anchors::Axis::Row,
            op: super::super::anchors::StructuralOp::Insert,
            at: 4,
            count: None,
            worksheet_index: 0,
        }
    );
    let replay = frame(
        r#"{"msg_type":"offline_replay","since":12,"ops":[
            {"worksheet_index":0,"row":1,"col":1,"value":"mine","clock":13}]}"#,
    );
    match replay {
        SheetCollabFrame::OfflineReplay { since, ops } => {
            assert_eq!(since, 12);
            assert_eq!(ops.len(), 1);
            assert_eq!(ops[0].clock, 13);
            assert_eq!(ops[0].key(), CellKey::new(0, 1, 1));
        }
        other => panic!("expected an offline replay, got {other:?}"),
    }
}

/// An ordinary edit frame must keep flowing through `CollabMessage`; the
/// control parser must not swallow it.
#[test]
fn edit_frames_are_not_control_frames() {
    assert!(parse_frame(r#"{"msg_type":"edit","row":0,"col":1,"value":"x"}"#).is_none());
    assert!(parse_frame(r#"{"msg_type":"ping"}"#).is_none());
    assert!(parse_frame("not json").is_none());
}

#[test]
fn a_control_frame_with_a_bad_payload_is_reported_not_dropped() {
    let error = refusal(r#"{"msg_type":"undo","target":5}"#);
    assert_eq!(error.code(), "malformed_frame");
    assert!(error.message().contains("malformed"));
}

#[test]
fn validation_refuses_out_of_bounds_and_empty_batches() {
    let far = format!(
        r#"{{"msg_type":"anchor_create","row":{},"col":0}}"#,
        crate::handlers::cell_ops::MAX_ROWS
    );
    assert_eq!(
        validate(&frame(&far)),
        Err(ControlError::OutOfBounds {
            row: crate::handlers::cell_ops::MAX_ROWS,
            col: 0
        })
    );
    assert_eq!(
        validate(&frame(r#"{"msg_type":"offline_replay","ops":[]}"#)),
        Err(ControlError::EmptyBatch)
    );
    assert_eq!(
        validate(&frame(
            r#"{"msg_type":"anchor_shift","axis":"row","op":"insert","at":1,"count":0}"#
        )),
        Err(ControlError::InvalidCount { count: 0 })
    );
    assert!(validate(&frame(r#"{"msg_type":"undo"}"#)).is_ok());
}

#[test]
fn validation_refuses_an_oversized_replay_batch() {
    let mut ops = Vec::with_capacity(MAX_REPLAY_OPS + 1);
    for row in 0..=MAX_REPLAY_OPS {
        ops.push(format!(
            r#"{{"worksheet_index":0,"row":{row},"col":0,"value":"v","clock":1}}"#
        ));
    }
    let text = format!(
        r#"{{"msg_type":"offline_replay","since":0,"ops":[{}]}}"#,
        ops.join(",")
    );
    let parsed = frame(&text);
    assert_eq!(
        validate(&parsed),
        Err(ControlError::TooManyOps {
            count: MAX_REPLAY_OPS + 1,
            max: MAX_REPLAY_OPS
        })
    );
}

#[test]
fn validation_refuses_an_oversized_cell_value() {
    let huge = "x".repeat(super::MAX_REPLAY_VALUE_BYTES + 1);
    let text = format!(
        r#"{{"msg_type":"offline_replay","ops":[{{"row":0,"col":0,"value":"{huge}","clock":1}}]}}"#
    );
    match validate(&frame(&text)) {
        Err(ControlError::ValueTooLarge { bytes, max }) => {
            assert_eq!(bytes, super::MAX_REPLAY_VALUE_BYTES + 1);
            assert_eq!(max, super::MAX_REPLAY_VALUE_BYTES);
        }
        other => panic!("expected a size refusal, got {other:?}"),
    }
}

/// The client dispatches on `msg_type`; every reply variant must serialize with
/// the tag and the fields the app reads.
#[test]
fn replies_serialize_with_the_tags_the_client_dispatches_on() {
    let ack = SheetCollabReply::UndoAck {
        ok: true,
        actor: "alice".to_string(),
        applied: vec![WireCellValue::of(CellKey::new(0, 1, 2), None, 7)],
        skipped: 0,
        remaining: 1,
        version: 8,
    };
    let json = serde_json::to_value(&ack).expect("ack must serialize");
    assert_eq!(json["msg_type"], "undo_ack");
    assert_eq!(json["applied"][0]["row"], 1);
    assert_eq!(json["applied"][0]["seq"], 7);
    assert_eq!(json["remaining"], 1);

    let refused = SheetCollabReply::UndoRefused {
        ok: false,
        actor: "alice".to_string(),
        reason: "overwritten",
        cell: None,
    };
    let json = serde_json::to_value(&refused).expect("refusal must serialize");
    assert_eq!(json["msg_type"], "undo_refused");
    assert_eq!(json["reason"], "overwritten");
    assert!(json.get("cell").is_none());

    let anchors = SheetCollabReply::Anchors {
        anchors: Vec::new(),
    };
    assert_eq!(
        serde_json::to_value(&anchors).expect("anchors must serialize")["msg_type"],
        "anchors"
    );
}

/// End-to-end over the registers (no socket): Alice edits two cells, Bob
/// overwrites one, Alice's single undo reverts only hers.
#[test]
fn undo_reverts_only_the_callers_surviving_cells() {
    let mut collab = SheetCollab::new();
    let a = CellKey::new(0, 0, 0);
    let b = CellKey::new(0, 1, 0);
    collab.undo.record_group(
        "alice",
        vec![(a, None, Some("1".into())), (b, None, Some("2".into()))],
    );
    for (cell, text) in [(a, "1"), (b, "2")] {
        collab
            .cells
            .apply(CellOp::new("alice", 10, cell, Some(text.into())));
    }
    // Bob wins `b` while Alice still holds the step.
    collab
        .cells
        .apply(CellOp::new("bob", 20, b, Some("peer".into())));

    match collab.undo.undo("alice", &collab.cells) {
        UndoOutcome::Applied(step) => {
            assert_eq!(step.ops.len(), 1);
            assert_eq!(step.ops[0].cell, a);
            assert_eq!(step.skipped, vec![b]);
        }
        other => panic!("expected a partial undo, got {other:?}"),
    }
}

/// Requirement of #3210: an anchor keeps its id and coordinates while another
/// author edits and undoes a cell.
#[test]
fn anchors_survive_a_foreign_undo_and_redo() {
    let mut anchors = AnchorRegistry::new();
    let mut undo = UndoManager::new();
    let mut cells = crate::collaboration::CellState::new();
    let id = anchors.create(GridPoint::new(0, 6, 4));

    undo.apply_local_edit("bob", CellKey::new(0, 6, 4), Some("bob".into()), &mut cells);
    // Bob's inverse is written as an ordinary op; nothing touches anchors.
    match undo.undo("bob", &cells) {
        UndoOutcome::Applied(step) => {
            for op in step.ops {
                cells.apply(CellOp::new("bob", 30, op.cell, op.value));
            }
        }
        other => panic!("expected Bob's undo to apply, got {other:?}"),
    }
    match undo.redo("bob", &cells) {
        UndoOutcome::Applied(step) => {
            for op in step.ops {
                cells.apply(CellOp::new("bob", 40, op.cell, op.value));
            }
        }
        other => panic!("expected Bob's redo to apply, got {other:?}"),
    }

    assert_eq!(anchors.resolve(&id), Some(GridPoint::new(0, 6, 4)));
    assert_eq!(anchors.status(&id), Some(AnchorStatus::Live));
    assert_eq!(anchors.len(), 1);
    // Alice's view of the cell did change; only the anchor is untouched.
    assert_eq!(cells.value(&CellKey::new(0, 6, 4)), Some("bob"));
}

/// A replay edit keeps the same shape the client sent, so the transport can
/// feed it straight to `merge_replay`.
#[test]
fn wire_edits_convert_to_replay_ops() {
    let edit = WireEdit {
        worksheet_index: 2,
        row: 9,
        col: 5,
        value: Some("v".to_string()),
        clock: 14,
    };
    let op = edit.replay_op();
    assert_eq!(op.cell, CellKey::new(2, 9, 5));
    assert_eq!(op.clock, 14);
    assert_eq!(op.value.as_deref(), Some("v"));
}
