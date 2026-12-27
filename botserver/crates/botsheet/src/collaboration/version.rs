//! Version cursor and stamped writes (#3208).
//!
//! Every accepted cell write is stamped with the sheet-wide `seq` and the
//! actor that produced it, so the total order `(seq, actor, op_id)` comes from
//! the server's version counter instead of delivery order. A client sends the
//! last `seq` it applied as its cursor; if the cell already moved past that
//! cursor the write is rejected as stale and reported back with the value the
//! client is missing, so the UI can offer to keep/take/merge instead of losing
//! an edit.

use serde::Serialize;

use super::merge::{CellKey, CellOp, CellState};
use botsheet_core::collab_log::SheetOp;

/// Where an accepted write landed in the authoritative order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WriteStamp {
    pub seq: u64,
    pub actor: String,
    pub op_id: String,
    /// The client cursor the write was based on (0 when it sent none).
    pub base_seq: u64,
}

/// A write rejected because the cell moved past the client's cursor. It carries
/// everything the resolution affordance needs: the version the client is
/// missing, who wrote it and what that value was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleWrite {
    pub base_seq: u64,
    pub current_seq: u64,
    pub current_actor: String,
    pub current_value: Option<String>,
}

/// Result of staging one write against the convergent state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOutcome {
    Applied(WriteStamp),
    Stale(StaleWrite),
}

impl WriteOutcome {
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    /// The seq the write took (accepted) or must be rebased on (stale).
    pub fn seq(&self) -> u64 {
        match self {
            Self::Applied(stamp) => stamp.seq,
            Self::Stale(stale) => stale.current_seq,
        }
    }
}

fn stale_of(cell: &CellState, key: CellKey, base_seq: u64) -> StaleWrite {
    match cell.op(&key) {
        Some(winner) => StaleWrite {
            base_seq,
            current_seq: winner.clock,
            current_actor: winner.actor.clone(),
            current_value: winner.value.clone(),
        },
        None => StaleWrite {
            base_seq,
            current_seq: 0,
            current_actor: String::new(),
            current_value: None,
        },
    }
}

/// Stages one cell write under `seq` (reserved from the sheet counter).
///
/// * `base_seq = Some(cursor)` from a client: the write is accepted only when
///   the cell's committed version is not newer than the cursor. Re-sending with
///   `Some(current_seq)` is exactly "keep mine after taking theirs".
/// * `base_seq = None` (or `Some(0)`): no cursor, so the write joins the
///   register by version rank — the losing side is reported as stale instead of
///   overwriting silently.
pub fn stage(
    cell: &mut CellState,
    actor: &str,
    key: CellKey,
    value: Option<String>,
    seq: u64,
    base_seq: Option<u64>,
) -> WriteOutcome {
    if let (Some(cursor), Some(winner)) = (base_seq, cell.op(&key)) {
        if winner.clock > cursor {
            return WriteOutcome::Stale(stale_of(cell, key, cursor));
        }
    }
    let op = CellOp::new(actor, seq, key, value);
    if cell.apply(op.clone()) {
        WriteOutcome::Applied(WriteStamp {
            seq,
            actor: op.actor,
            op_id: op.id,
            base_seq: base_seq.unwrap_or(0),
        })
    } else {
        WriteOutcome::Stale(stale_of(cell, key, base_seq.unwrap_or(0)))
    }
}

/// A write refused because the caller no longer owns the cell. Used by the
/// compensating (undo/redo) path: it is reported as stale, carrying the value
/// that won instead, so the caller can show what happened (#3210).
pub fn stale_snapshot(cell: &CellState, key: CellKey) -> WriteOutcome {
    WriteOutcome::Stale(stale_of(cell, key, 0))
}

/// Rebuilds the per-cell register from a durable op log. `cell_update` entries
/// carry one cell and `cells_batch` entries carry the cells of one atomic
/// scenario/batch write under their shared seq; the clock of a replayed op is
/// its oplog seq, which is why a restart keeps rejecting cursors issued before
/// it — unless the entry carries the ordering claim of an offline replay
/// (`clock`), which is preserved so a replayed edit keeps the same rank after a
/// restart.
pub fn replay(cell: &mut CellState, ops: &[SheetOp]) {
    for op in ops {
        if op.kind == "cell_update" {
            replay_cell(cell, op, &op.payload);
            continue;
        }
        if op.kind == "cells_batch" {
            if let Some(cells) = op.payload.get("cells").and_then(|v| v.as_array()) {
                for entry in cells {
                    replay_cell(cell, op, entry);
                }
            }
        }
    }
}

fn replay_cell(cell: &mut CellState, op: &SheetOp, payload: &serde_json::Value) {
    let Some(row) = payload.get("row").and_then(|v| v.as_u64()) else {
        return;
    };
    let Some(col) = payload.get("col").and_then(|v| v.as_u64()) else {
        return;
    };
    let worksheet = payload
        .get("worksheet_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let value = payload
        .get("value")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let clock = payload
        .get("clock")
        .and_then(|v| v.as_u64())
        .unwrap_or(op.seq);
    let key = CellKey::new(worksheet as usize, row as u32, col as u32);
    cell.apply(CellOp::new(&op.user_id, clock, key, value));
}

#[cfg(test)]
#[path = "version_tests.rs"]
mod tests;
