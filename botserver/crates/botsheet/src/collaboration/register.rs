//! The per-workbook collaboration register: cell state, undo history and
//! comment anchors, plus the single commit path every write goes through
//! (#3208, #3210).
//!
//! Splitting it from `mod.rs` keeps the presence/typing protocol and this
//! state machine reviewable on their own. Nothing outside the collaboration
//! path may reach into the map directly: writers call [`commit_cell_write`].

use super::version;
use super::{CellKey, SheetCollab, WriteOutcome};
use botsheet_core::sessions::SheetSession;
use botsheet_core::state::SheetState;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Per-sheet collaboration register, shared by the REST and WebSocket write
/// paths so both stamp into one order and one undo history.
static COLLAB_STATES: std::sync::OnceLock<RwLock<HashMap<String, SheetCollab>>> =
    std::sync::OnceLock::new();

pub(super) fn collab_states() -> &'static RwLock<HashMap<String, SheetCollab>> {
    COLLAB_STATES.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Drops the register of a deleted workbook so a recreated id starts clean.
pub async fn forget_merge_state(sheet_id: &str) {
    collab_states().write().await.remove(sheet_id);
}

/// Seeds a workbook's register from its durable op log the first time it is
/// touched, so a cursor issued before a restart is compared against the real
/// cell version. Identity when the register already holds state.
pub(super) fn ensure_loaded(collab: &mut SheetCollab, session: &SheetSession) {
    if !collab.cells.is_empty() {
        return;
    }
    let ops = session.ops_since(0);
    version::replay(&mut collab.cells, &ops);
    collab.undo.reset();
    collab.undo.observe_clock(collab.cells.max_clock());
}

/// Whether a committed write is a fresh user operation (recorded on that
/// author's undo stack) or a compensation produced by undo/redo, which must not
/// create history of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitSource {
    UserEdit,
    Inverse,
}

/// Evaluated display text and raw formula attached to an accepted write so
/// reconnect replay can paint the cached value without losing the formula
/// (#3705).
#[derive(Debug, Clone, Default)]
pub struct CellDisplay {
    pub display_value: Option<String>,
    pub formula: Option<String>,
}

/// Commits one cell write: reserves the sheet-wide `seq`, stages it against the
/// convergent register and logs the accepted operation.
///
/// `base_seq` is the client version cursor. A stale write consumes its `seq`
/// but is not logged, so the counter only ever moves forward while the log
/// keeps exactly the operations that changed a cell.
pub async fn commit_cell_write(
    state: &SheetState,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    actor: &str,
    cell: CellKey,
    value: Option<String>,
    base_seq: Option<u64>,
    source: CommitSource,
    display: Option<&CellDisplay>,
) -> WriteOutcome {
    let seq = session.reserve_seq();
    let outcome = {
        let mut states = collab_states().write().await;
        let collab = states
            .entry(sheet_id.to_string())
            .or_insert_with(SheetCollab::new);
        ensure_loaded(collab, session);
        let before = collab.cells.value(&cell).map(str::to_string);
        // A compensating write may only land while the caller is still the
        // winner of the cell: a peer edit that arrived between planning the
        // undo and committing it must never be clobbered.
        if source == CommitSource::Inverse
            && !collab.cells.op(&cell).is_some_and(|w| w.actor == actor)
        {
            return version::stale_snapshot(&collab.cells, cell);
        }
        let outcome = version::stage(&mut collab.cells, actor, cell, value.clone(), seq, base_seq);
        if let WriteOutcome::Applied(stamp) = &outcome {
            if source == CommitSource::UserEdit {
                collab.undo.record(actor, cell, before, value.clone());
            }
            collab.undo.observe_clock(stamp.seq);
        }
        outcome
    };
    log_committed(session, state, actor, cell, value, &outcome, display);
    outcome
}

/// Commits one atomic multi-cell batch under a single sheet-wide `seq`
/// (#4840). Every cell is checked against the same client cursor on a staged
/// clone of the register; if any cell moved past it, the whole batch is refused
/// and neither the register nor the op log changes. On success the author's
/// undo stack receives one group entry and the op log records one
/// `cells_batch` entry carrying every cell, so reconnect replay stays atomic.
pub async fn commit_cell_batch(
    state: &SheetState,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    actor: &str,
    writes: &[(CellKey, Option<String>)],
    base_seq: Option<u64>,
) -> Result<u64, version::StaleWrite> {
    let seq = session.reserve_seq();
    if writes.is_empty() {
        return Ok(seq);
    }
    let changes: Vec<(CellKey, Option<String>, Option<String>)> = {
        let mut states = collab_states().write().await;
        let collab = states
            .entry(sheet_id.to_string())
            .or_insert_with(SheetCollab::new);
        ensure_loaded(collab, session);
        let mut staged = collab.cells.clone();
        let mut accepted = Vec::with_capacity(writes.len());
        for (cell, value) in writes {
            let before = collab.cells.value(cell).map(str::to_string);
            match version::stage(&mut staged, actor, *cell, value.clone(), seq, base_seq) {
                WriteOutcome::Applied(_) => accepted.push((*cell, before, value.clone())),
                WriteOutcome::Stale(stale) => return Err(stale),
            }
        }
        collab.cells = staged;
        if !accepted.is_empty() {
            collab.undo.observe_clock(seq);
            collab.undo.record_group(actor, accepted.clone());
        }
        accepted
    };
    let cells = changes
        .iter()
        .map(|(cell, _, after)| {
            serde_json::json!({
                "row": cell.row,
                "col": cell.col,
                "worksheet_index": cell.worksheet,
                "value": after,
            })
        })
        .collect::<Vec<_>>();
    session.log_op(
        seq,
        actor,
        "cells_batch",
        serde_json::json!({ "cells": cells }),
    );
    session.touch();
    session.schedule_save(state);
    Ok(seq)
}

/// Commits one sorted-row batch into the collaboration register as one atomic
/// undoable change (#4835). Every changed cell gets its own sequence and op-log
/// entry, while the author's undo stack receives a single group entry carrying
/// the pre-sort and post-sort raw cell text.
pub async fn commit_sort_changes(
    session: &Arc<SheetSession>,
    sheet_id: &str,
    actor: &str,
    changes: &[(CellKey, Option<String>, Option<String>)],
) {
    let mut accepted: Vec<(CellKey, u64, Option<String>, Option<String>)> = Vec::new();
    {
        let mut states = collab_states().write().await;
        let collab = states
            .entry(sheet_id.to_string())
            .or_insert_with(SheetCollab::new);
        ensure_loaded(collab, session);
        for (cell, before, after) in changes {
            let seq = session.reserve_seq();
            let outcome = version::stage(&mut collab.cells, actor, *cell, after.clone(), seq, None);
            if let WriteOutcome::Applied(stamp) = outcome {
                accepted.push((*cell, stamp.seq, before.clone(), after.clone()));
            }
        }
        if !accepted.is_empty() {
            if let Some(last_seq) = accepted.iter().map(|(_, seq, _, _)| *seq).max() {
                collab.undo.observe_clock(last_seq);
            }
            collab.undo.record_group(
                actor,
                accepted
                    .iter()
                    .map(|(cell, _, before, after)| (*cell, before.clone(), after.clone()))
                    .collect(),
            );
        }
    }
    for (cell, seq, _, after) in accepted {
        session.log_op(
            seq,
            actor,
            "cell_update",
            serde_json::json!({
                "row": cell.row,
                "col": cell.col,
                "worksheet_index": cell.worksheet,
                "value": after,
            }),
        );
    }
}

/// Records an accepted write in the operation log and schedules persistence.
fn log_committed(
    session: &Arc<SheetSession>,
    state: &SheetState,
    actor: &str,
    cell: CellKey,
    value: Option<String>,
    outcome: &WriteOutcome,
    display: Option<&CellDisplay>,
) {
    let WriteOutcome::Applied(stamp) = outcome else {
        return;
    };
    let mut payload = serde_json::json!({
        "row": cell.row,
        "col": cell.col,
        "worksheet_index": cell.worksheet,
        "value": value,
    });
    if let Some(display) = display {
        if let Some(formula) = &display.formula {
            payload["formula"] = serde_json::json!(formula);
        }
        if let Some(display_value) = &display.display_value {
            payload["display_value"] = serde_json::json!(display_value);
        }
    }
    session.log_op(stamp.seq, actor, "cell_update", payload);
    session.touch();
    session.schedule_save(state);
}
