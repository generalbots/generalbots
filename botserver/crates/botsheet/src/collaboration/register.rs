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
    log_committed(session, state, actor, cell, value, &outcome);
    outcome
}

/// Records an accepted write in the operation log and schedules persistence.
fn log_committed(
    session: &Arc<SheetSession>,
    state: &SheetState,
    actor: &str,
    cell: CellKey,
    value: Option<String>,
    outcome: &WriteOutcome,
) {
    let WriteOutcome::Applied(stamp) = outcome else {
        return;
    };
    session.log_op(
        stamp.seq,
        actor,
        "cell_update",
        serde_json::json!({
            "row": cell.row,
            "col": cell.col,
            "worksheet_index": cell.worksheet,
            "value": value,
        }),
    );
    session.touch();
    session.schedule_save(state);
}
