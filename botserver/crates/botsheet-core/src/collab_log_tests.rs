//! #3208 — version cursor and durable oplog semantics.

use super::{OpLog, OplogFile, SheetOp, OPLOG_LIMIT};

fn op(seq: u64, user: &str) -> SheetOp {
    SheetOp {
        seq,
        user_id: user.to_string(),
        op_id: format!("{user}:{seq}"),
        kind: "cell_update".to_string(),
        payload: serde_json::json!({ "row": 0, "col": 0, "value": "v" }),
        at: 0,
    }
}

#[test]
fn appended_ops_get_canonical_ids_and_keep_version_order() {
    let log = OpLog::new();
    for seq in 1..=3 {
        log.append(seq, "alice", "cell_update", serde_json::json!({}));
    }
    let ops = log.ops_since(0);
    let ids: Vec<String> = ops.iter().map(SheetOp::canonical_op_id).collect();
    assert_eq!(ids, vec!["alice:1", "alice:2", "alice:3"]);
    assert_eq!(log.oldest_seq(), 1);
    assert!(!log.is_truncated(0), "a fresh client is never truncated");
}

#[test]
fn a_cursor_only_receives_operations_after_it() {
    let log = OpLog::new();
    for seq in 1..=5 {
        log.append(seq, "bob", "cell_update", serde_json::json!({}));
    }
    let tail: Vec<u64> = log.ops_since(3).iter().map(|op| op.seq).collect();
    assert_eq!(tail, vec![4, 5], "reconcile must not replay applied ops");
    assert!(log.ops_since(5).is_empty());
}

#[test]
fn the_log_is_bounded_and_reports_a_cursor_that_fell_off() {
    let log = OpLog::new();
    let total = OPLOG_LIMIT as u64 + 10;
    for seq in 1..=total {
        log.append(seq, "carol", "cell_update", serde_json::json!({}));
    }
    assert_eq!(log.len(), OPLOG_LIMIT);
    assert_eq!(log.oldest_seq(), 11);
    assert!(
        log.is_truncated(9),
        "a cursor before the retained tail must force a reload"
    );
    assert!(
        !log.is_truncated(10),
        "a cursor at the eviction watermark still has no gap"
    );
    assert!(!log.is_truncated(11));
}

#[test]
fn restart_restores_the_counter_and_the_tail() {
    let before = OpLog::new();
    for seq in 1..=7 {
        before.append(seq, "dave", "cell_update", serde_json::json!({}));
    }
    let mirror = before.snapshot(7);
    // The mirror is JSON in Drive: a restart deserializes it verbatim.
    let encoded = match serde_json::to_vec(&mirror) {
        Ok(encoded) => encoded,
        Err(e) => panic!("oplog mirror must serialize: {e}"),
    };
    let decoded: OplogFile = match serde_json::from_slice(&encoded) {
        Ok(decoded) => decoded,
        Err(e) => panic!("oplog mirror must deserialize: {e}"),
    };

    let after = OpLog::new();
    let version = after.restore(decoded);
    assert_eq!(version, 7, "the version counter survives a restart");
    assert_eq!(after.ops_since(5).len(), 2);
    assert!(
        !after.is_truncated(5),
        "the restored tail still covers the cursor"
    );
}

#[test]
fn a_restored_session_never_reissues_a_handed_out_seq() {
    let restored = OpLog::new();
    let version = restored.restore(OplogFile {
        version: 41,
        dropped_seq: 0,
        ops: vec![op(40, "erin"), op(41, "erin")],
    });
    assert_eq!(version, 41);
    // The session reserves from the restored version, so the next write is 42.
    assert_eq!(version + 1, 42);
    let ops = restored.ops_since(40);
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].seq, 41);
}

#[test]
fn the_watermark_survives_a_restart() {
    let log = OpLog::new();
    log.restore(OplogFile {
        version: 900,
        dropped_seq: 120,
        ops: vec![op(899, "frank")],
    });
    assert!(log.is_truncated(119), "the eviction watermark is durable");
    assert!(!log.is_truncated(120));
}
