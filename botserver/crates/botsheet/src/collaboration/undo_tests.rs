//! Behaviour of the per-author undo stacks (#3210).
//!
//! The cases mirror the acceptance criteria: undoing one author's step while
//! another author edited concurrently, refusing an operation authored by
//! somebody else, and the "one paste is one step" grouping.

use super::super::merge::{CellKey, CellOp, CellState};
use super::{InverseOp, UndoManager, UndoOutcome, UndoRefusal};

fn cell(row: u32) -> CellKey {
    CellKey::new(0, row, 0)
}

fn value(state: &CellState, c: CellKey) -> Option<String> {
    state.value(&c).map(str::to_string)
}

fn applied(outcome: UndoOutcome) -> (Vec<InverseOp>, Vec<CellKey>) {
    match outcome {
        UndoOutcome::Applied(step) => (step.ops, step.skipped),
        other => panic!("expected an applied step, got {other:?}"),
    }
}

#[test]
fn undo_only_reverts_the_callers_edit() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let alice_cell = cell(0);
    let bob_cell = cell(1);

    manager.apply_local_edit("alice", alice_cell, Some("alice".into()), &mut state);
    manager.apply_local_edit("bob", bob_cell, Some("bob".into()), &mut state);

    let (ops, skipped) = applied(manager.undo("alice", &state));
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].cell, alice_cell);
    assert_eq!(ops[0].value, None);
    assert!(skipped.is_empty());
    state.apply(CellOp::new("alice", manager.clock() + 1, alice_cell, None));
    assert_eq!(value(&state, alice_cell), None);
    assert_eq!(value(&state, bob_cell), Some("bob".to_string()));
}

#[test]
fn undo_never_clobbers_a_later_remote_edit() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let target = cell(0);

    manager.apply_local_edit("alice", target, Some("alice".into()), &mut state);
    let remote = CellOp::new("bob", 100, target, Some("bob".into()));
    state.apply(remote);

    assert_eq!(
        manager.undo("alice", &state),
        UndoOutcome::Refused(UndoRefusal::Overwritten { cell: Some(target) })
    );
    assert_eq!(value(&state, target), Some("bob".to_string()));
    // The refused step is spent, so a second Ctrl+Z is empty instead of
    // retrying the same blocked entry forever.
    assert_eq!(manager.undo("alice", &state), UndoOutcome::Empty);
}

#[test]
fn redo_restores_after_undo() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let target = cell(0);

    manager.apply_local_edit("alice", target, Some("alice".into()), &mut state);
    let (ops, _) = applied(manager.undo("alice", &state));
    assert_eq!(ops[0].value, None);

    let (ops, _) = applied(manager.redo("alice", &state));
    assert_eq!(ops[0].value.as_deref(), Some("alice"));
    assert_eq!(manager.depth("alice"), (1, 0));
}

#[test]
fn stacks_are_isolated_per_user() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let alice_a = cell(0);
    let alice_b = cell(1);
    let bob_cell = cell(2);

    manager.apply_local_edit("alice", alice_a, Some("a1".into()), &mut state);
    manager.apply_local_edit("alice", alice_b, Some("a2".into()), &mut state);
    manager.apply_local_edit("bob", bob_cell, Some("b1".into()), &mut state);

    assert_eq!(manager.depth("alice"), (2, 0));
    assert!(manager.undo("alice", &state).is_applied());
    assert!(manager.undo("alice", &state).is_applied());
    assert_eq!(manager.undo("alice", &state), UndoOutcome::Empty);
    // Bob's step is untouched by both of Alice's undos.
    assert_eq!(manager.depth("bob"), (1, 0));
    assert!(manager.undo("bob", &state).is_applied());
}

/// A user who edited the same cell twice must be able to undo twice: the first
/// compensation restores the previous text and becomes the new winner by that
/// same author, the second removes the original edit.
#[test]
fn repeated_undo_of_same_cell_reverts_full_local_history() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let target = cell(0);

    manager.apply_local_edit("alice", target, Some("first".into()), &mut state);
    manager.apply_local_edit("alice", target, Some("second".into()), &mut state);

    let (ops, _) = applied(manager.undo("alice", &state));
    assert_eq!(ops[0].value.as_deref(), Some("first"));
    state.apply(CellOp::new("alice", 50, target, ops[0].value.clone()));

    let (ops, _) = applied(manager.undo("alice", &state));
    assert_eq!(ops[0].value, None);
}

#[test]
fn undo_keeps_remote_op_on_another_cell() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let mine = cell(0);
    let theirs = cell(1);

    manager.apply_local_edit("alice", mine, Some("mine".into()), &mut state);
    state.apply(CellOp::new("bob", 42, theirs, Some("theirs".into())));

    let (ops, _) = applied(manager.undo("alice", &state));
    assert_eq!(ops[0].cell, mine);
    assert_eq!(value(&state, theirs), Some("theirs".to_string()));
}

/// Authorization: a caller cannot revert an operation authored by somebody
/// else, even if the transport is asked to do it explicitly.
#[test]
fn refuses_to_undo_another_users_operation() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let target = cell(0);

    manager.apply_local_edit("bob", target, Some("bob".into()), &mut state);

    assert_eq!(
        manager.undo_as("alice", "bob", &state),
        UndoOutcome::Refused(UndoRefusal::ForeignActor {
            requested: "bob".to_string()
        })
    );
    // Refusing touched nothing: Bob's history and the cell are intact.
    assert_eq!(manager.depth("bob"), (1, 0));
    assert_eq!(value(&state, target), Some("bob".to_string()));

    // The caller may still undo its own step.
    manager.apply_local_edit("alice", cell(1), Some("alice".into()), &mut state);
    assert!(manager.undo_as("alice", "alice", &state).is_applied());
}

/// A paste is one undo step: all of its cells come back, and a peer who
/// overwrote a single cell only loses that one cell of the step.
#[test]
fn undo_group_reverts_every_cell_and_skips_overwritten_ones() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    let a = cell(0);
    let b = cell(1);
    let c = cell(2);

    manager.record_group(
        "alice",
        vec![
            (a, None, Some("1".into())),
            (b, Some("old".into()), Some("2".into())),
            (c, None, Some("3".into())),
        ],
    );
    for (cell, text) in [(a, "1"), (b, "2"), (c, "3")] {
        state.apply(CellOp::new("alice", 10, cell, Some(text.into())));
    }
    // A peer wins cell `b` while Alice still has the step on her stack.
    state.apply(CellOp::new("bob", 20, b, Some("peer".into())));

    let (ops, skipped) = applied(manager.undo("alice", &state));
    assert_eq!(ops.len(), 2);
    assert_eq!(skipped, vec![b]);
    assert_eq!(ops[0].value, None);
    assert_eq!(ops[1].cell, c);
    assert_eq!(ops[1].value, None);
}

#[test]
fn undo_n_walks_back_the_last_n_operations() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();
    for row in 0..3 {
        manager.apply_local_edit("alice", cell(row), Some("v".into()), &mut state);
    }

    let outcomes = manager.undo_n("alice", 2, &state);
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(UndoOutcome::is_applied));
    assert_eq!(manager.depth("alice"), (1, 2));
    assert_eq!(manager.undo_n("alice", 5, &state).len(), 5);
}

/// A new operation discards only that author's redo branch.
#[test]
fn new_operation_clears_only_the_authors_redo_branch() {
    let mut state = CellState::new();
    let mut manager = UndoManager::new();

    manager.apply_local_edit("alice", cell(0), Some("a".into()), &mut state);
    manager.apply_local_edit("bob", cell(1), Some("b".into()), &mut state);
    assert!(manager.undo("bob", &state).is_applied());
    assert_eq!(manager.depth("bob"), (0, 1));

    manager.record("alice", cell(2), None, Some("a2".into()));
    assert_eq!(manager.depth("alice"), (2, 0));
    // Bob's redo entry survived Alice's new operation.
    assert_eq!(manager.depth("bob"), (0, 1));
}

#[test]
fn depth_is_capped_per_author() {
    let mut state = CellState::new();
    let mut manager = UndoManager::with_depth(2);
    for row in 0..5 {
        manager.apply_local_edit("alice", cell(row), Some("v".into()), &mut state);
    }
    assert_eq!(manager.depth("alice"), (2, 0));
    assert_eq!(manager.max_depth(), 2);
}

#[test]
fn empty_records_are_ignored() {
    let mut manager = UndoManager::new();
    manager.record_group("alice", Vec::new());
    assert_eq!(manager.depth("alice"), (0, 0));
    assert_eq!(manager.undo("alice", &CellState::new()), UndoOutcome::Empty);
    assert_eq!(manager.redo("alice", &CellState::new()), UndoOutcome::Empty);
}
