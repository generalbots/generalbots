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
}
