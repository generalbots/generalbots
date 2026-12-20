//! Offline Rust botcheck regression for #4424: one locked KYC transaction
//! commits the accepted status, original completion time, document state,
//! decision history, approval facts and timeline together.
//!
//! The runtime concurrency/rollback/replay scenarios are also exercised as
//! deterministic unit tests in `botserver/crates/botkyc/src/commit_tests.rs`
//! through the production `commit_decision` seam. These checks pin the shipped
//! transaction boundaries, SQL scoping and conflict-refresh UI contract.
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
    assert!(!haystack.contains(needle), "unexpected {label}: {needle:?}");
}

fn position(haystack: &str, needle: &str, label: &str) -> usize {
    match haystack.find(needle) {
        Some(index) => index,
        None => panic!("missing {label}: {needle:?}"),
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let first = position(text, start, "block start");
    let rest = &text[first..];
    match rest.find(end) {
        Some(last) => &rest[..last],
        None => panic!("missing block end after {start:?}: {end:?}"),
    }
}

#[test]
fn decision_commits_status_documents_history_and_timeline_in_one_lock() {
    let routes = read("botserver/crates/botkyc/src/routes.rs");
    for route in [
        ".route(\"/api/kyc/verifications/:id\", put(handlers::update_verification))",
        ".route(\"/api/kyc/verifications/:id/verify\", post(handlers::verify_user))",
        ".route(\"/api/kyc/verifications/:id/reject\", post(handlers::reject_user))",
    ] {
        contains(&routes, route, "shared KYC verification route");
    }

    let handlers = read("botserver/crates/botkyc/src/handlers.rs");
    let commit = read("botserver/crates/botkyc/src/commit.rs");
    let timeline = read("botserver/crates/botkyc/src/timeline.rs");

    // Lock is branch scoped and the accepted decision runs in one transaction
    // through the shared seam.
    contains(
        &handlers,
        "WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        "case row lock is branch scoped",
    );
    contains(
        &handlers,
        "type Decision = CommittedDecision;",
        "transaction returns the committed decision",
    );
    contains(
        &handlers,
        ".transaction::<Decision, KycUpdateError, _>(|tx| {",
        "single decision transaction",
    );
    contains(
        &handlers,
        "let mut store = PgDecisionTx { conn: tx };",
        "store writes on the transaction connection",
    );
    contains(&handlers, "commit_decision(", "shared transactional core");
    contains(
        &handlers,
        "state.is_terminal() && current == state.as_status()",
        "identical terminal repeat predicate",
    );
    contains(
        &handlers,
        "completed_at = COALESCE($2, completed_at)",
        "repeat keeps the original completion time",
    );
    contains(
        &handlers,
        "WHERE id = $3 AND branch_id = $4",
        "status update is case and branch scoped",
    );
    contains(
        &handlers,
        "WHERE id = $2 AND branch_id = $3",
        "document update is case and branch scoped",
    );
    contains(
        &commit,
        "if updated != 1",
        "status update must hit one row",
    );
    contains(
        &commit,
        "if stored != 1",
        "document update must hit one row",
    );
    contains(&handlers, "decisions::insert(", "decision history insert");
    contains(
        &handlers,
        "timeline::record_checked(",
        "timeline insert propagates failures",
    );
    contains(
        &timeline,
        "pub fn record_checked(",
        "rollback-safe timeline writer exists",
    );
    contains(&timeline, ".execute(conn)?;", "timeline failure propagates");
    excludes(
        &handlers,
        "timeline::record(",
        "handler never swallows timeline failures",
    );
    excludes(
        &handlers,
        ".execute(&mut conn)",
        "no decision write escapes the transaction connection",
    );

    // Audit is emitted only after the transaction commits; replayed or
    // rolled-back work carries no audit payload.
    let transaction_end = position(
        &handlers,
        ".map_err(KycUpdateError::into_http)?;",
        "transaction commit boundary",
    );
    let audit_read = position(
        &handlers,
        "if let Some((current, now)) = decided.audit.clone()",
        "post-commit audit guard",
    );
    let audit_log = position(&handlers, "log::info!(", "post-commit audit log");
    assert!(
        transaction_end < audit_read && audit_read < audit_log,
        "audit log must run only after commit"
    );

    // Core selection order: lock, idempotent replay, lifecycle/evidence/reason
    // check, locked fact snapshot, status/documents/history/approval/timeline,
    // then reload the committed row.
    contains(
        &commit,
        "let Some(current) = store.lock_status(branch, case_id)? else",
        "locks current status first",
    );
    contains(
        &commit,
        "if crate::handlers::is_replay_terminal(req.state, &current)",
        "repeat is detected before any write",
    );
    contains(
        &commit,
        "if let Err(error) = lifecycle::check_transition(&current, req.state)",
        "competing terminal decisions conflict",
    );
    contains(
        &commit,
        "StatusCode::CONFLICT",
        "stale or competing transition reports conflict",
    );
    contains(
        &commit,
        "let seen = store",
        "facts are re-read under the lock",
    );
    contains(
        &commit,
        "let completed_at = if req.state.is_terminal()",
        "completion time set only on terminal transitions",
    );
    contains(&commit, "store.update_status(", "status update in transaction");
    contains(&commit, "store.store_documents(", "documents update in transaction");
    contains(&commit, "store.insert_decision(", "decision history in transaction");
    contains(&commit, "store.apply_decision(", "covered document approval in transaction");
    contains(&commit, "store.record_timeline(", "timeline write in transaction");
    contains(&commit, "audit: None", "replay returns no event");
    contains(&commit, "audit: Some((current, now))", "fresh commit returns one event");

    let lock_at = position(&commit, "store.lock_status", "lock");
    let replay_at = position(&commit, "is_replay_terminal", "replay check");
    let check_at = position(&commit, "lifecycle::check_transition", "transition check");
    let status_at = position(&commit, "store.update_status", "status write");
    let docs_at = position(&commit, "store.store_documents", "documents write");
    let history_at = position(&commit, "store.insert_decision", "history write");
    let approval_at = position(&commit, "store.apply_decision", "approval write");
    let timeline_at = position(&commit, "store.record_timeline", "timeline write");
    let result_at = position(&commit, "let result = store", "committed reload");
    assert!(lock_at < replay_at, "lock before idempotent replay check");
    assert!(replay_at < check_at, "replay before competing transition check");
    assert!(check_at < status_at, "transition validated before status write");
    assert!(status_at < docs_at, "status written before document state");
    assert!(docs_at < history_at, "documents written before decision history");
    assert!(history_at < approval_at, "history written before approval facts");
    assert!(approval_at < timeline_at, "approval facts before timeline entry");
    assert!(timeline_at < result_at, "committed case reloaded after all writes");
}

#[test]
fn deterministic_tests_cover_concurrency_rollback_retry_and_replay() {
    let lib = read("botserver/crates/botkyc/src/lib.rs");
    contains(&lib, "pub mod commit;", "decision seam module exported");
    let commit = read("botserver/crates/botkyc/src/commit.rs");
    contains(
        &commit,
        "#[path = \"commit_tests.rs\"]",
        "commit regression tests compiled with crate",
    );
    contains(
        &commit,
        "pub(crate) trait DecisionTx",
        "fakeable transaction store seam",
    );
    contains(
        &commit,
        "pub(crate) fn commit_decision<S: DecisionTx>",
        "production handler and tests share the same decision flow",
    );

    let tests = read("botserver/crates/botkyc/src/commit_tests.rs");
    for test_name in [
        "opposing_reviewers_leave_one_terminal_outcome_and_the_loser_reloads_it",
        "persistence_failure_rolls_back_every_write_and_one_retry_transitions_once",
        "repeated_accepted_command_keeps_completion_time_and_adds_no_history",
    ] {
        contains(
            &tests,
            test_name,
            "committed deterministic regression test",
        );
    }
    for needle in [
        "impl DecisionTx for FakeCase",
        "struct FakeCase",
        "fn transact(",
        "FailPhase::UpdateStatus",
        "FailPhase::StoreDocuments",
        "FailPhase::InsertDecision",
        "FailPhase::ApplyDecision",
        "FailPhase::RecordTimeline",
        "Err(KycUpdateError::Http(StatusCode::CONFLICT, message))",
        "assert_eq!(db.decisions.len(), 1)",
        "assert_eq!(db.timeline.len(), 1)",
        "assert_eq!(db.completed_at, Some(completed_at))",
        "assert_eq!(db.writes, writes)",
        "passport-synthetic-",
    ] {
        contains(&tests, needle, "deterministic fixture assertion");
    }
    // Synthetic fixture only: no customer data or live identifiers.
    excludes(&tests, "reviewed_by: Some(", "fixture leaves real reviewer empty");
}

#[test]
fn conflict_and_repeat_views_refresh_to_the_committed_case() {
    let kyc = read("botui/ui/suite/kyc/kyc.js");
    let kit = read("botui/ui/suite/js/gb-app-kit.js");

    let verify = between(&kyc, "async function verifyUser(id)", "async function rejectUser(id)");
    let verify_call = position(&verify, "apiCall('/api/kyc/verifications/'+id+'/verify'", "verify request");
    let verify_refresh = position(&verify, "loadVerifications();", "verify view refresh");
    let verify_feedback = position(
        &verify,
        "if(data){showFeedback(gbT('xrm-kyc-approved','User approved'),'success');}",
        "verify success feedback",
    );
    assert!(
        verify_call < verify_feedback,
        "verify feedback follows the request"
    );
    assert!(
        verify_feedback < verify_refresh,
        "verify refreshes even after an API conflict/failure"
    );
    assert!(
        !verify[verify_feedback..verify_refresh].contains("return"),
        "verify never returns before refreshing the case"
    );

    let reject = between(&kyc, "async function rejectUser(id)", "var signaturePad=null;");
    let reject_call = position(
        &reject,
        "apiCall('/api/kyc/verifications/'+id+'/reject'",
        "reject request",
    );
    let reject_refresh = position(&reject, "loadVerifications();", "reject view refresh");
    assert!(
        reject_call < reject_refresh,
        "reject refreshes to the actual committed case"
    );

    // apiCallDetailed converts a non-2xx answer (including 409) into
    // {ok:false,status} instead of rejecting, so the await/then paths above
    // always refresh the stale reviewer view.
    contains(&kit, "if (!r.ok) {", "HTTP errors are surfaced with status");
    contains(&kit, "failure.status = r.status;", "conflict status is preserved");
    contains(&kit, "return { ok: true, status: response.status", "successful response shape");
    contains(&kit, "ok: false,", "failed response shape");
    contains(
        &kit,
        "return result.ok ? result.data : null;",
        "apiCall resolves null on conflict instead of skipping refresh",
    );
}
