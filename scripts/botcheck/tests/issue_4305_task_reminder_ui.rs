//! Offline Rust contracts for #4305 Tasks UI feedback and localized reminder
//! strings. Reads shipped sources only; no server, browser, Node or Python
//! process is started.

use std::env;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn tasks_ui_shows_next_action_and_each_delivery_state_separately() {
    let panel = repo_file("botui/ui/suite/tasks/tasks-reminders.js");
    for needle in [
        "/deadline/policy",
        "/deadline/respond",
        "next_action",
        "reminder_states",
        "data-reminder-state",
        "tasks-reminder-next-none",
        "tasks-reminder-status-",
        "tasks-reminder-jobs-title",
        "tasks-reminder-job-next",
        "tasks-reminder-job-reason",
        "expected_updated_at",
        "request_id",
    ] {
        contains(&panel, needle, "Tasks reminder panel");
    }
    for state in [
        "queued",
        "provider_accepted",
        "delivered",
        "failed",
        "suppressed",
        "acknowledged",
    ] {
        contains(
            &panel,
            &format!("\"{state}\""),
            "separate reminder state column",
        );
    }
    let timeline = repo_file("botui/ui/suite/tasks/tasks-step-timeline.js");
    contains(
        &timeline,
        "window.GBTasksReminders.render(task)",
        "task inspector renders the reminder panel",
    );
    let html = repo_file("botui/ui/suite/tasks/tasks.html");
    contains(
        &html,
        "/suite/tasks/tasks-reminders.js",
        "Tasks page loads the reminder panel",
    );
}

#[test]
fn reminder_panel_strings_exist_in_all_ten_locale_catalogs() {
    let keys = [
        "tasks-reminder-title",
        "tasks-reminder-advance-body",
        "tasks-reminder-grace-body",
        "tasks-reminder-followup-body",
        "tasks-reminder-escalation-body",
        "tasks-reminder-exception-body",
        "tasks-reminder-panel-title",
        "tasks-reminder-next-action",
        "tasks-reminder-next-none",
        "tasks-reminder-unassigned",
        "tasks-reminder-no-deadline",
        "tasks-reminder-stage-advance",
        "tasks-reminder-stage-grace",
        "tasks-reminder-stage-followup",
        "tasks-reminder-stage-escalation",
        "tasks-reminder-stage-redistribute",
        "tasks-reminder-stage-exception",
        "tasks-reminder-status-queued",
        "tasks-reminder-status-provider_accepted",
        "tasks-reminder-status-delivered",
        "tasks-reminder-status-failed",
        "tasks-reminder-status-suppressed",
        "tasks-reminder-status-acknowledged",
        "tasks-reminder-policy-active",
        "tasks-reminder-policy-paused",
        "tasks-reminder-policy-inactive",
        "tasks-reminder-field-advance",
        "tasks-reminder-field-grace",
        "tasks-reminder-field-max-attempts",
        "tasks-reminder-field-backoff",
        "tasks-reminder-field-timezone",
        "tasks-reminder-field-workday-start",
        "tasks-reminder-field-workday-end",
        "tasks-reminder-field-holidays",
        "tasks-reminder-field-lead",
        "tasks-reminder-lead-none",
        "tasks-reminder-eta-label",
        "tasks-reminder-action-preview",
        "tasks-reminder-action-approve",
        "tasks-reminder-action-pause",
        "tasks-reminder-action-resume",
        "tasks-reminder-action-acknowledge",
        "tasks-reminder-action-eta",
        "tasks-reminder-jobs-title",
        "tasks-reminder-job-line",
        "tasks-reminder-job-next",
        "tasks-reminder-job-reason",
        "tasks-reminder-preview-result",
        "tasks-reminder-saved",
        "tasks-reminder-error",
    ];
    for locale in LOCALES {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in keys {
            contains(
                &catalog,
                &format!("{key} = "),
                &format!("{locale} reminder catalog key {key}"),
            );
        }
        for placeholder in [
            "{ $task }",
            "{ $due }",
            "{ $timezone }",
            "{ $stage }",
            "{ $status }",
            "{ $attempts }",
            "{ $time }",
            "{ $reason }",
        ] {
            contains(
                &catalog,
                placeholder,
                &format!("{locale} reminder placeholders are interpolable"),
            );
        }
    }
}
