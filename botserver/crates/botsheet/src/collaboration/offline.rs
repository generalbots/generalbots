//! Offline edit queue with rebase-on-reconnect (#2447, #3210).
//!
//! A client that loses its WebSocket currently keeps an offline draft, and on
//! reconnect replays queued ops verbatim on top of whatever the server did in
//! the meantime — with no rebasing, an edit made while offline is discarded if
//! a remote op happened to carry a higher sequence number. `OfflineQueue`
//! buffers local edits while disconnected and `reconcile` folds them back with
//! the missed remote ops using the LWW-Register merge from [`super::merge`].
//!
//! Two policies live here, and they are deliberately different:
//!
//! * [`reconcile`] runs **in the client** before it pushes anything. It folds
//!   the ops it missed into its own view and lifts its buffered edits above
//!   every clock it has observed, so offline intent is not silently lost. The
//!   claim it produces travels in the `offline_replay` frame.
//! * [`merge_replay`] runs **on the server** and is the authority. It never
//!   re-orders an edit by arrival: the rank is `(client clock, actor, op id)`,
//!   the client clock is lifted only to the frame's cursor (a pure function of
//!   the request), and a tie is settled by the actor id. Two clients that
//!   reconnect from the same cursor therefore converge on the same value no
//!   matter which batch the server applies first — instead of the last write
//!   to arrive winning.

use super::merge::{CellKey, CellOp, CellState, LamportClock};
use std::collections::HashMap;

/// Local edits made while the client had no connection, in application order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineQueue {
    actor: String,
    clock: LamportClock,
    pending: Vec<CellOp>,
}

impl OfflineQueue {
    pub fn new(actor: &str) -> Self {
        Self {
            actor: actor.to_string(),
            clock: LamportClock::new(),
            pending: Vec::new(),
        }
    }

    pub fn actor(&self) -> &str {
        &self.actor
    }

    pub fn pending(&self) -> &[CellOp] {
        &self.pending
    }

    /// Fold in the highest remote clock observed before disconnecting so local
    /// edits are causally newer than server edits made before the disconnect.
    pub fn observe(&mut self, remote: u64) {
        self.clock.observe(remote);
    }

    /// Buffer a local cell edit. Returns the op so callers can render/echo it
    /// optimistically in their own grid while offline.
    pub fn edit(&mut self, cell: CellKey, value: Option<String>) -> CellOp {
        let op = CellOp::new(&self.actor, self.clock.tick(), cell, value);
        self.pending.push(op.clone());
        op
    }
}

/// Outcome of folding remote ops and buffered local intent together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileResult {
    /// The converged state after applying remote ops and replayed local ops.
    pub state: CellState,
    /// Local ops the client must push to the server on reconnect.
    pub replay: Vec<CellOp>,
    /// Superseded local edits that were not replayed (older edits to a cell).
    pub dropped: usize,
}

/// Reconcile a snapshot `base` (state at disconnect) with ops the server
/// accepted while offline and the local [`OfflineQueue`].
pub fn reconcile(base: &CellState, queue: &OfflineQueue, remote: &[CellOp]) -> ReconcileResult {
    let mut state = base.clone();
    for op in remote {
        state.apply(op.clone());
    }

    // Only the last local edit per cell carries surviving intent; earlier
    // buffered edits to the same cell are superseded and must not be replayed.
    let mut local_winner: HashMap<CellKey, CellOp> = HashMap::new();
    for op in &queue.pending {
        local_winner.insert(op.cell, op.clone());
    }

    let mut cells: Vec<CellKey> = local_winner.keys().copied().collect();
    cells.sort();

    let mut clock = queue.clock.clone();
    // Seed from the whole converged view (snapshot + missed remote ops), not
    // just the missed ops: a missed op can carry a lower clock than an op that
    // was already in the snapshot, and rebasing must never lower local clocks.
    clock.observe(state.max_clock());

    let mut replay = Vec::with_capacity(cells.len());
    for cell in cells {
        let Some(mut op) = local_winner.get(&cell).cloned() else {
            continue;
        };
        // A different actor won this cell while we were away: rebase our last
        // edit on top of their clock so the offline edit is not silently lost.
        if state
            .op(&cell)
            .is_some_and(|winner| winner.actor != queue.actor)
        {
            op.clock = clock.tick();
            let actor = queue.actor.as_str();
            let clock = op.clock;
            op.id = format!("{actor}:{clock}");
        }
        state.apply(op.clone());
        replay.push(op);
    }

    let dropped = queue.pending.len().saturating_sub(replay.len());
    ReconcileResult {
        state,
        replay,
        dropped,
    }
}

/// One edit from an `offline_replay` frame, as the client claimed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayOp {
    pub cell: CellKey,
    pub value: Option<String>,
    /// The client's Lamport claim. The client computed it with [`reconcile`],
    /// so it is already above everything it had observed at disconnect.
    pub clock: u64,
}

/// What the server did with a replayed batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayMerge {
    /// Converged state after the batch was ranked.
    pub state: CellState,
    /// Ops that became the winner and must be logged, patched and broadcast.
    pub applied: Vec<CellOp>,
    /// Older local edits to the same cell that the client superseded itself.
    pub superseded: usize,
    /// Ops that were ranked below the current winner; their value must not be
    /// written, the client takes the winner instead.
    pub lost: usize,
}

/// Merges a reconnecting client's buffered edits into the authoritative state.
///
/// * `cursor` is the `seq` the client had applied before it went offline.
/// * The claim is lifted to `cursor + 1` at most: a client cannot invent an
///   order out of thin air, but it is never pulled below the state it saw.
/// * Rank is `(clock, actor, op id)` — [`CellState::apply`] settles it. Because
///   the clock is derived only from the request, applying two reconnecting
///   batches in either order converges on the same winner.
pub fn merge_replay(
    authoritative: &CellState,
    actor: &str,
    cursor: u64,
    ops: &[ReplayOp],
) -> ReplayMerge {
    let mut state = authoritative.clone();
    let floor = cursor.saturating_add(1);

    // Only the last edit per cell survives; a client that typed and corrected
    // offline should not have every keystroke replayed.
    let mut latest: HashMap<CellKey, &ReplayOp> = HashMap::new();
    for op in ops {
        latest.insert(op.cell, op);
    }
    let superseded = ops.len().saturating_sub(latest.len());

    let mut cells: Vec<CellKey> = latest.keys().copied().collect();
    cells.sort();

    let mut applied = Vec::with_capacity(cells.len());
    let mut lost = 0usize;
    for cell in cells {
        let Some(op) = latest.get(&cell) else {
            continue;
        };
        let clock = op.clock.max(floor);
        let candidate = CellOp::new(actor, clock, cell, op.value.clone());
        if state.apply(candidate.clone()) {
            applied.push(candidate);
        } else {
            lost += 1;
        }
    }

    ReplayMerge {
        state,
        applied,
        superseded,
        lost,
    }
}

#[cfg(test)]
#[path = "offline_tests.rs"]
mod tests;
