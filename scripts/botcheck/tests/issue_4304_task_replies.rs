//! Offline Rust contracts for #4304 (owner replies, blockers, revised ETAs and
//! escalation evidence). Reads the shipped sources without running node/python.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn responses_bind_to_occurrence_owner_reminder_and_revision() {
    let handlers = repo_file("botserver/crates/bottasks/src/deadline_handlers.rs");
    for needle in [
        "reminder_expired",
        "StatusCode::GONE",
        "row.due_revision != task.due_revision",
        "matches!(row.status.as_str(), \"suppressed\" | \"failed\")",
        "former_owner",
        "task_closed",
        "expected_updated_at",
        "request_id",
        "ON CONFLICT (task_id, request_id) DO NOTHING",
        "reminder_id",
        "decided_by",
        "decided_at",
        "owner_response",
        "acknowledge_pending_jobs",
        "blocker_exception",
        "eta_review_exception",
        "help_exception",
        "tasks-eta-review-body",
        "tasks-blocker-request-body",
        "tasks-blocker-exception-body",
        "tasks-help-request-body",
        "array_append(",
        "blocked_dependency",
        "original_due_date = COALESCE(original_due_date, due_date)",
        "not_reviewer",
        "task_completed_by_owner",
        "task_closed",
    ] {
        assert_contains(&handlers, needle, "response handler contract");
    }

    let migration = repo_file("botserver/migrations/6.10.7-task-response-tracking/up.sql");
    assert_contains(&migration, "ADD COLUMN IF NOT EXISTS original_due_date", "original commitment column");
    assert_contains(&migration, "SET original_due_date = due_date", "backfills original commitment");
    assert_contains(&migration, "ADD COLUMN IF NOT EXISTS reminder_id", "response stores exact reminder");
    let types = repo_file("botserver/crates/bottasks/src/types.rs");
    assert_contains(&types, "pub original_due_date: Option<DateTime<Utc>>", "task model carries original commitment");
    let schema = repo_file("botschema/src/core/rbac_roles_tables.rs");
    assert_contains(&schema, "original_due_date -> Nullable<Timestamptz>", "diesel schema matches migration");
}

#[test]
fn replies_stop_prompts_until_agreed_eta_and_reopen_resumes() {
    let handlers = repo_file("botserver/crates/bottasks/src/deadline_handlers.rs");
    assert_contains(&handlers, "acknowledge_pending_jobs(conn, branch_id, task.id, \"replied\", Some(caller))", "valid reply acknowledges pending prompts");
    assert_contains(&handlers, "WHERE task_reminder_jobs.status IN ('suppressed','delivered','failed','acknowledged')", "a new ETA requeues the follow-up stage");
    assert_contains(&handlers, "VALUES ($1, $2, $3, $4, $5, 'followup'", "follow-up scheduled at proposed ETA");
    let store = repo_file("botserver/crates/bottasks/src/deadline_store.rs");
    assert_contains(&store, "pub(crate) fn acknowledge_pending_jobs", "distinct acknowledged state");
    let transaction = handlers.split("let tx = conn.transaction::<ResponseTxOutcome").nth(1)
        .and_then(|body| body.split("Ok(ResponseTxOutcome::Inserted").next())
        .unwrap_or_default();
    for needle in ["'followup'", ".bind::<Timestamptz, _>(row.created_at)", ".execute(conn)?", "if scheduled != 1"] {
        assert_contains(transaction, needle, "ETA followup must commit with the reply");
    }
    let dependencies = repo_file("botserver/crates/bottasks/src/task_api/dependencies.rs");
    assert_contains(&dependencies, "reconcile_task_reminders(conn, &updated)", "dependency changes reconcile before commit");
    assert_contains(&store, "OR (status IN ('suppressed','acknowledged')", "terminal transitions normalize acknowledged jobs");
    assert_contains(&store, "'blocked_dependency'", "dependency blocker normalization is auditable");
    assert_contains(&store, "'task_cancelled'", "cancellation suppresses future follow-up");
    assert_contains(&store, "if let Some(blocker) = blocked_by_incomplete_dependency(conn, task)?", "reconcile pauses blocked tasks");
    assert_contains(&store, "suppress_pending_jobs(conn, task.branch_id, task.id, \"blocked_dependency\", None)?", "blocked dependency suppression");
}

#[test]
fn deadline_read_model_shows_commitment_replies_blockers_next_check_and_exceptions() {
    let store = repo_file("botserver/crates/bottasks/src/deadline_store.rs");
    for needle in [
        "\"original_due_date\": task.original_due_date.or(task.due_date)",
        "\"current_due_date\": task.due_date",
        "\"latest_owner_reminder_id\": latest_owner_reminder",
        "\"next_job\": next_job",
        "\"expected_actor\": expected_actor",
        "\"blockers\": blockers",
        "\"exceptions\": exceptions",
        "\"decided_by\": row.decided_by",
        "\"decided_at\": row.decided_at",
        "ends_with(\"_exception\")",
        "AND status IN ('queued','claimed','provider_accepted')",
        "dependency_ids_for_deadline(task.dependencies.as_deref())",
    ] {
        assert_contains(&store, needle, "deadline read model");
    }
    assert!(
        !store.contains("if let Some(latest_blocker) = responses"),
        "a historical blocker response must not re-add a cleared dependency"
    );

    assert_contains(
        &store,
        "THEN EXCLUDED.created_at ELSE task_reminder_jobs.created_at END",
        "a revived reminder must ignore replies from before dependency clearance",
    );
    let timeline_data = repo_file("botui/ui/suite/tasks/tasks-step-timeline-data.js");
    for needle in [
        "function interpolate(text, params)",
        r#"\{\s*\$?\s*([^{}\s]+)\s*\}"#,
        "return interpolate(text, params);",
    ] {
        assert_contains(&timeline_data, needle, "timeline placeholder interpolation");
    }
    let response_ui = repo_file("botui/ui/suite/tasks/tasks-deadline-response.js");
    for needle in [
        "function interpolate(text, params)",
        "return interpolate(text, params);",
        "Fluent-style `{ $name }` placeholders",
    ] {
        assert_contains(&response_ui, needle, "deadline response placeholder interpolation");
    }
}

#[test]
fn escalation_uses_business_time_failed_delivery_is_not_silence_and_summary_has_evidence() {
    let deadline = repo_file("botserver/crates/bottasks/src/deadline.rs");
    assert_contains(&deadline, "pub fn add_business_minutes", "business-time threshold");
    assert_contains(&deadline, "!policy.weekend_days.contains(&weekday) && !policy.holidays.contains(&date)", "weekend and holiday calendar");
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    for needle in [
        "FOR UPDATE SKIP LOCKED",
        "crate::deadline_store::stage_requires_owner(&job.stage)",
        "task.due_revision != job.due_revision",
        "latest_response_after(conn, task.id, delivered_at)?",
        "escalation_delivery_fault",
        "delivery_receipt_unknown",
        "tasks-reminder-escalation-evidence",
        "tasks-reminder-escalation-impact",
        "tasks-reminder-escalation-options",
        "escalation_exception",
        "no_valid_lead",
    ] {
        assert_contains(&delivery, needle, "delivery and escalation contract");
    }
}

#[test]
fn ui_offers_localized_keyboard_actions_and_revision_bound_requests() {
    let html = repo_file("botui/ui/suite/tasks/tasks.html");
    for needle in [
        "tasks-deadline-response.js",
        "tasks-deadline-response.css",
        "id=\"task-deadline-section\"",
        "id=\"task-deadline-form\"",
        "data-gb-deadline-action=\"acknowledge\"",
        "data-gb-deadline-action=\"eta\"",
        "data-gb-deadline-action=\"blocker\"",
        "data-gb-deadline-action=\"request_help\"",
        "data-gb-deadline-action=\"complete\"",
        "role=\"status\"",
    ] {
        assert_contains(&html, needle, "tasks page deadline panel");
    }
    let js = repo_file("botui/ui/suite/tasks/tasks-deadline-response.js");
    for needle in [
        "/deadline/respond",
        "/deadline/eta/approve",
        "request_id",
        "expected_updated_at",
        "reminder_id",
        "latest_owner_reminder_id",
        "pendingRequestId",
        "data-gb-deadline-action",
        "data-gb-deadline-review",
        "tasks-deadline-expired",
        "tasks-deadline-actor-",
        "if (seq !== state.seq) return;",
        "GBTasksDeadlineResponse",
    ] {
        assert_contains(&js, needle, "deadline reply UI module");
    }
    let progress = repo_file("botui/ui/suite/tasks/tasks-scoped-progress.js");
    assert_contains(&progress, "window.GBTasksDeadlineResponse.load(taskId)", "selection loads the reply panel");
    assert_contains(&progress, "window.GBTasksDeadlineResponse.clear()", "deselection clears the panel");
}

#[test]
fn reply_and_escalation_catalog_keys_exist_in_all_ten_locales() {
    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "tasks-response-kind-acknowledge",
        "tasks-response-kind-eta",
        "tasks-response-kind-blocker",
        "tasks-response-kind-request-help",
        "tasks-response-kind-complete",
        "tasks-response-kind-none",
        "tasks-eta-review-body",
        "tasks-help-request-body",
        "tasks-blocker-request-body",
        "tasks-blocker-exception-body",
        "tasks-reminder-escalation-evidence",
        "tasks-reminder-escalation-impact",
        "tasks-reminder-escalation-options",
        "tasks-deadline-response-title",
        "tasks-deadline-original-commitment",
        "tasks-deadline-current-deadline",
        "tasks-deadline-proposed-eta",
        "tasks-deadline-latest-response",
        "tasks-deadline-blocker",
        "tasks-deadline-next-check",
        "tasks-deadline-expected-actor",
        "tasks-deadline-history",
        "tasks-deadline-exception",
        "tasks-deadline-expired",
        "tasks-deadline-former-owner",
        "tasks-deadline-action-acknowledge",
        "tasks-deadline-action-eta",
        "tasks-deadline-action-blocker",
        "tasks-deadline-action-help",
        "tasks-deadline-action-complete",
        "tasks-deadline-eta-accept",
        "tasks-deadline-eta-reject",
    ];
    for locale in locales {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in keys {
            assert_contains(
                &catalog,
                &format!("{key} = "),
                &format!("{locale} deadline reply catalog key {key}"),
            );
        }
        for placeholder in [
            "{ $task }",
            "{ $due }",
            "{ $timezone }",
            "{ $response }",
            "{ $delivered }",
            "{ $status }",
            "{ $blocker }",
        ] {
            assert_contains(
                &catalog,
                placeholder,
                &format!("{locale} reply placeholders are interpolable"),
            );
        }
    }
}

#[test]
fn offline_pt_br_and_en_timeline_uses_fake_clock_two_owners_and_captured_sink() {
    let lib = repo_file("botserver/crates/bottasks/src/lib.rs");
    for needle in [
        "#[cfg(test)]\nmod deadline_reply_actions;",
        "#[cfg(test)]\nmod deadline_reply_dispatch;",
        "#[cfg(test)]\nmod deadline_reply_timeline_fixture;",
        "#[cfg(test)]\nmod deadline_reply_timeline_tests;",
    ] {
        assert_contains(&lib, needle, "offline reply timeline fixture modules are wired");
    }
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    for needle in [
        "pub(crate) trait NotificationSink",
        "pub(crate) struct UserNotificationSink",
        "impl NotificationSink for UserNotificationSink",
        "pub(crate) struct NotificationDraft",
        "pub(crate) fn render_reminder_notification(",
        "pub(crate) fn render_escalation_sections(",
        "let mut sink = UserNotificationSink { conn: &mut *conn };",
        "sink.deliver(&draft)?",
    ] {
        assert_contains(&delivery, needle, "injectable notification sink seam");
    }
    let fixture = repo_file("botserver/crates/bottasks/src/deadline_reply_timeline_fixture.rs");
    for needle in [
        "pub(crate) struct FakeClock",
        "pub(crate) struct CapturedNotificationSink",
        "impl NotificationSink for CapturedNotificationSink",
        "pub(crate) struct TimelineWorld",
        "pub(crate) fn run_worker(&mut self, worker: &str, now: DateTime<Utc>, sink: &mut CapturedNotificationSink)",
        "pub(crate) fn reconcile(&mut self, now: DateTime<Utc>)",
    ] {
        assert_contains(&fixture, needle, "deterministic fake-clock and captured-sink fixture");
    }
    let actions = repo_file("botserver/crates/bottasks/src/deadline_reply_actions.rs");
    for needle in [
        "pub(crate) fn submit_reply(",
        "pub(crate) fn review_eta(",
        "pub(crate) fn clear_dependency(",
        "pub(crate) fn reopen_task(",
        "proposed_eta",
        "task.blocker",
        "former_owner",
        "reminder_expired",
        "task_closed",
    ] {
        assert_contains(&actions, needle, "reply, blocker, ETA and reopen timeline actions");
    }
    let tests = repo_file("botserver/crates/bottasks/src/deadline_reply_timeline_tests.rs");
    for needle in [
        "fn timeline_in_portuguese_and_english_uses_fake_clock_two_owners_and_captured_sink()",
        "for locale in [\"pt-BR\", \"en\"]",
        "CapturedNotificationSink::default()",
        "Lembrete de prazo da tarefa",
        "Task deadline reminder",
        "Última resposta do responsável",
        "Last owner reply",
        "reply before escalation cancels the send",
        "sink.fail_next = true",
        "assert_eq!(world.task(task_id).response_at, response_before_failure);",
        "next scheduled action after reopen",
        ".all(|notice| notice.recipient == owner || notice.recipient == lead));",
    ] {
        assert_contains(&tests, needle, "Portuguese and English offline timeline regression");
    }
}
