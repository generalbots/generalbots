//! Two-replica behaviour of the durable revision (#3716).
//!
//! The staging fixture this issue asks for (two server replicas, five browser
//! contexts) needs a running server and is the driver's UAT. These tests pin the
//! decision the server makes for each interleaving offline: the helpers are the
//! exact functions the handlers call inside the resource lock, so a regression
//! in the sequencing rules fails here before it becomes a lost operation.

use std::collections::BTreeMap;

use super::{plan_op, replay_state, replays, ReplayState};

/// The durable resource state the handlers keep in PostgreSQL, modelled with
/// the serialisation the advisory lock provides: one append at a time.
#[derive(Debug, Default)]
struct Resource {
    current: i64,
    log: Vec<i64>,
    clients: BTreeMap<(String, String), (i64, i64, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Accepted {
        lamport: i64,
        conflict: bool,
        current: i64,
    },
    Replayed {
        lamport: i64,
    },
}

impl Resource {
    fn submit(&mut self, actor: &str, client_op_id: &str, base_version: i64) -> Outcome {
        let key = (actor.to_string(), client_op_id.to_string());
        if !client_op_id.is_empty() {
            if let Some((lamport, _, _)) = self.clients.get(&key) {
                return Outcome::Replayed { lamport: *lamport };
            }
        }
        let latest = self.log.last().copied().unwrap_or(0);
        let plan = plan_op(self.current, latest, base_version);
        self.log.push(plan.lamport);
        if !plan.conflict {
            self.current = plan.new_version;
        }
        if !client_op_id.is_empty() {
            self.clients
                .insert(key, (plan.lamport, base_version, plan.conflict));
        }
        Outcome::Accepted {
            lamport: plan.lamport,
            conflict: plan.conflict,
            current: self.current,
        }
    }
}

/// Two replicas submitting from the same base must not receive one revision.
#[test]
fn two_replicas_cannot_share_a_lamport() {
    let mut resource = Resource::default();
    let first = resource.submit("alice@example.test", "", 0);
    let second = resource.submit("bob@example.test", "", 0);

    assert_eq!(
        first,
        Outcome::Accepted {
            lamport: 1,
            conflict: false,
            current: 1
        }
    );
    assert_eq!(
        second,
        Outcome::Accepted {
            lamport: 2,
            conflict: true,
            current: 1
        },
        "the second replica saw base 0, so its op is concurrent, not a new revision"
    );
    assert_eq!(resource.log, vec![1, 2]);
    assert_eq!(
        resource.current, 1,
        "a conflicting op must not advance the converged revision"
    );
}

/// A conflict appended after another conflict keeps a distinct stamp even
/// though neither advanced `current_version`.
#[test]
fn conflicting_ops_from_one_base_get_distinct_stamps() {
    let mut resource = Resource::default();
    resource.submit("alice@example.test", "", 0);
    let bob = resource.submit("bob@example.test", "", 0);
    let carol = resource.submit("carol@example.test", "", 0);

    let (bob_lamport, carol_lamport) = match (bob, carol) {
        (Outcome::Accepted { lamport: b, .. }, Outcome::Accepted { lamport: c, .. }) => (b, c),
        other => panic!("expected two accepted conflicts, got {other:?}"),
    };
    assert_eq!(
        (bob_lamport, carol_lamport),
        (2, 3),
        "the stamp must clear the log, not only the converged revision"
    );
    assert_eq!(resource.current, 1);
}

/// A rolling restart loses the HTTP response, not the committed operation.
#[test]
fn a_retried_submission_returns_the_committed_revision() {
    let mut resource = Resource::default();
    let first = resource.submit("alice@example.test", "op-42", 0);
    let retry = resource.submit("alice@example.test", "op-42", 0);

    assert_eq!(
        first,
        Outcome::Accepted {
            lamport: 1,
            conflict: false,
            current: 1
        }
    );
    assert_eq!(retry, Outcome::Replayed { lamport: 1 });
    assert_eq!(resource.log, vec![1], "the retry appended a second op");
    assert_eq!(resource.current, 1);
}

/// A different actor reusing the same key is not a replay of somebody else's
/// operation: the key is scoped by actor.
#[test]
fn an_idempotency_key_is_scoped_by_actor() {
    let mut resource = Resource::default();
    resource.submit("alice@example.test", "op-1", 0);
    let other = resource.submit("bob@example.test", "op-1", 0);
    assert!(matches!(other, Outcome::Accepted { conflict: true, .. }));
    assert_eq!(resource.log.len(), 2);
}

/// A lagging replica that claims a revision above the durable one must resync.
#[test]
fn a_cursor_ahead_of_the_durable_revision_requires_resync() {
    assert_eq!(replay_state(7, 5, 1, false), ReplayState::Resync);
    assert_eq!(replay_state(6, 5, 1, false), ReplayState::Resync);
    assert_eq!(replay_state(5, 5, 1, false), ReplayState::Resume);
}

/// A cursor below the retained floor would replay a gap and must resync.
#[test]
fn a_cursor_below_the_retained_floor_requires_resync() {
    assert_eq!(replay_state(10, 60, 40, false), ReplayState::Resync);
    assert_eq!(replay_state(38, 60, 40, false), ReplayState::Resync);
    assert_eq!(
        replay_state(39, 60, 40, false),
        ReplayState::Resume,
        "39 is the revision just before the retained floor; 40 is present"
    );
}

/// A conflicting operation carries a stamp above the converged revision, and a
/// client that applied it must be allowed to resume from that stamp.
#[test]
fn a_conflict_stamp_above_the_converged_revision_still_resumes() {
    // current_version = 1, log = [1 (applied), 2 (conflict)].
    assert_eq!(replay_state(2, 2, 1, false), ReplayState::Resume);
    assert_eq!(replay_state(3, 2, 1, false), ReplayState::Resync);
}

/// A first sync and a resync reload the body; only a confirmed cursor replays.
#[test]
fn a_first_sync_and_a_resync_start_from_the_body() {
    assert!(!replays(ReplayState::FirstSync));
    assert!(!replays(ReplayState::Resync));
    assert!(replays(ReplayState::Resume));
}

/// A stamp written before the serialised writer may name two operations; the
/// client cannot know which it applied, so it reloads.
#[test]
fn a_legacy_shared_stamp_requires_resync() {
    assert_eq!(replay_state(5, 9, 1, true), ReplayState::Resync);
}

/// Paging: the next cursor is the last returned revision, and a short page ends
/// the replay without inventing a gap.
#[test]
fn a_page_cursor_advances_to_the_last_returned_revision() {
    let log = [6_i64, 7, 8];
    let page = |since: i64, limit: usize| -> (Vec<i64>, bool, i64) {
        let mut rows: Vec<i64> = log.iter().copied().filter(|seq| *seq > since).collect();
        let has_more = rows.len() > limit;
        rows.truncate(limit);
        let next = rows.last().copied().unwrap_or(since);
        (rows, has_more, next)
    };

    let (first, has_more, next) = page(5, 2);
    assert_eq!(first, vec![6, 7]);
    assert!(has_more);
    let (second, has_more, next_second) = page(next, 2);
    assert_eq!(second, vec![8]);
    assert!(!has_more);
    assert_eq!(next_second, 8);
}
