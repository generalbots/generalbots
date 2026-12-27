//! #3208 — version cursor, stale-write rejection and op-log replay.

use super::{replay, stage, WriteOutcome};
use crate::collaboration::merge::{CellKey, CellState};
use botsheet_core::collab_log::SheetOp;

fn cell() -> CellKey {
    CellKey::new(0, 3, 4)
}

fn update(seq: u64, actor: &str, value: &str) -> SheetOp {
    SheetOp {
        seq,
        user_id: actor.to_string(),
        op_id: format!("{actor}:{seq}"),
        kind: "cell_update".to_string(),
        payload: serde_json::json!({
            "row": 3,
            "col": 4,
            "worksheet_index": 0,
            "value": value,
        }),
        at: 0,
    }
}

#[test]
fn stamps_are_monotonic_and_named_by_actor_and_seq() {
    let mut state = CellState::new();
    let mut stamps = Vec::new();
    for (seq, actor) in [(1u64, "alice"), (2, "bob"), (3, "alice")] {
        match stage(&mut state, actor, cell(), Some(format!("v{seq}")), seq, None) {
            WriteOutcome::Applied(stamp) => stamps.push(stamp),
            WriteOutcome::Stale(stale) => panic!("write {seq} must be accepted: {stale:?}"),
        }
    }
    let seqs: Vec<u64> = stamps.iter().map(|stamp| stamp.seq).collect();
    assert_eq!(seqs, vec![1, 2, 3], "seq only ever moves forward");
    assert_eq!(stamps[1].op_id, "bob:2");
    assert_eq!(stamps[2].actor, "alice");
    assert_eq!(state.value(&cell()), Some("v3"));
}

#[test]
fn a_write_behind_the_cell_version_is_rejected_as_stale() {
    let mut state = CellState::new();
    assert!(stage(&mut state, "bob", cell(), Some("theirs".into()), 5, None).is_applied());
    let outcome = stage(&mut state, "alice", cell(), Some("mine".into()), 6, Some(2));
    match outcome {
        WriteOutcome::Stale(stale) => {
            assert_eq!(stale.base_seq, 2);
            assert_eq!(stale.current_seq, 5);
            assert_eq!(stale.current_actor, "bob");
            assert_eq!(stale.current_value.as_deref(), Some("theirs"));
        }
        WriteOutcome::Applied(_) => panic!("a write based on cursor 2 must not overwrite version 5"),
    }
    assert_eq!(
        state.value(&cell()),
        Some("theirs"),
        "the rejected edit must not reach the register"
    );
}

#[test]
fn resending_on_the_current_version_keeps_mine() {
    let mut state = CellState::new();
    assert!(stage(&mut state, "bob", cell(), Some("theirs".into()), 5, None).is_applied());
    // The user chose "keep mine" after the conflict: rebase on version 5.
    let outcome = stage(&mut state, "alice", cell(), Some("mine".into()), 6, Some(5));
    assert!(outcome.is_applied());
    assert_eq!(state.value(&cell()), Some("mine"));
}

#[test]
fn a_cursor_at_the_cell_version_is_not_stale() {
    let mut state = CellState::new();
    assert!(stage(&mut state, "alice", cell(), Some("v1".into()), 1, Some(0)).is_applied());
    assert!(stage(&mut state, "alice", cell(), Some("v2".into()), 2, Some(1)).is_applied());
    assert_eq!(state.value(&cell()), Some("v2"));
}

#[test]
fn two_writers_interleaving_converge_after_one_resolves() {
    // Alice and Bob both start at version 0 and write the same cell. The
    // reservation order decides who is accepted first (2 > 1) and the other
    // write is reported as stale — never silently overwritten.
    let mut server = CellState::new();
    assert!(stage(&mut server, "alice", cell(), Some("alice".into()), 1, Some(0)).is_applied());
    match stage(&mut server, "bob", cell(), Some("bob".into()), 2, Some(0)) {
        WriteOutcome::Stale(stale) => {
            assert_eq!(stale.current_seq, 1);
            assert_eq!(stale.current_value.as_deref(), Some("alice"));
        }
        WriteOutcome::Applied(_) => panic!("the concurrent second write must be surfaced"),
    }

    // Bob resolves with "keep mine" (rebased on version 1): the versions now
    // form one total order and every replica converges on it.
    let resolved = stage(&mut server, "bob", cell(), Some("bob".into()), 3, Some(1));
    let bob_seq = match resolved {
        WriteOutcome::Applied(stamp) => stamp.seq,
        WriteOutcome::Stale(stale) => panic!("the rebased write must be accepted: {stale:?}"),
    };

    let ops = [("alice", 1u64), ("bob", bob_seq)];
    let mut replica_forward = CellState::new();
    let mut replica_reverse = CellState::new();
    for (actor, seq) in ops {
        replica_forward.apply(super::CellOp::new(
            actor,
            seq,
            cell(),
            Some(actor.to_string()),
        ));
    }
    for (actor, seq) in ops.iter().rev() {
        replica_reverse.apply(super::CellOp::new(
            actor,
            *seq,
            cell(),
            Some(actor.to_string()),
        ));
    }

    assert_eq!(server, replica_forward);
    assert_eq!(server, replica_reverse);
    assert_eq!(
        server.value(&cell()),
        Some("bob"),
        "the resolved (higher) version wins on every replica"
    );
}

#[test]
fn rest_and_websocket_stamps_share_one_order() {
    // The REST handler and the WebSocket handler both call the same staging
    // function with a seq reserved from the sheet counter, so the stamp shape
    // is identical. This pins the contract both transports rely on.
    let mut state = CellState::new();
    let rest = stage(&mut state, "alice", cell(), Some("from-rest".into()), 11, None);
    let ws = stage(&mut state, "bob", cell(), Some("from-ws".into()), 12, Some(11));
    let (rest_stamp, ws_stamp) = match (rest, ws) {
        (WriteOutcome::Applied(rest), WriteOutcome::Applied(ws)) => (rest, ws),
        other => panic!("both transports must be accepted: {other:?}"),
    };
    assert_eq!(rest_stamp.op_id, "alice:11");
    assert_eq!(ws_stamp.op_id, "bob:12");
    assert_eq!(ws_stamp.base_seq, 11);
    assert!(ws_stamp.seq > rest_stamp.seq);
    assert_eq!(state.value(&cell()), Some("from-ws"));
}

#[test]
fn reconcile_replays_missing_ops_exactly_once() {
    let mut state = CellState::new();
    let log = vec![update(1, "alice", "a"), update(2, "bob", "b")];
    replay(&mut state, &log[..1]);
    assert_eq!(state.value(&cell()), Some("a"));

    // The same tail is delivered twice (at-least-once transport, reconnect
    // race): the second pass must be a no-op.
    replay(&mut state, &log[1..]);
    replay(&mut state, &log);
    assert_eq!(state.value(&cell()), Some("b"));
    assert_eq!(state.max_clock(), 2);
}

#[test]
fn replay_ignores_non_cell_operations() {
    let mut state = CellState::new();
    let mut rename = update(1, "alice", "x");
    rename.kind = "rename".to_string();
    replay(&mut state, &[rename]);
    assert!(state.is_empty());
}

#[test]
fn replay_applies_every_cell_of_an_atomic_batch_under_its_seq() {
    let mut state = CellState::new();
    let batch = SheetOp {
        seq: 7,
        user_id: "alice".to_string(),
        op_id: "alice:7".to_string(),
        kind: "cells_batch".to_string(),
        payload: serde_json::json!({
            "cells": [
                { "row": 0, "col": 0, "worksheet_index": 0, "value": "10" },
                { "row": 1, "col": 2, "worksheet_index": 1, "value": "=A1+5" },
            ]
        }),
        at: 0,
    };
    replay(&mut state, &[batch]);
    assert_eq!(state.value(&CellKey::new(0, 0, 0)), Some("10"));
    assert_eq!(state.value(&CellKey::new(1, 1, 2)), Some("=A1+5"));
    assert_eq!(state.max_clock(), 7);
}
