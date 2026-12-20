//! Offline Rust contracts for #4305: human-task reminders are delivered by the
//! durable background worker with a deterministic clock, rechecked before
//! dispatch, retried with backoff, deduplicated by the job delivery key, and
//! surfaced with per-state feedback in Tasks. Reads shipped sources only; no
//! server, browser, Node or Python process is started.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: must not contain `{needle}`"
    );
}

#[test]
fn worker_is_durable_background_and_uses_explicit_clock_and_key() {
    let scheduler = repo_file("botserver/crates/bottasks/src/scheduler.rs");
    contains(
        &scheduler,
        "crate::deadline_delivery::process_due_reminders(&state).await",
        "background scheduler runs reminder worker without a browser tab",
    );

    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    contains(
        &delivery,
        "pub async fn process_due_reminders_at(",
        "explicit clock entry point for fake-clock tests",
    );
    contains(
        &delivery,
        "process_due_reminders_at(state, Utc::now()).await",
        "production entry point supplies the real clock",
    );
    contains(
        &delivery,
        "crate::deadline_store::sync_all_active_policy_tasks(&mut conn, now)?",
        "reconciliation receives the same clock instant",
    );
    contains(
        &delivery,
        "FOR UPDATE SKIP LOCKED",
        "durable claim is safe for multiple workers",
    );
    contains(
        &delivery,
        "lease_expires_at < $1",
        "expired worker leases are reclaimed",
    );
    contains(
        &delivery,
        "attempts = CASE WHEN job.status = 'claimed' THEN job.attempts ELSE job.attempts + 1 END",
        "a retry increments attempts without double-counting lease reclaims",
    );
    contains(
        &delivery,
        "let max_attempts = policy.max_attempts.max(1);",
        "attempt limit follows the approved policy",
    );
    contains(
        &delivery,
        "let base = policy.retry_backoff_seconds.max(1);",
        "retry backoff follows the approved policy",
    );
    contains(
        &delivery,
        "fn delivery_key(job: &ReminderJobRow) -> String",
        "delivery key is derived from the durable job identity",
    );
    contains(
        &delivery,
        "task:{}:r{}:{}:{}:{}",
        "key covers task occurrence, due revision, recipient, policy and stage",
    );
    contains(
        &delivery,
        "status = 'provider_accepted'",
        "provider acceptance is durable before the final confirmation",
    );
    contains(
        &delivery,
        "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
        "replayed provider acceptance cannot create a second visible notice",
    );
    contains(
        &delivery,
        "if inserted > 0 {\n            return Ok(true);\n        }\n        let exists: BoolRow = diesel::sql_query(",
        "the sink verifies an existing notification when no new row was inserted",
    );
    contains(
        &delivery,
        "WHERE user_id = $1 AND kind = $2 AND resource_type = $3 AND resource_id = $4) AS found",
        "replay verification matches the full notification key",
    );
    contains(
        &delivery,
        "if !exists.found {\n            return Err(\"notification_not_confirmed\".to_string());",
        "a replay without a visible notification is not marked delivered",
    );
    contains(
        &delivery,
        "mark_delivered(conn, job, now, !inserted)",
        "a replayed notice is recorded as duplicate suppression, not a second send",
    );

    let migration = repo_file("botserver/migrations/6.10.2-tasks-deadlines/up.sql");
    contains(
        &migration,
        "ON task_reminder_jobs (task_id, due_revision, recipient_id, policy_id, stage)",
        "unique key over occurrence, revision, recipient, policy and stage",
    );
    contains(
        &migration,
        "status IN ('queued','claimed','provider_accepted','delivered','failed','suppressed','acknowledged')",
        "all reminder delivery states are persisted separately",
    );

    let store = repo_file("botserver/crates/bottasks/src/deadline_store.rs");
    contains(
        &store,
        "pub(crate) fn reconcile_task_reminders_at(",
        "reconciliation accepts the worker clock",
    );
    contains(
        &store,
        "pub(crate) fn sync_all_active_policy_tasks(",
        "worker reconciles active policy scope",
    );
    contains(
        &store,
        "task_reminder_jobs.scheduled_for <> EXCLUDED.scheduled_for",
        "edited policy schedule updates pending jobs instead of stranding them",
    );
    contains(
        &store,
        "'policy_paused','task_cancelled','owner_changed'",
        "temporary suppressions are requeued when the task or policy becomes valid again",
    );
    contains(
        &store,
        "'unassigned','deadline_cleared'",
        "owner/deadline restoration revives only obsolete pending jobs",
    );
    contains(
        &store,
        "'transfer_not_authorized'",
        "re-enabling an approved transfer policy revives its suppressed stage",
    );
    absent(
        &store,
        "NOT IN ('replied')",
        "replies stay acknowledged and are not revived by reconciliation",
    );
}

#[test]
fn dispatch_rechecks_owner_state_policy_preferences_and_routes_exceptions() {
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    for needle in [
        "task.due_revision != job.due_revision",
        "crate::deadline_store::stage_requires_owner(&job.stage)",
        "task.assignee_id.is_none()",
        "policy.is_active_at(now)",
        "policy.escalation_lead_id != Some(job.recipient_id)",
        "response_since(conn, task.id, job.created_at, job.stage != \"followup\")?",
        "blocked_by_incomplete_dependency(conn, &task)?",
    ] {
        contains(&delivery, needle, "pre-dispatch recheck");
    }
    for reason in [
        "task_closed",
        "task_paused",
        "deadline_cleared",
        "deadline_changed",
        "owner_changed",
        "unassigned",
        "policy_inactive",
        "blocked_dependency",
        "replied",
        "recipient_preference",
    ] {
        contains(&delivery, reason, "auditable pre-dispatch suppression reason");
    }
    contains(
        &delivery,
        "assignee::resolve_assignee(conn, branch_id, recipient).is_ok()",
        "recipient authorization is rechecked for the task branch",
    );
    contains(
        &delivery,
        "preference_value->>'task_reminders'",
        "recipient reminder preference is respected",
    );
    contains(
        &delivery,
        "\"invalid_destination\"",
        "invalid destination is reported as a permanent refusal",
    );
    contains(
        &delivery,
        "send_exception_notice(",
        "exceptions route to the authorized lead",
    );
    contains(
        &delivery,
        "\"reminder_exception_routed\"",
        "lead routing is auditable",
    );
    contains(
        &delivery,
        "'task_reminder_exception'",
        "exception notice has its own dedupe namespace",
    );
    contains(
        &delivery,
        "\"reminder_unassigned\"",
        "unassigned task is distinct from a failed delivery",
    );
    contains(
        &delivery,
        "retry_or_fail(conn, job, &policy, &error, true, now)",
        "permanent refusal is not retried as a transient fault",
    );
    contains(
        &delivery,
        "grace.0 != \"delivered\"",
        "failed grace is never counted as owner silence",
    );
    contains(
        &delivery,
        "fn recipient_accepts_reminders(",
        "recipient preferences are checked before dispatch",
    );
}

#[test]
fn recurrence_occurrences_are_distinct_and_business_hours_cross_weekends() {
    let recurrence = repo_file("botui/ui/suite/tasks/tasks-recurrence-store.js");
    contains(
        &recurrence,
        "payload.series_id = series.id;",
        "each materialized occurrence keeps its series identity",
    );
    contains(
        &recurrence,
        "payload.occurrence_start = slot.originalStartUtc;",
        "each occurrence has a distinct original slot key",
    );
    contains(
        &recurrence,
        "var key = engine.occurrenceKey(series.id, slot.originalStartUtc);",
        "recurrence retries cannot create duplicate occurrences",
    );
    contains(
        &recurrence,
        "A manual series is stored locally with a stable id",
        "manual recurrence stays separate from AutoTask scheduling",
    );
    let deadline = repo_file("botserver/crates/bottasks/src/deadline.rs");
    contains(
        &deadline,
        "fn is_business_day(date: NaiveDate, policy: &ReminderPolicy) -> bool",
        "business-day calculation respects weekend days and holidays",
    );
    contains(
        &deadline,
        "fn next_business_day(mut date: NaiveDate, policy: &ReminderPolicy) -> NaiveDate",
        "business-hour math crosses weekends and holidays",
    );
    contains(
        &deadline,
        "fn business_minutes_skip_weekend_and_holiday()",
        "weekend and holiday crossing has an offline regression",
    );
}

#[test]
fn owner_reply_acknowledges_and_policy_edits_are_transactional() {
    let handlers = repo_file("botserver/crates/bottasks/src/deadline_handlers.rs");
    contains(
        &handlers,
        "acknowledge_pending_jobs(conn, branch_id, task.id, \"replied\", Some(caller))",
        "owner reply acknowledges pending reminders",
    );
    contains(
        &handlers,
        "conn.transaction::<(), TxError, _>",
        "policy writes are transactional",
    );
    contains(
        &handlers,
        "save_policy(conn, &draft, viewer).map_err(TxError::Message)?;",
        "policy save commits with its reminder changes",
    );
    contains(
        &handlers,
        "reconcile_task_reminders(conn, &task).map_err(TxError::Message)?;",
        "policy resume reconciles reminders in the same transaction",
    );
    contains(
        &handlers,
        "if action == \"resume\" {\n                draft.pause_at = None;",
        "resuming a paused policy clears its pause marker",
    );
    contains(
        &handlers,
        "conn.transaction::<ResponseTxOutcome, TxError, _>",
        "response insert and acknowledgement share one transaction",
    );
    contains(
        &handlers,
        "created_at = EXCLUDED.created_at, updated_at = EXCLUDED.updated_at",
        "a reused ETA follow-up job gets a fresh occurrence timestamp",
    );

    let store = repo_file("botserver/crates/bottasks/src/deadline_store.rs");
    contains(
        &store,
        "pub(crate) fn acknowledge_pending_jobs(",
        "acknowledgement helper exists",
    );
    contains(
        &store,
        "SET status = 'acknowledged', last_error = $3",
        "acknowledgement keeps the reply reason",
    );
    contains(
        &store,
        "\"reminders_acknowledged\"",
        "acknowledgement is auditable separately from suppression",
    );
    contains(
        &store,
        "record_event_once(\n            conn,\n            task.branch_id,\n            task.id,\n            None,\n            \"reminder_unassigned\"",
        "unassigned task has its own auditable event",
    );
    contains(
        &store,
        "\"next_action\": next_action",
        "deadline detail exposes the next reminder action",
    );
    contains(
        &store,
        "\"reminder_states\": Value::Object(reminder_states)",
        "deadline detail exposes separate delivery state buckets",
    );
}

#[test]
fn autotask_scheduler_does_not_create_human_reminders() {
    let scheduler = repo_file("botserver/crates/bottasks/src/scheduler.rs");
    contains(&scheduler, "auto_tasks::table", "AutoTask scheduler owns AutoTask rows");
    absent(
        &scheduler,
        "task_reminder_jobs",
        "AutoTask schedule does not write human reminder jobs",
    );
    absent(
        &scheduler,
        "reconcile_task_reminders",
        "AutoTask schedule does not reconcile human reminders",
    );
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    absent(
        &delivery,
        "auto_tasks",
        "human reminder delivery never reads AutoTask rows",
    );
}

#[test]
fn offline_fake_clock_sink_and_durable_fixture_cover_delivery_acceptance() {
    let lib = repo_file("botserver/crates/bottasks/src/lib.rs");
    for needle in [
        "#[cfg(test)]\nmod deadline_delivery_tests;",
        "#[cfg(test)]\nmod deadline_test_dispatch;",
        "#[cfg(test)]\nmod deadline_test_support;",
    ] {
        contains(&lib, needle, "behavioral reminder fixture modules are wired");
    }
    let support = repo_file("botserver/crates/bottasks/src/deadline_test_support.rs");
    for needle in [
        "pub(crate) struct FakeClock",
        "pub(crate) struct VisibleNotification",
        "pub(crate) fn reconcile(&mut self, now: DateTime<Utc>)",
        "pub(crate) fn claim(&mut self, worker: &str, now: DateTime<Utc>)",
    ] {
        contains(&support, needle, "deterministic reminder fixture");
    }
    contains(
        &support,
        "Mirrors `FOR UPDATE SKIP LOCKED`",
        "two-worker claim semantics are modeled in the fixture",
    );
    let dispatch = repo_file("botserver/crates/bottasks/src/deadline_test_dispatch.rs");
    for needle in [
        "pub(crate) fn dispatch_claimed",
        "provider_accepted",
        "reminder_duplicate_suppressed",
        "invalid_destination",
        "provider_refused",
        "grace_not_delivered",
        "retry_decision(policy, job.attempts, permanent, now)",
    ] {
        contains(&dispatch, needle, "fake sink/fault dispatch fixture");
    }
    let tests = repo_file("botserver/crates/bottasks/src/deadline_delivery_tests.rs");
    for needle in [
        "fn fake_clock_records_advance_at_1600_and_grace_at_1730_without_autotask_reminders()",
        "fn two_workers_restart_after_provider_acceptance_and_replay_emit_one_notice_per_stage()",
        "fn just_before_dispatch_changes_suppress_obsolete_notice_and_occurrences_are_distinct()",
        "fn transient_outage_invalid_destination_and_permanent_refusal_are_truthful()",
        "assert_eq!(at_1600, utc(2026, 12, 15, 16, 0));",
        "world.claim(\"worker-b\", at_1600).is_none()",
        "assert_eq!(grace_at, utc(2026, 12, 15, 16, 30));",
        "assert_eq!(delivered.delivered_at, Some(third_at));",
        "assert_eq!(escalation.scheduled_for, utc(2026, 12, 22, 17, 0));",
    ] {
        contains(&tests, needle, "offline acceptance regression");
    }
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    contains(
        &delivery,
        "pub(crate) fn retry_decision(",
        "retry backoff decision is shared with the fake-clock fixture",
    );
    let workflow = repo_file(".github/workflows/ci.yml");
    contains(
        &workflow,
        "          - bottasks\n",
        "bottasks lib tests run in the CI workspace-tests matrix",
    );
    let matrix = repo_file("workspace-test-matrix.toml");
    absent(
        &matrix,
        "  \"bottasks\",\n  \"bottax\",",
        "bottasks is selected by CI instead of deferred",
    );
}
