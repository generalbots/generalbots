//! Per-user undo/redo stacks for office documents (#2447, #3210).
//!
//! A single shared undo stack cannot work in a co-edited document: pressing
//! undo would have to guess whose operation to revert, and the shipped clients
//! re-applied a whole snapshot through REST, which silently reverted a peer's
//! newer value. This module keeps **one stack per author**, records an atomic
//! group per user operation (a fill or a paste is one step), and reverts only
//! the caller's own work.
//!
//! Two rules make the result safe against concurrent editing:
//!
//! 1. **Ownership.** An entry is only ever popped from the caller's own stack.
//!    [`UndoManager::undo_as`] additionally proves the requested target *is*
//!    the caller, so a transport bug (or a hostile frame) cannot revert
//!    somebody else's operation.
//! 2. **Current-document guard.** Each change is reverted only while the
//!    caller's own op is still the winner of that cell. If a peer overwrote
//!    the cell meanwhile the change is skipped, never written, so an undo can
//!    never clobber a concurrent edit.
//!
//! The manager does not own the clocks used for ranking: it returns the values
//! to write ([`InverseOp`]) and the transport stamps them as ordinary
//! operations against the live document (see
//! `collaboration::commit_cell_write`). That is what lets an undo of a cell
//! that a peer also touched be evaluated against the current state instead of a
//! snapshot taken when the edit was made.

use super::merge::{CellKey, CellOp, CellState, LamportClock};
use std::collections::HashMap;

/// Default number of operations remembered per author.
pub const DEFAULT_DEPTH: usize = 100;

/// One cell inside an atomic undo step.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CellChange {
    cell: CellKey,
    /// Value to restore when undoing (the text before the edit).
    undo_value: Option<String>,
    /// Value to restore when redoing (the text the edit wrote).
    redo_value: Option<String>,
}

/// One user operation: a single cell edit or a whole fill/paste.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EditRecord {
    changes: Vec<CellChange>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct UserStacks {
    undo: Vec<EditRecord>,
    redo: Vec<EditRecord>,
}

/// A value the transport must write to complete a step. The cell plus the
/// value, nothing else: the caller stamps it against the live document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InverseOp {
    pub cell: CellKey,
    pub value: Option<String>,
}

/// Why a step produced nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoRefusal {
    /// The caller asked to revert an operation authored by somebody else.
    ForeignActor { requested: String },
    /// Every cell of the step was overwritten by another author.
    Overwritten { cell: Option<CellKey> },
}

/// Result of one undo/redo step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOutcome {
    /// Apply these writes through the collaboration transport.
    Applied(UndoStep),
    /// The caller has no history in that direction.
    Empty,
    /// The step was blocked; nothing must be written.
    Refused(UndoRefusal),
}

impl UndoOutcome {
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    pub fn applied(&self) -> &[InverseOp] {
        match self {
            Self::Applied(step) => &step.ops,
            Self::Empty | Self::Refused(_) => &[],
        }
    }
}

/// A step that may be written. `skipped` lists the cells a peer overwrote:
/// the rest of the group is still applied so a paste whose first cell was
/// overtaken is not lost entirely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStep {
    pub actor: String,
    pub ops: Vec<InverseOp>,
    pub skipped: Vec<CellKey>,
}

/// Per-author undo history shared by one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoManager {
    clock: LamportClock,
    depth: usize,
    stacks: HashMap<String, UserStacks>,
}

impl Default for UndoManager {
    fn default() -> Self {
        Self::with_depth(DEFAULT_DEPTH)
    }
}

impl UndoManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// A manager that remembers at most `depth` operations per author. Zero is
    /// treated as one so the depth can come straight from a request field.
    pub fn with_depth(depth: usize) -> Self {
        Self {
            clock: LamportClock::new(),
            depth: depth.max(1),
            stacks: HashMap::new(),
        }
    }

    pub fn max_depth(&self) -> usize {
        self.depth
    }

    /// Highest clock the manager has seen, useful when seeding a reconnecting
    /// client's cursor.
    pub fn clock(&self) -> u64 {
        self.clock.now()
    }

    /// Folds in a clock from an accepted operation so compensations built by
    /// [`Self::apply_local_edit`] are causally newer than it.
    pub fn observe_clock(&mut self, remote: u64) {
        self.clock.observe(remote);
    }

    /// Forgets every stack, used when a document is rebuilt from its op log.
    pub fn reset(&mut self) {
        self.clock = LamportClock::new();
        self.stacks.clear();
    }

    /// `(undo, redo)` depth for one author.
    pub fn depth(&self, actor: &str) -> (usize, usize) {
        match self.stacks.get(actor) {
            Some(stacks) => (stacks.undo.len(), stacks.redo.len()),
            None => (0, 0),
        }
    }

    /// Records one operation that was already accepted by the document: the
    /// value the cell held before it and the value it wrote. Used by the
    /// server, where the operation was stamped by the version cursor, and by
    /// [`Self::apply_local_edit`] for the local model.
    pub fn record(
        &mut self,
        actor: &str,
        cell: CellKey,
        before: Option<String>,
        after: Option<String>,
    ) {
        self.record_group(actor, vec![(cell, before, after)]);
    }

    /// Records an atomic group of changes (one fill, one paste, one undoable
    /// step). A new operation invalidates that author's redo branch only.
    pub fn record_group(
        &mut self,
        actor: &str,
        changes: Vec<(CellKey, Option<String>, Option<String>)>,
    ) {
        let changes: Vec<CellChange> = changes
            .into_iter()
            .map(|(cell, before, after)| CellChange {
                cell,
                undo_value: before,
                redo_value: after,
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let depth = self.depth;
        let stacks = self.stacks.entry(actor.to_string()).or_default();
        stacks.undo.push(EditRecord { changes });
        while stacks.undo.len() > depth {
            stacks.undo.remove(0);
        }
        stacks.redo.clear();
    }

    /// Applies a local edit to `state` and remembers its inverse. This is the
    /// "local model" entry point (a client that owns its own clock); the
    /// server records already-stamped operations with [`Self::record`].
    pub fn apply_local_edit(
        &mut self,
        actor: &str,
        cell: CellKey,
        value: Option<String>,
        state: &mut CellState,
    ) -> CellOp {
        let before = state.value(&cell).map(str::to_string);
        let mut op = CellOp::new(actor, self.clock.tick(), cell, value.clone());
        if let Some(current) = state.op(&cell) {
            self.clock.observe(current.clock);
            op.clock = self.clock.tick();
            op.id = format!("{actor}:{}", op.clock);
        }
        state.apply(op.clone());
        self.record(actor, cell, before, value);
        op
    }

    /// Reverts the caller's most recent operation.
    pub fn undo(&mut self, caller: &str, state: &CellState) -> UndoOutcome {
        self.step(caller, caller, state, false)
    }

    /// Reverts an operation on behalf of `caller`, but only when `target` names
    /// the caller itself. This is the authorization primitive: a frame that
    /// names another author is refused before any stack is touched.
    pub fn undo_as(&mut self, caller: &str, target: &str, state: &CellState) -> UndoOutcome {
        self.step(caller, target, state, false)
    }

    /// Re-applies the caller's most recently undone operation.
    pub fn redo(&mut self, caller: &str, state: &CellState) -> UndoOutcome {
        self.step(caller, caller, state, true)
    }

    /// Same authorization rule as [`Self::undo_as`] for a redo.
    pub fn redo_as(&mut self, caller: &str, target: &str, state: &CellState) -> UndoOutcome {
        self.step(caller, target, state, true)
    }

    /// Walks back the caller's last `steps` operations (Ctrl+Z held down).
    pub fn undo_n(&mut self, caller: &str, steps: usize, state: &CellState) -> Vec<UndoOutcome> {
        (0..steps).map(|_| self.undo(caller, state)).collect()
    }

    fn step(&mut self, caller: &str, target: &str, state: &CellState, redo: bool) -> UndoOutcome {
        if caller != target {
            return UndoOutcome::Refused(UndoRefusal::ForeignActor {
                requested: target.to_string(),
            });
        }
        let Some(stacks) = self.stacks.get_mut(caller) else {
            return UndoOutcome::Empty;
        };
        let (source, other) = if redo {
            (&mut stacks.redo, &mut stacks.undo)
        } else {
            (&mut stacks.undo, &mut stacks.redo)
        };
        let Some(record) = source.pop() else {
            return UndoOutcome::Empty;
        };

        let mut ops = Vec::with_capacity(record.changes.len());
        let mut skipped = Vec::new();
        let mut first_blocked = None;
        for change in &record.changes {
            if !owned_by(state, &change.cell, caller) {
                skipped.push(change.cell);
                first_blocked.get_or_insert(change.cell);
                continue;
            }
            ops.push(InverseOp {
                cell: change.cell,
                value: if redo {
                    change.redo_value.clone()
                } else {
                    change.undo_value.clone()
                },
            });
        }

        if ops.is_empty() {
            // Nothing in the step may be written; the entry is spent either
            // way so the caller is not offered the same refused step forever.
            return UndoOutcome::Refused(UndoRefusal::Overwritten {
                cell: first_blocked,
            });
        }
        other.push(record);
        UndoOutcome::Applied(UndoStep {
            actor: caller.to_string(),
            ops,
            skipped,
        })
    }
}

/// Only revert a cell while the caller's own operation is still the winner.
/// Comparing the actor (not the exact op id) lets a user undo a whole stack of
/// edits to the same cell — every compensating write is itself a new winner by
/// that actor — while any operation from a different actor blocks the step.
fn owned_by(state: &CellState, cell: &CellKey, actor: &str) -> bool {
    state.op(cell).is_some_and(|winner| winner.actor == actor)
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
