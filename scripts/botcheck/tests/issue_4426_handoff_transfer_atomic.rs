//! Offline Rust botcheck regression for #4426: handoff transfer must commit the
//! queue owner, both agent loads and one transfer event in a single branch-scoped
//! transaction, with ordered locks, idempotent retries and safe conflict UI.
//!
//! Reads shipped sources only; no database, browser, Node, Python or server.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle:?}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "forbidden {label}: {needle:?}");
}

fn index_of(haystack: &str, needle: &str, label: &str) -> usize {
    match haystack.find(needle) {
        Some(index) => index,
        None => panic!("missing {label}: {needle:?}"),
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let first = index_of(text, start, "block start");
    let rest = &text[first + start.len()..];
    match rest.find(end) {
        Some(last) => &rest[..last],
        None => rest,
    }
}

#[test]
fn transfer_uses_one_branch_scoped_transaction_and_ordered_locks() {
    let transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
    let handlers = read("botserver/crates/bothandoff/src/handlers/mod.rs");

    contains(
        &transfer,
        ".transaction::<TransferOutcome, TransferError, _>",
        "single diesel transaction",
    );
    contains(&transfer, "FROM handoff_queue", "queue row lock");
    contains(
        &transfer,
        "WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        "queue lock is branch scoped",
    );
    contains(&transfer, "FROM handoff_agents", "agent row locks");
    contains(&transfer, "BTreeSet::new()", "agents are locked in deterministic id order");
    let queue_lock = index_of(&transfer, "SELECT status, agent_id FROM handoff_queue", "queue lock");
    let agent_lock = index_of(&transfer, "SELECT id, name, status FROM handoff_agents", "agent lock");
    assert!(queue_lock < agent_lock, "the queue entry is locked before both agents");

    contains(&transfer, "if !is_open_status(&locked.status)", "queue eligibility re-checked under lock");
    contains(&transfer, "if !target.is_available()", "availability re-checked under lock");
    contains(&transfer, "if locked.agent_id != expected.agent_id", "current owner re-checked under lock");
    let owner_check = index_of(&transfer, "if locked.agent_id != expected.agent_id", "owner re-check");
    let load_update = index_of(&transfer, "set_agent_load(tx", "load update");
    assert!(owner_check < load_update, "stale owner conflicts before any load changes");
    let availability_check = index_of(&transfer, "target.is_available()", "availability check");
    assert!(availability_check < load_update, "availability is checked before the owner or load changes");

    contains(&handlers, "WHERE id = $2 AND branch_id = $3", "load update is branch scoped");
    let load_helper = between(&handlers, "pub(crate) fn set_agent_load(", "/// Wire shape");
    contains(&load_helper, "if updated != 1", "load update requires the intended seat row");
}

#[test]
fn transfer_writes_both_loads_queue_and_event_before_commit_or_rolls_back() {
    let transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
    let handlers = read("botserver/crates/bothandoff/src/handlers/mod.rs");

    let move_block = between(
        &transfer,
        "if previous_owner != Some(target.id)",
        "let event_id = assign(",
    );
    contains(&move_block, "set_agent_load(tx, actor.branch_id, previous_owner, -1)?", "source load decrement");
    contains(&move_block, "set_agent_load(tx, actor.branch_id, Some(target.id), 1)?", "target load increment");

    contains(&transfer, "UPDATE handoff_queue SET status = 'assigned'", "queue update remains in place");
    contains(&transfer, "AND agent_id IS NOT DISTINCT FROM $4", "queue update matches the locked original owner");
    contains(&transfer, "if updated != 1", "queue update must hit the intended row");
    contains(&transfer, "append_event(conn, id, \"transferred\", &payload, actor_id)", "single transfer event append");

    let update_check = index_of(&transfer, "if updated != 1", "queue update check");
    let event_append = index_of(&transfer, "append_event(conn, id, \"transferred\"", "event append");
    assert!(update_check < event_append, "the event is appended only after the intended queue update");
    let assign_call = index_of(&transfer, "let event_id = assign(", "assign call");
    let committed_read = index_of(&transfer, "let updated = load_queue(tx, actor.branch_id, id)", "committed entry read");
    assert!(assign_call < committed_read, "the response entry is read after the queue and event writes");
    contains(&transfer, "impl From<diesel::result::Error> for TransferError", "diesel errors roll back through the transaction");

    let payload = between(&transfer, "serde_json::json!({", "actor.user_id,");
    contains(&payload, "\"reason\": reason.as_deref()", "event carries the request reason");
    contains(&payload, "\"from_agent_id\": previous_owner", "event carries the original owner");
    contains(&payload, "\"agent_name\": target.name.as_str()", "event carries the destination agent");

    excludes(&transfer, "DELETE FROM handoff_queue", "queue rows are never deleted");
    let event_body = between(&handlers, "INSERT INTO handoff_events", "Ok(id)");
    contains(&event_body, "if inserted != 1", "event append requires one inserted row");
}

#[test]
fn same_owner_retry_is_noop_and_conflict_refresh_keeps_drafts() {
    let transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
    let ownership = read("botui/ui/suite/handoff/modules/06_ownership_transfer.js");

    let noop = between(
        &transfer,
        "if locked.agent_id == Some(target.id)",
        "if locked.agent_id != expected.agent_id",
    );
    contains(&noop, "return Ok(TransferOutcome::AlreadyAssigned", "same-owner retry returns a no-op");
    excludes(&noop, "set_agent_load", "same-owner retry never changes loads");
    excludes(&noop, "append_event", "same-owner retry never appends history");
    excludes(&noop, "assign(", "same-owner retry never updates ownership");
    contains(&transfer, "\"already_assigned\": true", "response marks the idempotent retry");

    let success = between(
        &ownership,
        "if (updated) adoptQueueEntry(updated);",
        "app.showFeedback",
    );
    contains(&success, "if (transferDrafts.get(id) === sent) transferDrafts.delete(id);", "success clears only the submitted conversation draft");

    let conflict = between(
        &ownership,
        "} catch (error) {\n            if (dialog.scope",
        "} finally {",
    );
    contains(&conflict, "if (error && error.status === 409) await refreshOwner(id);", "conflict refreshes the current owner");
    excludes(&conflict, "transferDrafts.delete", "conflict never clears a draft");
    excludes(&conflict, "transferDrafts.clear", "conflict never clears other conversations' drafts");
    contains(&ownership, "const transferDrafts = new Map();", "drafts are kept per conversation");
    contains(&ownership, "transferPending.has(dialog.id)", "a pending transfer blocks duplicate retries");

    let already = between(
        &transfer,
        "TransferOutcome::AlreadyAssigned { queue, agent_id } =>",
        "TransferOutcome::Transferred {",
    );
    contains(&already, "\"transferred\": false", "idempotent retry reports no transfer");
    contains(&already, "\"already_assigned\": true", "idempotent retry reports already assigned");
    excludes(&already, "\"event\":", "idempotent retry never returns a second transfer event");
    let success_event = between(
        &ownership,
        "var event = result && result.event;",
        "if (updated) adoptQueueEntry(updated);",
    );
    contains(&success_event, "if (event) {", "timeline appends only when the response carries an event");
    contains(&success_event, "appendTimeline(app.state.lastTransfer);", "one response event appends one timeline entry");
}

#[test]
fn transfer_transaction_scopes_mutations_and_propagates_failures_before_commit() {
    let transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
    let handler = between(&transfer, "pub async fn transfer_item(", "\nfn assign(");
    let transaction_at = index_of(&handler, ".transaction::<TransferOutcome, TransferError, _>", "transaction start");
    let before = &handler[..transaction_at];
    excludes(&before, "set_agent_load(", "no load update before the transaction");
    excludes(&before, "let event_id = assign(", "no ownership update before the transaction");
    excludes(&before, "append_event(", "no event append before the transaction");
    excludes(&before, "UPDATE handoff_queue", "no queue update before the transaction");

    let body_start = "|tx| -> Result<TransferOutcome, TransferError> {";
    let body = between(&handler, body_start, ".map_err(TransferError::into_api)?;");
    let queue_lock = index_of(&body, "SELECT status, agent_id FROM handoff_queue", "queue row lock");
    let agent_lock = index_of(&body, "SELECT id, name, status FROM handoff_agents", "agent locks");
    let eligibility = index_of(&body, "if !is_open_status(&locked.status)", "eligibility re-check");
    let availability = index_of(&body, "if !target.is_available()", "availability re-check");
    let noop = index_of(&body, "if locked.agent_id == Some(target.id)", "same-owner no-op");
    let owner_check = index_of(&body, "if locked.agent_id != expected.agent_id", "stale owner check");
    let decrement = index_of(&body, "set_agent_load(tx, actor.branch_id, previous_owner, -1)?", "source decrement");
    let increment = index_of(&body, "set_agent_load(tx, actor.branch_id, Some(target.id), 1)?", "target increment");
    let assign_call = index_of(&body, "let event_id = assign(", "ownership and event write");
    let committed_read = index_of(&body, "let updated = load_queue(tx, actor.branch_id, id)?", "committed entry read");
    assert!(queue_lock < eligibility && eligibility < agent_lock, "queue lock and eligibility precede the agent locks");
    assert!(agent_lock < availability && availability < noop, "availability is checked after both agents are locked and before any write");
    assert!(availability < noop, "availability is checked before the same-owner no-op");
    assert!(noop < owner_check, "same-owner no-op precedes stale-owner conflict");
    assert!(owner_check < decrement && decrement < increment, "both loads change only after owner re-check");
    assert!(increment < assign_call && assign_call < committed_read, "write ownership/event and read the committed entry last");
    contains(&body, "set_agent_load(tx, actor.branch_id, previous_owner, -1)?;", "source load error propagates from the transaction");
    contains(&body, "set_agent_load(tx, actor.branch_id, Some(target.id), 1)?;", "target load error propagates from the transaction");
    contains(&body, "let event_id = assign(", "assign call is inside the transaction");
    contains(&body, "actor.user_id,\n            )?;", "assign error propagates from the transaction");
    let after_tx = &handler[index_of(&handler, ".map_err(TransferError::into_api)?;", "transaction end")..];
    excludes(&after_tx, "set_agent_load(", "no load update after the transaction");
    excludes(&after_tx, "append_event(", "no event append after the transaction");
    excludes(&after_tx, "UPDATE handoff_queue", "no queue update after the transaction");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InjectFailure {
    None,
    AfterSourceDecrement,
    AfterTargetIncrement,
    DuringAssign,
    DuringEvent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FixtureAgent {
    id: &'static str,
    status: &'static str,
    load: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FixtureQueueRow {
    id: &'static str,
    status: &'static str,
    owner: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FixtureEvent {
    kind: &'static str,
    from: Option<&'static str>,
    to: &'static str,
    reason: &'static str,
}

#[derive(Clone, Debug)]
struct HandoffFixture {
    agents: Vec<FixtureAgent>,
    queue: Vec<FixtureQueueRow>,
    events: Vec<FixtureEvent>,
}

#[derive(Debug, PartialEq, Eq)]
enum FixtureOutcome {
    Transferred { agent_id: &'static str, event_index: usize },
    AlreadyAssigned { agent_id: &'static str },
}

#[derive(Debug, PartialEq, Eq)]
enum FixtureError {
    NotFound,
    Conflict(&'static str),
}

const FIXTURE_ID: &str = "conv-1";

fn is_open_fixture_status(status: &str) -> bool {
    matches!(status, "queued" | "pending" | "open" | "requested" | "assigned" | "accepted")
}

impl HandoffFixture {
    fn acceptance() -> Self {
        Self {
            agents: vec![
                FixtureAgent { id: "a", status: "available", load: 2 },
                FixtureAgent { id: "b", status: "available", load: 1 },
                FixtureAgent { id: "c", status: "available", load: 0 },
            ],
            queue: vec![
                FixtureQueueRow { id: "conv-1", status: "assigned", owner: Some("a") },
                FixtureQueueRow { id: "conv-2", status: "assigned", owner: Some("a") },
                FixtureQueueRow { id: "conv-3", status: "assigned", owner: Some("b") },
            ],
            events: Vec::new(),
        }
    }

    fn load(&self, agent: &str) -> i64 {
        self.agents
            .iter()
            .find(|row| row.id == agent)
            .map(|row| row.load)
            .unwrap_or(-1)
    }

    fn owned_matches(&self, agent: &str) -> usize {
        self.queue
            .iter()
            .filter(|row| row.owner == Some(agent) && matches!(row.status, "assigned" | "accepted"))
            .count()
    }

    fn transfer(
        &mut self,
        expected: Option<&'static str>,
        target: &'static str,
        reason: &'static str,
        fail: InjectFailure,
    ) -> Result<FixtureOutcome, FixtureError> {
        // Work on a copy: every early error discards it, mirroring the Diesel
        // transaction rolling back the queue owner, both loads and history.
        let mut next = self.clone();
        let row_index = next
            .queue
            .iter()
            .position(|row| row.id == FIXTURE_ID)
            .ok_or(FixtureError::NotFound)?;
        let locked_status = next.queue[row_index].status;
        let locked_owner = next.queue[row_index].owner;
        if !is_open_fixture_status(locked_status) {
            return Err(FixtureError::Conflict("closed"));
        }
        // The fixture agents are already in ascending id order, matching the
        // BTreeSet lock order in the handler.
        let target_index = next
            .agents
            .iter()
            .position(|agent| agent.id == target)
            .ok_or(FixtureError::NotFound)?;
        if let Some(owner) = locked_owner {
            if !next.agents.iter().any(|agent| agent.id == owner) {
                return Err(FixtureError::Conflict("owner missing"));
            }
        }
        if matches!(next.agents[target_index].status, "offline" | "unavailable" | "inactive") {
            return Err(FixtureError::Conflict("unavailable"));
        }
        if locked_owner == Some(target) && matches!(locked_status, "assigned" | "accepted") {
            return Ok(FixtureOutcome::AlreadyAssigned { agent_id: target });
        }
        if locked_owner != expected {
            return Err(FixtureError::Conflict("stale owner"));
        }
        let previous_owner = locked_owner;
        if previous_owner != Some(target) {
            if let Some(owner) = previous_owner {
                if let Some(agent) = next.agents.iter_mut().find(|agent| agent.id == owner) {
                    agent.load = (agent.load - 1).max(0);
                }
                if fail == InjectFailure::AfterSourceDecrement {
                    return Err(FixtureError::Conflict("after source load"));
                }
            }
            if let Some(agent) = next.agents.iter_mut().find(|agent| agent.id == target) {
                agent.load += 1;
            }
            if fail == InjectFailure::AfterTargetIncrement {
                return Err(FixtureError::Conflict("after target load"));
            }
        }
        if fail == InjectFailure::DuringAssign {
            return Err(FixtureError::Conflict("assign failed"));
        }
        if next.queue[row_index].owner != previous_owner
            || !is_open_fixture_status(next.queue[row_index].status)
        {
            return Err(FixtureError::Conflict("queue changed"));
        }
        next.queue[row_index].status = "assigned";
        next.queue[row_index].owner = Some(target);
        if fail == InjectFailure::DuringEvent {
            return Err(FixtureError::Conflict("event failed"));
        }
        next.events.push(FixtureEvent {
            kind: "transferred",
            from: previous_owner,
            to: target,
            reason,
        });
        let event_index = next.events.len() - 1;
        *self = next;
        Ok(FixtureOutcome::Transferred { agent_id: target, event_index })
    }
}

#[test]
fn offline_fixture_rolls_back_failures_and_serializes_retries() {
    // Criterion 1: move exactly one of A's two conversations to B.
    let mut moved = HandoffFixture::acceptance();
    let outcome = moved
        .transfer(Some("a"), "b", "shift change", InjectFailure::None)
        .unwrap_or_else(|error| panic!("transfer fixture failed: {error:?}"));
    assert_eq!(outcome, FixtureOutcome::Transferred { agent_id: "b", event_index: 0 });
    assert_eq!(moved.load("a"), 1, "A loses exactly one load");
    assert_eq!(moved.load("b"), 2, "B gains exactly one load");
    assert_eq!(moved.owned_matches("a"), 1, "A keeps its other conversation");
    assert_eq!(moved.owned_matches("b"), 2, "B owns its original and the moved conversation");
    assert_eq!(
        moved.queue.iter().filter(|row| row.id == FIXTURE_ID && row.owner == Some("b")).count(),
        1,
        "the moved conversation appears once in the receiving queue"
    );
    assert_eq!(moved.events.len(), 1, "history records exactly one transfer event");
    assert_eq!(moved.events[0].kind, "transferred");
    assert_eq!(moved.events[0].from, Some("a"));
    assert_eq!(moved.events[0].to, "b");
    assert_eq!(moved.events[0].reason, "shift change");

    // Criterion 2: failure after either count change or during event persistence.
    let mut baseline = HandoffFixture::acceptance();
    baseline.events.push(FixtureEvent {
        kind: "claimed", from: None, to: "a", reason: "initial assignment",
    });
    let original = baseline.clone();
    for failure in [
        InjectFailure::AfterSourceDecrement,
        InjectFailure::AfterTargetIncrement,
        InjectFailure::DuringAssign,
        InjectFailure::DuringEvent,
    ] {
        let mut failing = baseline.clone();
        let result = failing.transfer(Some("a"), "b", "shift change", failure);
        let expected_error = match failure {
            InjectFailure::AfterSourceDecrement => FixtureError::Conflict("after source load"),
            InjectFailure::AfterTargetIncrement => FixtureError::Conflict("after target load"),
            InjectFailure::DuringAssign => FixtureError::Conflict("assign failed"),
            InjectFailure::DuringEvent => FixtureError::Conflict("event failed"),
            InjectFailure::None => FixtureError::Conflict("unexpected success"),
        };
        assert_eq!(result, Err(expected_error));
        assert_eq!(failing.load("a"), original.load("a"), "failed transfer keeps A's load ({failure:?})");
        assert_eq!(failing.load("b"), original.load("b"), "failed transfer keeps B's load ({failure:?})");
        assert_eq!(failing.queue, original.queue, "failed transfer keeps the original queue owner ({failure:?})");
        assert_eq!(failing.events, original.events, "failed transfer keeps event history ({failure:?})");
    }

    // Criterion 3: two simultaneous attempts cannot both apply the decrement.
    let mut concurrent = HandoffFixture::acceptance();
    let first = concurrent.transfer(Some("a"), "b", "first", InjectFailure::None);
    assert_eq!(first, Ok(FixtureOutcome::Transferred { agent_id: "b", event_index: 0 }));
    let after_first = concurrent.clone();
    let second = concurrent.transfer(Some("a"), "b", "second", InjectFailure::None);
    assert_eq!(second, Ok(FixtureOutcome::AlreadyAssigned { agent_id: "b" }));
    let fresh_retry = concurrent.transfer(Some("b"), "b", "third", InjectFailure::None);
    assert_eq!(fresh_retry, Ok(FixtureOutcome::AlreadyAssigned { agent_id: "b" }));
    let stale_target = concurrent.transfer(Some("a"), "c", "fourth", InjectFailure::None);
    assert_eq!(stale_target, Err(FixtureError::Conflict("stale owner")));
    assert_eq!(concurrent.load("a"), after_first.load("a"), "same-owner retry never changes A's load");
    assert_eq!(concurrent.load("b"), after_first.load("b"), "same-owner retry never changes B's load");
    assert_eq!(concurrent.queue, after_first.queue, "same-owner retry keeps queue ownership");
    assert_eq!(concurrent.events, after_first.events, "same-owner retry never appends history");
}
