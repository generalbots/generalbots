//! Offline Rust contracts for #4301 (deadline delivery background worker,
//! localized reminder catalogs, rejected-ETA follow-up suppression and
//! truthful CREATE_TASK notification). Reads the shipped sources only.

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

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: must not contain `{needle}`"
    );
}

#[test]
fn scheduler_runs_the_durable_deadline_reminder_worker() {
    let scheduler = repo_file("botserver/crates/bottasks/src/scheduler.rs");
    assert_contains(
        &scheduler,
        "crate::deadline_delivery::process_due_reminders(&state).await",
        "background scheduler invokes the reminder worker",
    );
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    assert_contains(&delivery, "pub async fn process_due_reminders", "worker entry point");
    assert_contains(&delivery, "FOR UPDATE SKIP LOCKED", "safe multi-worker claim");
    assert_contains(&delivery, "lease_expires_at < $1", "expired lease reclaim");
    assert_contains(&delivery, "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING", "duplicate suppression");
    assert_contains(&delivery, "stage_requires_owner(&job.stage)", "owner recheck before dispatch");
    assert_contains(&delivery, "task.due_revision != job.due_revision", "deadline revision recheck");
    assert_contains(&delivery, "task_paused", "paused task suppression");
    assert_contains(&delivery, "task_closed", "closed task suppression");
    assert_contains(&delivery, "policy_inactive", "paused or expired policy suppression");
}

#[test]
fn reminder_messages_exist_in_all_ten_locale_catalogs() {
    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    let keys = [
        "tasks-reminder-title",
        "tasks-reminder-advance-body",
        "tasks-reminder-grace-body",
        "tasks-reminder-followup-body",
        "tasks-reminder-escalation-body",
        "tasks-reminder-exception-body",
    ];
    for locale in locales {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in keys {
            assert_contains(
                &catalog,
                &format!("{key} = "),
                &format!("{locale} reminder catalog key {key}"),
            );
        }
        for placeholder in ["{ $task }", "{ $due }", "{ $timezone }"] {
            assert_contains(
                &catalog,
                placeholder,
                &format!("{locale} reminder placeholders are interpolable"),
            );
        }
    }
}

#[test]
fn rejected_eta_suppresses_only_its_followup_job() {
    let handlers = repo_file("botserver/crates/bottasks/src/deadline_handlers.rs");
    assert_contains(
        &handlers,
        "suppress_pending_stage_jobs(",
        "rejected ETA suppresses its followup stage",
    );
    assert_contains(&handlers, "\"followup\"", "only the followup stage is cancelled");
    assert_contains(&handlers, "\"eta_rejected\"", "auditable suppression reason");
    assert_contains(
        &handlers,
        "UPDATE tasks SET due_date = $3, due_all_day = false, due_date_only = NULL",
        "accepted ETA keeps an explicit timed deadline contract",
    );
    assert_contains(&handlers, "due_revision = due_revision + 1", "accepted ETA bumps the due revision");
    assert_contains(
        &handlers,
        "suppress_pending_jobs(&mut conn, branch_id, task.id, \"deadline_changed\", Some(caller))",
        "accepted ETA invalidates old reminder jobs",
    );
    let store = repo_file("botserver/crates/bottasks/src/deadline_store.rs");
    assert_contains(&store, "pub(crate) fn suppress_pending_stage_jobs", "stage-scoped suppression helper");
    assert_contains(&store, "AND stage = $5", "stage filter in suppression query");
}

#[test]
fn create_task_notification_is_persisted_or_reported_truthfully() {
    let helpers =
        repo_file("botserver/crates/botbasic_system/src/keywords/create_task/create_task_helpers.rs");
    assert_contains(&helpers, "INSERT INTO user_notifications", "stores a real in-app notification");
    assert_contains(&helpers, "notification-task-assigned-to-you", "reuses localized assignment text");
    assert_contains(&helpers, "notification-title-task-assigned", "reuses localized assignment title");
    assert_contains(&helpers, "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING", "notification dedupe");
    assert_contains(&helpers, "let Some(recipient_id) = assignee_id else", "unassigned task is distinguished");
    assert_absent(&helpers, "Notification sent to", "no false success trace");
    let keyword = repo_file("botserver/crates/botbasic_system/src/keywords/create_task.rs");
    assert_contains(
        &keyword,
        "send_task_notification(state, &mut conn, task_uuid, title, assignee_id)",
        "caller passes the resolved assignee instead of a display string",
    );
    assert_contains(
        &keyword,
        "created unassigned; no notification stored",
        "unassigned state is explicit",
    );
    assert_contains(
        &keyword,
        "notification was not stored",
        "failed notification is logged truthfully",
    );
}
