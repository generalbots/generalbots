use super::plan_sync_client::ClientView;
use super::plan_sync_model::{Fault, TestService};
use super::support::{
    read, require_absent, require_locale_key, require_text, slice_between, suite,
};
use serde_json::{json, Value};

fn task_id(task: &Value) -> String {
    task.get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

#[test]
fn plan_task_contract_uses_progress_and_application_success() {
    let lib = read("botserver/crates/botplan/src/lib.rs");
    let create_request = slice_between(
        &lib,
        "pub struct CreateTaskRequest",
        "pub struct UpdateTaskRequest",
    )
    .unwrap_or("");
    require_text(
        create_request,
        "pub progress: Option<u8>",
        "create task request accepts progress",
    );
    require_text(
        create_request,
        "pub client_task_id: Option<String>",
        "create task request carries a retry key",
    );
    let handlers = read("botserver/crates/botplan/src/handlers.rs");
    require_text(
        &handlers,
        "progress: req.progress.unwrap_or(0).min(100)",
        "create handler persists and clamps progress",
    );
    require_text(
        &handlers,
        "task.client_task_id.as_deref() == Some(client_id)",
        "create handler deduplicates retried client ids",
    );
    require_text(
        &handlers,
        "\"task\": stored",
        "create handler returns the stored task",
    );

    let draft = suite("plan/modules/05a_new_task_draft.js");
    require_text(
        &draft,
        "progress: clamp(parseInt(task.progress, 10) || 0, 0, 100)",
        "new task payload carries progress",
    );
    require_text(&draft, "app.serverTaskFromResponse", "create checks ok and task");
    require_text(&draft, "app.reconcileTaskIdentity", "create adopts server id");
    require_text(&draft, "tasks-new-task-unsaved", "create failure is actionable");
    require_absent(&draft, r"Store\.addTask\(task\)", "no provisional local task is kept");

    let actions = suite("plan/modules/03_editor_actions.js");
    require_text(&actions, "data.ok !== true", "sync checks application success");
    require_text(&actions, "reconcileTaskIdentity", "sync reconciles identity");
    require_text(&actions, "renameTaskIdentity", "sync renames selection and preview");
    require_text(&actions, "rewriteDependency", "sync rewrites dependencies");
    require_text(&actions, "GBCollab.send(\"plan_update\"", "sync reconciles collaboration");
    require_text(&actions, "AbortController", "sync times out stalled requests");
    require_text(&actions, "plan-status-sync-failed", "sync shows unsaved state");
    let selection = suite("plan/modules/05_selection_move.js");
    require_text(
        &selection,
        "function renameTaskIdentity(oldId, newId)",
        "selection exposes identity rename",
    );
    require_text(&selection, "state.selectedId = newId", "selection adopts server id");
    require_text(&selection, "state.preview.id = newId", "preview adopts server id");

    require_locale_key(
        "botlib/locales/{locale}/ui-productivity.ftl",
        "tasks-new-task-unsaved",
    );
    require_locale_key("botlib/locales/{locale}/apps.ftl", "plan-status-sync-failed");
    let en = read("botlib/locales/en/ui-productivity.ftl");
    require_text(
        &en,
        "tasks-new-task-unsaved = Could not create the task. Your draft is kept",
        "English unsaved create message",
    );
    let apps = read("botlib/locales/en/apps.ftl");
    require_text(
        &apps,
        "plan-status-sync-failed = Not saved",
        "English unsaved update message",
    );
}

fn create_april(service: &mut TestService, view: &mut ClientView) -> String {
    view.open_draft("todo");
    view.set_field("title", "April Review");
    view.set_field("progress", "37");
    assert!(view.submit_create(service, Fault::None));
    let created = match service.tasks.first() {
        Some(task) => task.clone(),
        None => {
            assert!(false, "server task missing after create");
            return String::new();
        }
    };
    task_id(&created)
}

#[test]
fn creation_update_and_service_reload_keep_one_server_task() {
    let mut service = TestService::new();
    let mut view = ClientView::empty();
    let draft_id = view.open_draft("todo");
    let dependent = json!({
        "id": "t_dependent",
        "title": "Depends on draft",
        "status": "todo",
        "priority": "medium",
        "progress": 0,
        "depends": [draft_id, {"id": draft_id}],
    });
    view.tasks.push(dependent);
    view.selected_id = Some(draft_id.clone());
    view.preview_id = Some(draft_id.clone());
    view.set_field("title", "April Review");
    view.set_field("progress", "37");
    assert!(view.submit_create(&mut service, Fault::None));
    assert_eq!(service.create_calls.len(), 1);
    assert_eq!(service.create_calls[0]["progress"], json!(37));
    assert_eq!(
        service.create_calls[0]["task_id"].as_str(),
        Some(draft_id.as_str())
    );
    assert_eq!(service.tasks.len(), 1);
    let server_id = task_id(&service.tasks[0]);
    assert!(server_id.starts_with("00000000-0000-4000-8000-"));
    assert_eq!(service.tasks[0]["title"], json!("April Review"));
    assert_eq!(service.tasks[0]["progress"], json!(37));

    assert!(view.task_by_id(&draft_id).is_none());
    let local = match view.task_by_id(&server_id) {
        Some(task) => task,
        None => {
            assert!(false, "server task was not adopted locally");
            return;
        }
    };
    assert_eq!(local["title"], json!("April Review"));
    assert_eq!(local["progress"], json!(37));
    assert_eq!(view.selected_id.as_deref(), Some(server_id.as_str()));
    assert_eq!(view.preview_id.as_deref(), Some(server_id.as_str()));
    let depends = view
        .task_by_id("t_dependent")
        .and_then(|task| task.get("depends"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(depends[0], json!(server_id));
    assert_eq!(depends[1]["id"], json!(server_id));
    assert_eq!(view.collab_sends.len(), 1);
    assert_eq!(view.collab_sends[0]["id"], json!(server_id));
    assert_eq!(view.save_status, "All saved");

    assert!(view.edit_task(&mut service, &server_id, "Revised", 56, Fault::None));
    let update = match service.update_calls.last() {
        Some(call) => call,
        None => {
            assert!(false, "update call missing");
            return;
        }
    };
    assert_eq!(update["task_id"], json!(server_id));
    assert_eq!(update["progress"], json!(56));
    assert_eq!(service.tasks.len(), 1);
    assert_eq!(service.tasks[0]["title"], json!("Revised"));
    assert_eq!(service.tasks[0]["progress"], json!(56));
    assert_eq!(view.save_status, "All saved");

    let reloaded = ClientView::reload(&service);
    assert_eq!(reloaded.tasks.len(), 1);
    assert_eq!(task_id(&reloaded.tasks[0]), server_id);
    assert_eq!(reloaded.tasks[0]["title"], json!("Revised"));
    assert_eq!(reloaded.tasks[0]["progress"], json!(56));
}

#[test]
fn refusal_and_unconfirmed_create_keep_a_recoverable_single_retry() {
    let mut service = TestService::new();
    let mut view = ClientView::empty();
    let server_id = create_april(&mut service, &mut view);

    assert!(!view.edit_task(&mut service, &server_id, "Revised", 56, Fault::AppRefused));
    assert_eq!(view.save_state.as_deref(), Some("error"));
    assert!(view.save_status.starts_with("Not saved"));
    let retained = match view.task_by_id(&server_id) {
        Some(task) => task.clone(),
        None => {
            assert!(false, "local edits were not retained");
            return;
        }
    };
    assert_eq!(retained["title"], json!("Revised"));
    assert_eq!(retained["progress"], json!(56));
    assert_eq!(service.tasks[0]["title"], json!("April Review"));
    assert!(view.edit_task(&mut service, &server_id, "Revised", 56, Fault::None));
    assert_eq!(view.save_status, "All saved");
    assert_eq!(view.save_state, None);
    assert_eq!(service.tasks.len(), 1);
    assert_eq!(service.tasks[0]["title"], json!("Revised"));
    assert_eq!(service.tasks[0]["progress"], json!(56));

    let mut stale_service = TestService::new();
    let mut stale = ClientView::empty();
    stale.tasks.push(json!({
        "id": "t_stale",
        "title": "Before",
        "status": "todo",
        "priority": "medium",
        "progress": 0,
    }));
    assert!(!stale.edit_task(&mut stale_service, "t_stale", "Revised", 56, Fault::None));
    assert_eq!(stale.save_state.as_deref(), Some("error"));
    assert!(stale.save_status.starts_with("Not saved"));
    assert_eq!(stale.task_by_id("t_stale").map(|task| task["title"].clone()), Some(json!("Revised")));
    assert_eq!(stale_service.update_calls[0]["task_id"], json!("t_stale"));
    assert_eq!(stale_service.tasks.len(), 0);

    for fault in [Fault::Malformed, Fault::Lost, Fault::Denied] {
        let mut service = TestService::new();
        let mut view = ClientView::empty();
        let server_id = create_april(&mut service, &mut view);
        assert!(!view.edit_task(&mut service, &server_id, "Revised", 56, fault));
        assert_eq!(view.save_state.as_deref(), Some("error"));
        assert!(view.save_status.starts_with("Not saved"));
        let retained = match view.task_by_id(&server_id) {
            Some(task) => task.clone(),
            None => {
                assert!(false, "local update edits were not retained for {fault:?}");
                continue;
            }
        };
        assert_eq!(retained["title"], json!("Revised"));
        assert_eq!(retained["progress"], json!(56));
        assert!(view.edit_task(&mut service, &server_id, "Revised", 56, Fault::None));
        assert_eq!(view.save_status, "All saved");
        assert_eq!(view.save_state, None);
        assert_eq!(service.tasks.len(), 1);
        assert_eq!(service.tasks[0]["title"], json!("Revised"));
        assert_eq!(service.tasks[0]["progress"], json!(56));
    }

    for fault in [
        Fault::AppRefused,
        Fault::Malformed,
        Fault::Lost,
        Fault::Denied,
    ] {
        let mut service = TestService::new();
        let mut view = ClientView::empty();
        let draft_id = view.open_draft("todo");
        view.set_field("title", "April Review");
        view.set_field("progress", "37");
        assert!(!view.submit_create(&mut service, fault), "{fault:?} is not saved");
        assert!(view.open, "{fault:?} keeps draft open");
        assert_eq!(view.draft_id.as_deref(), Some(draft_id.as_str()));
        assert_eq!(view.fields.get("title").map(String::as_str), Some("April Review"));
        assert_eq!(view.fields.get("progress").map(String::as_str), Some("37"));
        assert_eq!(view.save_state.as_deref(), Some("error"));
        assert!(view.save_status.starts_with("Not saved"));
        assert!(view
            .modal_error
            .as_deref()
            .unwrap_or("")
            .contains("draft is kept"));
        assert!(view.task_by_id(&draft_id).is_none());
        assert!(view.tasks.is_empty());
        assert!(view.collab_sends.is_empty());

        assert!(view.submit_create(&mut service, Fault::None), "{fault:?} retry succeeds");
        assert_eq!(service.tasks.len(), 1, "{fault:?} retry does not duplicate the task");
        assert_eq!(service.create_calls.len(), 2);
        assert_eq!(service.create_calls[0]["task_id"], service.create_calls[1]["task_id"]);
        let server_id = task_id(&service.tasks[0]);
        assert_eq!(view.tasks.len(), 1);
        assert_eq!(task_id(&view.tasks[0]), server_id);
        assert_eq!(view.tasks[0]["title"], json!("April Review"));
        assert_eq!(view.tasks[0]["progress"], json!(37));
        assert_eq!(view.save_status, "All saved");
        assert_eq!(view.task_ids(), vec![server_id]);
    }
}
