//! Offline Rust botcheck regression for #4425: attendant session transfers
//! commit owner, queue, lifecycle state, count and history in one branch-scoped
//! transaction, keep retries idempotent and never leave routed history behind a
//! failed, invalid, concurrent or audit-only save.
//!
//! Reads shipped sources only and runs deterministic in-memory fixtures; no
//! database, browser, Node, Python or server.

use std::fs;
use std::path::PathBuf;

#[path = "../apps-ui/shared_support/deterministic_memory_fixture_acceptance.rs"]
mod fixture;
use fixture::{transfer, History, Session, Target};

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
fn transfer_commits_owner_count_state_and_history_in_one_locked_transaction() {
    let sessions = read("botserver/crates/botattendant/src/handlers/sessions.rs");
    let routes = read("botserver/crates/botattendant/src/routes.rs");
    let handler = between(&sessions, "pub async fn transfer_session(", "pub async fn end_session(");

    contains(
        &routes,
        ".route(\"/api/attendant/sessions/:id/transfer\", put(transfer_session))",
        "attendant session transfer route",
    );
    contains(
        &handler,
        ".transaction::<AttendantSession, TransferError, _>",
        "single diesel transaction",
    );
    contains(&handler, ".for_update()", "session row lock");
    contains(
        &handler,
        ".filter(attendant_sessions::branch_id.eq(Some(branch_id)))",
        "branch-scoped session lookups and updates",
    );
    contains(
        &handler,
        "let current_owner = crate::lifecycle::owner_label(session.agent_id, session.queue_id);",
        "current owner captured under lock",
    );
    contains(
        &handler,
        "let already_destined = crate::lifecycle::transfer_is_noop(",
        "idempotent destination check",
    );
    contains(
        &handler,
        "if already_destined && !audit_only {\n                return Ok(session);",
        "already-destined repeat returns saved session",
    );

    let update = index_of(&handler, "let updated_rows = match target", "session update");
    let insert = index_of(
        &handler,
        "diesel::insert_into(attendant_transfers::table)",
        "transfer history insert",
    );
    let read_back = index_of(
        &handler,
        "let updated: AttendantSession = attendant_sessions::table",
        "saved session read",
    );
    assert!(update < insert, "owner is updated before history is inserted");
    assert!(insert < read_back, "saved session is read after history insert");

    let update_block = &handler[update..insert];
    contains(
        &update_block,
        "attendant_sessions::status.eq(session.status.as_str())",
        "update matches the locked lifecycle state",
    );
    contains(
        &update_block,
        "attendant_sessions::transfer_count.eq(session.transfer_count)",
        "update matches the locked transfer count",
    );
    contains(
        &update_block,
        "attendant_sessions::agent_id.eq(Some(to_agent_id))",
        "agent destination sets the new owner",
    );
    contains(
        &update_block,
        "attendant_sessions::status\n                                .eq(crate::lifecycle::SessionStatus::Active.as_str())",
        "agent destination becomes active",
    );
    contains(
        &update_block,
        "attendant_sessions::agent_id.eq(None::<Uuid>)",
        "queue destination clears the assigned agent",
    );
    contains(
        &update_block,
        "attendant_sessions::queue_id.eq(Some(to_queue_id))",
        "queue destination stores the intended queue",
    );
    contains(
        &update_block,
        "attendant_sessions::status\n                                .eq(crate::lifecycle::SessionStatus::Waiting.as_str())",
        "queue destination returns to waiting",
    );
    contains(
        &handler,
        "let next_count = session.transfer_count.saturating_add(1);",
        "transfer count increments from the locked row",
    );
    excludes(&handler, "session.transfer_count + 1", "count recomputed from a stale read");
    contains(
        &handler,
        "if updated_rows != 1 {\n                    return Err(transfer_http(\n                        StatusCode::CONFLICT,",
        "unexpected session update rolls back before history",
    );
    contains(
        &handler,
        ".values(&transfer)\n                .execute(tx)?;",
        "history insert participates in the transaction",
    );
    contains(
        &sessions,
        "impl From<diesel::result::Error> for TransferError",
        "diesel errors roll back through the transaction",
    );
    contains(
        &handler,
        "if matches!(target, crate::lifecycle::TransferTarget::Unrouted) && !audit_only {",
        "unrouted transfer without audit flag is rejected",
    );
    contains(
        &handler,
        "reason: req.reason.clone(),\n                notes: req.notes.clone(),",
        "history preserves submitted reason and notes",
    );
}

#[test]
fn invalid_audit_only_or_concurrent_transfers_never_write_routed_history() {
    let sessions = read("botserver/crates/botattendant/src/handlers/sessions.rs");
    let lifecycle = read("botserver/crates/botattendant/src/lifecycle.rs");
    let models = read("botserver/crates/botattendant/src/models.rs");
    let schema = read("botschema/src/attendant.rs");
    let migration = read(
        "botserver/migrations/6.10.10-attendant-transfer-audit-only/up.sql",
    );
    let handler = between(&sessions, "pub async fn transfer_session(", "pub async fn end_session(");

    contains(
        &handler,
        "if audit_only && !matches!(target, crate::lifecycle::TransferTarget::Unrouted) {",
        "audit-only notes cannot name a routed destination",
    );
    contains(
        &handler,
        "audit_only notes cannot include a transfer destination",
        "contradictory audit-only destination is rejected",
    );
    contains(
        &handler,
        "if !audit_only && !crate::lifecycle::accepts_work(&session.status) {",
        "ended sessions refuse routed transfers under lock",
    );

    let conflict = index_of(&handler, "has ended and cannot be transferred; current owner is {current_owner}", "ended conflict owner");
    let owner_conflict = index_of(&handler, "owner changed before the transfer; current owner is {current_owner}", "owner conflict detail");
    let count_conflict = index_of(&handler, "transfer count changed before the transfer; current owner is {current_owner}", "count conflict detail");
    let changed_conflict = index_of(&handler, "changed while it was being transferred; current owner is {current_owner}", "changed conflict detail");
    assert!(conflict < owner_conflict, "conflict ordering");
    assert!(owner_conflict < count_conflict, "conflict ordering");
    assert!(count_conflict < changed_conflict, "conflict ordering");

    let checks = index_of(&handler, "if let Some(expected_from) = req.from_agent_id", "owner guard");
    let update = index_of(&handler, "let updated_rows = match target", "session update");
    assert!(checks < update, "owner and count checks run before any write");
    let ended = index_of(&handler, "if !audit_only && !crate::lifecycle::accepts_work", "ended guard");
    assert!(ended < checks, "concurrent closure is checked before owner and count");

    contains(
        &handler,
        "audit_only,\n                created_at: now,",
        "history row records the audit-only discriminator",
    );
    contains(
        &models,
        "pub audit_only: bool,",
        "SessionTransfer carries audit-only marker",
    );
    contains(&schema, "audit_only -> Bool,", "schema exposes audit-only marker");
    contains(
        &migration,
        "ADD COLUMN IF NOT EXISTS audit_only BOOLEAN NOT NULL DEFAULT FALSE;",
        "migration adds audit-only marker with safe default",
    );
    contains(
        &lifecycle,
        "pub fn owner_label(agent_id: Option<Uuid>, queue_id: Option<Uuid>) -> String {",
        "shared owner conflict label",
    );
    contains(
        &lifecycle,
        "pub fn transfer_is_noop(",
        "shared idempotent destination rule",
    );
}

#[test]
fn acceptance_fixture_transfers_once_to_agent_and_back_to_queue_without_double_count() {
    let start = Session {
        agent: Some(1),
        queue: Some(7),
        status: "active",
        transfer_count: 0,
        history: Vec::new(),
    };

    let first = transfer(&start, Target::Agent(2), "handoff", false, Some(1), Some(0), false, false);
    assert_eq!(first.status, "200");
    let saved = first.saved.clone().expect("saved session");
    assert_eq!(saved.agent, Some(2), "B owns the session");
    assert_eq!(saved.status, "active");
    assert_eq!(saved.transfer_count, 1, "count increases exactly once");
    assert_eq!(saved.history.len(), 1, "one history record");
    assert_eq!(saved.history[0].to_agent, Some(2));
    assert!(!saved.history[0].audit_only);

    let repeated = transfer(&saved, Target::Agent(2), "handoff", false, Some(1), Some(0), false, false);
    assert_eq!(repeated.status, "200");
    let after_repeat = repeated.saved.clone().expect("saved session");
    assert_eq!(after_repeat.transfer_count, 1, "repeat never counts again");
    assert_eq!(after_repeat.history.len(), 1, "repeat never appends history");

    let queue = transfer(
        &after_repeat,
        Target::Queue(9),
        "back to support",
        false,
        Some(2),
        Some(1),
        false,
        false,
    );
    assert_eq!(queue.status, "200");
    let queued = queue.saved.clone().expect("saved session");
    assert_eq!(queued.agent, None, "queue transfer clears assigned agent");
    assert_eq!(queued.queue, Some(9), "session remains in intended queue");
    assert_eq!(queued.status, "waiting", "queue transfer shows waiting state");
    assert_eq!(queued.transfer_count, 2);
    assert_eq!(queued.history.len(), 2);

    let queue_repeat = transfer(
        &queued,
        Target::Queue(9),
        "back to support",
        false,
        Some(2),
        Some(1),
        false,
        false,
    );
    assert_eq!(queue_repeat.status, "200");
    let queued_again = queue_repeat.saved.expect("saved session");
    assert_eq!(queued_again.transfer_count, 2);
    assert_eq!(queued_again.history.len(), 2);
}

#[test]
fn acceptance_fixture_rejects_conflicts_and_failed_writes_without_routed_history() {
    let start = Session {
        agent: Some(1),
        queue: Some(7),
        status: "active",
        transfer_count: 1,
        history: vec![History {
            to_agent: Some(1),
            to_queue: None,
            audit_only: false,
            notes: "original".to_string(),
        }],
    };

    let invalid = transfer(&start, Target::Unrouted, "note", false, Some(1), Some(1), false, false);
    assert_eq!(invalid.status, "400");
    assert!(invalid.saved.is_none());

    let contradictory = transfer(&start, Target::Agent(2), "note", true, None, None, false, false);
    assert_eq!(contradictory.status, "400");
    assert!(contradictory.saved.is_none());

    let failed_write = transfer(&start, Target::Agent(2), "note", false, Some(1), Some(1), true, false);
    assert_eq!(failed_write.status, "500");
    assert!(failed_write.saved.is_none(), "failed write rolls back every change");

    let closed = transfer(&start, Target::Agent(2), "note", false, Some(1), Some(1), false, true);
    assert_eq!(closed.status, "409");
    assert!(closed.owner.contains("agent 1"), "conflict shows current owner");
    assert!(closed.saved.is_none());

    let stale_owner = transfer(&start, Target::Agent(2), "note", false, Some(9), Some(1), false, false);
    assert_eq!(stale_owner.status, "409");
    assert!(stale_owner.owner.contains("agent 1"));

    let stale_count = transfer(&start, Target::Agent(2), "note", false, Some(1), Some(0), false, false);
    assert_eq!(stale_count.status, "409");

    let audit_note = transfer(&start, Target::Unrouted, "coaching note", true, None, None, false, false);
    assert_eq!(audit_note.status, "200");
    let noted = audit_note.saved.expect("saved session");
    assert_eq!(noted.agent, Some(1), "audit note never changes owner");
    assert_eq!(noted.transfer_count, 1, "audit note never counts as transfer");
    assert_eq!(noted.history.len(), 2);
    let latest = &noted.history[1];
    assert!(latest.audit_only, "audit note is distinguishable from routed history");
    assert_eq!(latest.to_agent, None);
    assert_eq!(latest.to_queue, None);
    assert_eq!(latest.notes, "coaching note");
}
