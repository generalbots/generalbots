//! Offline queue and reconnect merge (#3210).
//!
//! Covers the two halves of the contract: [`reconcile`] (client: how buffered
//! intent is lifted above what the client missed) and [`merge_replay`] (server:
//! how the claim is ranked, deterministically, against the authoritative
//! state).

use super::super::merge::{CellKey, CellOp, CellState};
use super::{merge_replay, reconcile, OfflineQueue, ReplayOp};

fn op(actor: &str, clock: u64, cell: CellKey, value: &str) -> CellOp {
    CellOp::new(actor, clock, cell, Some(value.to_string()))
}

fn replay(cell: CellKey, value: &str, clock: u64) -> ReplayOp {
    ReplayOp {
        cell,
        value: Some(value.to_string()),
        clock,
    }
}

/// Offline-reconnect case: Alice edits a cell while disconnected, Bob edits
/// the same cell on the server with a higher clock. Rebase must preserve
/// Alice's offline intent instead of replaying it verbatim and losing.
#[test]
fn reconnect_rebases_local_intent_over_remote_edit() {
    let cell = CellKey::new(0, 1, 1);
    let mut base = CellState::new();
    base.apply(op("server", 2, cell, "original"));

    let mut queue = OfflineQueue::new("alice");
    queue.observe(2);
    let local = queue.edit(cell, Some("alice offline".to_string()));
    assert_eq!(local.clock, 3);

    let remote = vec![op("bob", 9, cell, "bob online")];
    let result = reconcile(&base, &queue, &remote);

    assert_eq!(result.state.value(&cell), Some("alice offline"));
    assert_eq!(result.replay.len(), 1);
    assert_eq!(result.replay[0].value.as_deref(), Some("alice offline"));
    assert!(
        result.replay[0].clock > 9,
        "replayed op must outrank remote"
    );
    assert_eq!(result.dropped, 0);
}

#[test]
fn reconnect_drops_superseded_pending_edits() {
    let cell = CellKey::new(0, 0, 0);
    let mut queue = OfflineQueue::new("alice");
    queue.edit(cell, Some("draft 1".to_string()));
    queue.edit(cell, Some("draft 2".to_string()));
    queue.edit(cell, Some("final".to_string()));

    let result = reconcile(&CellState::new(), &queue, &[]);

    assert_eq!(result.replay.len(), 1);
    assert_eq!(result.replay[0].value.as_deref(), Some("final"));
    assert_eq!(result.dropped, 2);
    assert_eq!(result.state.value(&cell), Some("final"));
}

/// Two clients offline at the same time, editing the same cell, both
/// reconnect against the same remote op set and exchange their replays.
/// They must end byte-identical regardless of which replay arrives first.
#[test]
fn concurrent_reconnects_converge() {
    let cell = CellKey::new(0, 2, 3);
    let mut base = CellState::new();
    base.apply(op("server", 5, cell, "base"));
    let remote = vec![op("server", 5, cell, "base")];

    let mut alice_q = OfflineQueue::new("alice");
    alice_q.observe(5);
    alice_q.edit(cell, Some("alice".to_string()));
    let mut bob_q = OfflineQueue::new("bob");
    bob_q.observe(5);
    bob_q.edit(cell, Some("bob".to_string()));

    let alice = reconcile(&base, &alice_q, &remote);
    let bob = reconcile(&base, &bob_q, &remote);

    let mut final_alice = alice.state.clone();
    for replay in &bob.replay {
        final_alice.apply(replay.clone());
    }
    let mut final_bob = bob.state.clone();
    for replay in &alice.replay {
        final_bob.apply(replay.clone());
    }

    assert_eq!(final_alice, final_bob);
    assert_eq!(final_alice.value(&cell), Some("bob"));
}

/// Rebase must also outrank high-clock ops already present in the snapshot
/// (not just ops missed during the disconnect), otherwise an offline edit
/// silently loses when the client went offline with a stale clock.
#[test]
fn rebase_outranks_high_clock_in_snapshot() {
    let cell = CellKey::new(0, 0, 0);
    let mut base = CellState::new();
    base.apply(op("server", 50, cell, "server value"));

    let mut queue = OfflineQueue::new("alice");
    queue.edit(cell, Some("offline intent".to_string()));

    let result = reconcile(&base, &queue, &[]);
    assert_eq!(result.state.value(&cell), Some("offline intent"));
    assert!(result.replay[0].clock > 50);
}

#[test]
fn replay_is_idempotent() {
    let cell = CellKey::new(0, 0, 0);
    let mut queue = OfflineQueue::new("alice");
    queue.edit(cell, Some("value".to_string()));
    let result = reconcile(&CellState::new(), &queue, &[]);

    let mut applied_twice = result.state.clone();
    for replay in &result.replay {
        applied_twice.apply(replay.clone());
    }

    assert_eq!(applied_twice, result.state);
}

/// An offline edit on one cell and a missed remote edit on a *different*
/// cell are independent: reconnect must keep both. Naive "last message wins"
/// replay trades one for the other, which is the common real-world co-editing
/// case this queue exists to prevent.
#[test]
fn offline_and_remote_edits_on_different_cells_are_both_retained() {
    let local_cell = CellKey::new(0, 4, 4);
    let remote_cell = CellKey::new(0, 9, 9);

    let mut queue = OfflineQueue::new("alice");
    queue.observe(2);
    queue.edit(local_cell, Some("alice offline".to_string()));

    let remote = vec![op("bob", 20, remote_cell, "bob online")];
    let result = reconcile(&CellState::new(), &queue, &remote);

    assert_eq!(result.state.value(&local_cell), Some("alice offline"));
    assert_eq!(result.state.value(&remote_cell), Some("bob online"));
    assert_eq!(result.state.len(), 2);
    assert_eq!(result.replay.len(), 1);
    assert_eq!(result.replay[0].cell, local_cell);
    assert_eq!(result.dropped, 0);
}

/* ------------------------------------------------------- server merge policy */

/// The core #3210 criterion: the two reconnecting clients both edited the same
/// cell offline. Whichever batch the server applies first, the final state is
/// identical — the actor id decides the tie, not the arrival order.
#[test]
fn server_merge_is_deterministic_across_arrival_order() {
    let cell = CellKey::new(0, 3, 1);
    let mut authoritative = CellState::new();
    authoritative.apply(op("server", 4, cell, "base"));

    let alice = [replay(cell, "alice", 5)];
    let bob = [replay(cell, "bob", 5)];

    let first = merge_replay(&authoritative, "alice", 4, &alice);
    let second = merge_replay(&first.state, "bob", 4, &bob);

    let first_b = merge_replay(&authoritative, "bob", 4, &bob);
    let second_b = merge_replay(&first_b.state, "alice", 4, &alice);

    assert_eq!(second.state, second_b.state);
    assert_eq!(second.state.value(&cell), Some("bob"));
    // Both claims were accepted; the loser was ranked below, not overwritten.
    assert_eq!(second.applied.len(), 1);
    assert_eq!(second.lost, 0);
    assert_eq!(second_b.lost, 1);
}

/// A replay claim never falls below the cursor the client reported, so an edit
/// buffered with a stale local clock still lands after the state it saw.
#[test]
fn server_merge_lifts_a_stale_claim_to_the_cursor() {
    let cell = CellKey::new(0, 0, 0);
    let mut authoritative = CellState::new();
    authoritative.apply(op("server", 30, cell, "server"));
    // The client reports cursor 40 (it saw up to seq 40) but claimed clock 2.
    let claimed = [replay(cell, "offline", 2)];

    let merged = merge_replay(&authoritative, "alice", 40, &claimed);
    assert_eq!(merged.applied.len(), 1);
    assert_eq!(merged.applied[0].clock, 41);
    assert_eq!(merged.state.value(&cell), Some("offline"));
}

/// Earlier offline edits to the same cell are superseded by the last one.
#[test]
fn server_merge_keeps_only_the_last_edit_per_cell() {
    let cell = CellKey::new(0, 1, 0);
    let claimed = [
        replay(cell, "draft", 5),
        replay(cell, "mid", 6),
        replay(cell, "final", 7),
    ];

    let merged = merge_replay(&CellState::new(), "alice", 0, &claimed);
    assert_eq!(merged.superseded, 2);
    assert_eq!(merged.applied.len(), 1);
    assert_eq!(merged.applied[0].value.as_deref(), Some("final"));
    assert_eq!(merged.state.value(&cell), Some("final"));
}

/// A claim that loses to a newer online edit is reported, never silently
/// written over the winner.
#[test]
fn server_merge_reports_a_lost_claim_and_keeps_the_winner() {
    let cell = CellKey::new(0, 2, 2);
    let mut authoritative = CellState::new();
    authoritative.apply(op("bob", 90, cell, "bob online"));

    let merged = merge_replay(&authoritative, "alice", 10, &[replay(cell, "stale", 11)]);
    assert!(merged.applied.is_empty());
    assert_eq!(merged.lost, 1);
    assert_eq!(merged.state.value(&cell), Some("bob online"));
}

/// Independent cells keep both sides' work — the ordinary co-editing case.
#[test]
fn server_merge_keeps_offline_and_remote_cells() {
    let offline = CellKey::new(0, 1, 1);
    let remote = CellKey::new(0, 5, 5);
    let mut authoritative = CellState::new();
    authoritative.apply(op("bob", 8, remote, "bob online"));

    let merged = merge_replay(&authoritative, "alice", 8, &[replay(offline, "mine", 9)]);
    assert_eq!(merged.state.value(&offline), Some("mine"));
    assert_eq!(merged.state.value(&remote), Some("bob online"));
    assert_eq!(merged.applied.len(), 1);
    assert_eq!(merged.lost, 0);
}
