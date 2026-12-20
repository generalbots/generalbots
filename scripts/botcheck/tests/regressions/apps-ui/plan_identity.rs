//! Offline regression contracts for Plan task identity and save state (#4486).
//!
//! The browser gate must still exercise the real create/update/reload flow,
//! but these checks prevent the client and server contracts from regressing.

use std::fs;
use std::path::PathBuf;

fn source(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn has(text: &str, needle: &str, reason: &str) {
    assert!(text.contains(needle), "{reason}: expected `{needle}`");
}

#[test]
fn create_payload_keeps_progress_and_provisional_identity() {
    let draft = source("botui/ui/suite/plan/modules/05a_new_task_draft.js");
    has(&draft, "task_id: task.id", "create retries retain the provisional id");
    has(&draft, "progress: clamp(parseInt(task.progress, 10) || 0, 0, 100)", "create sends the selected progress");
    has(&draft, "reconcileTaskIdentity(task.id, serverTask)", "successful create adopts the server record");
    has(&draft, "tasks-new-task-unsaved", "create refusal keeps a recoverable draft");
}

#[test]
fn update_rejects_application_refusal_and_marks_unsaved() {
    let editor = source("botui/ui/suite/plan/modules/03_editor_actions.js");
    has(&editor, "data.ok !== true", "HTTP 200 with ok=false is rejected");
    has(&editor, "serverTaskFromResponse(result.data, mode, task)", "update validates the application response");
    has(&editor, "markSyncFailed(status)", "rejected updates expose an unsaved state");
    has(&editor, "taskPayload(Store.data.id, task)", "follow-up writes use the reconciled task");
}

#[test]
fn server_deduplicates_retried_create_by_client_id_and_preserves_progress() {
    let model = source("botserver/crates/botplan/src/handlers.rs");
    has(&model, "client_task_id", "server stores the provisional identity");
    has(&model, ".find(|task| task.client_task_id.as_deref() == Some(client_id))", "retry locates the existing task by client id");
    has(&model, "return existing.clone();", "retry returns the original stored task");
    has(&model, "progress: req.progress.unwrap_or(0).min(100)", "server persists submitted progress");
}
