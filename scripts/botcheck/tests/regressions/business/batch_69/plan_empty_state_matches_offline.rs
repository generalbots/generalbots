use super::plan_empty_model::{PlanEmptyView, CACHE_KEY, SERVER_ID};
use super::support::{matches, read, require_text, suite, LOCALES};
use serde_json::json;
use std::collections::BTreeMap;

fn plan_json(title: &str, tasks: Vec<serde_json::Value>, id: &str) -> String {
    match serde_json::to_string(&json!({
        "id": id,
        "title": title,
        "tasks": tasks,
        "members": [],
        "createdAt": 1
    })) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

fn task_json(id: &str, title: &str) -> serde_json::Value {
    json!({
        "id": id,
        "title": title,
        "status": "todo",
        "priority": "medium",
        "start": 1,
        "end": 2,
        "progress": 0,
        "assignee": "",
        "tags": [],
        "depends": []
    })
}

fn storage_with(key: &str, value: &str) -> BTreeMap<String, String> {
    let mut storage = BTreeMap::new();
    storage.insert(key.to_string(), value.to_string());
    storage
}

fn task_ids(view: &PlanEmptyView) -> String {
    let mut ids = Vec::new();
    for task in &view.tasks {
        if let Some(id) = task.get("id").and_then(|value| value.as_str()) {
            ids.push(id.to_string());
        }
    }
    ids.join(",")
}

fn task_calls(view: &PlanEmptyView) -> usize {
    view.calls
        .iter()
        .filter(|call| call.get("url").and_then(|v| v.as_str()) == Some("/api/plan/task"))
        .count()
}

#[test]
fn plan_empty_state_matches_offline_regression() {
    let html = suite("plan/plan.html");
    require_text(&html, "plan/modules/07_empty_state.js", "empty-state module loaded");
    require_text(
        &html,
        "id=\"plan-empty-state\" role=\"status\" aria-live=\"polite\"",
        "empty-state live region",
    );

    let loading = PlanEmptyView::mount(BTreeMap::new(), false);
    assert_eq!(loading.load_state, "loading");
    assert!(loading.host_text.contains("Loading"));
    assert!(!loading.host_hidden);
    assert!(loading.content_hidden);

    let mut first = PlanEmptyView::mount(BTreeMap::new(), false);
    first.boot();
    assert_eq!(first.load_state, "ready");
    assert!(first.first_use);
    assert_eq!(first.tasks.len(), 0);
    assert_eq!(first.writes.len(), 0);
    assert_eq!(first.storage_size(), 0);
    assert!(first.host_text.contains("No tasks yet"));
    assert!(first.host_text.contains("Add your first task"));
    assert!(first.button_by_text("New task").is_some());
    assert!(first.button_by_text("Add sample tasks").is_some());
    assert!(first.content_hidden);

    let saved = plan_json("Alpha", Vec::new(), SERVER_ID);
    let storage = storage_with(CACHE_KEY, &saved);
    let mut empty_first = PlanEmptyView::mount(storage.clone(), false);
    empty_first.boot();
    assert_eq!(empty_first.load_state, "ready");
    assert!(!empty_first.first_use);
    assert_eq!(empty_first.title, "Alpha");
    assert_eq!(empty_first.tasks.len(), 0);
    assert_eq!(empty_first.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(saved.as_str()));
    assert_eq!(empty_first.writes.len(), 0);
    assert_eq!(empty_first.calls.len(), 0);
    assert!(empty_first.host_text.contains("No tasks yet"));
    assert!(empty_first.content_hidden);

    let mut empty_second = PlanEmptyView::mount(storage, false);
    empty_second.boot();
    assert_eq!(empty_second.tasks.len(), 0);
    assert_eq!(empty_second.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(saved.as_str()));
    assert_eq!(empty_second.writes.len(), 0);
    assert_eq!(empty_second.calls.len(), 0);
    match empty_second.stored_plan() {
        Some(plan) => assert_eq!(plan.get("tasks").and_then(|v| v.as_array()).map(|a| a.len()), Some(0)),
        None => assert!(false, "stored plan missing"),
    }

    let populated = plan_json(
        "Existing",
        vec![task_json("t_a", "Keep me"), task_json("t_b", "And me")],
        SERVER_ID,
    );
    let storage = storage_with(CACHE_KEY, &populated);
    let mut populated_view = PlanEmptyView::mount(storage.clone(), true);
    populated_view.boot();
    assert_eq!(populated_view.tasks.len(), 2);
    assert!(!populated_view.apply_sample());
    assert!(!populated_view.seed());
    assert_eq!(populated_view.tasks.len(), 2);
    assert_eq!(populated_view.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(populated.as_str()));
    assert_eq!(populated_view.writes.len(), 0);
    assert_eq!(populated_view.calls.len(), 0);
    assert!(populated_view.host_hidden);
    assert!(!populated_view.content_hidden);
    assert_eq!(populated_view.rendered_cards(), 2);
    assert!(populated_view.button_by_text("Add sample tasks").is_none());

    let saved_empty = plan_json("Alpha", Vec::new(), SERVER_ID);
    let storage = storage_with(CACHE_KEY, &saved_empty);
    let mut sample_view = PlanEmptyView::mount(storage, true);
    sample_view.boot();
    assert!(sample_view.button_by_text("Add sample tasks").is_some());
    sample_view.click_host_button("Add sample tasks");
    assert_eq!(sample_view.tasks.len(), 7);
    assert_eq!(sample_view.title, "Alpha");
    assert_eq!(sample_view.stored_task_count(), 7);
    assert_eq!(sample_view.writes.len(), 1);
    assert_eq!(task_calls(&sample_view), 7);
    assert!(sample_view.host_hidden);
    assert!(!sample_view.content_hidden);
    assert_eq!(sample_view.rendered_cards(), 7);
    let ids = task_ids(&sample_view);
    assert!(!sample_view.apply_sample());
    assert_eq!(task_ids(&sample_view), ids);

    let mut import_view = PlanEmptyView::mount(BTreeMap::new(), false);
    import_view.boot();
    assert!(import_view.import_input_exists);
    let empty_import = plan_json("Empty import", Vec::new(), "default");
    import_view.import_text(&empty_import);
    assert_eq!(import_view.title, "Empty import");
    assert_eq!(import_view.tasks.len(), 0);
    assert_eq!(import_view.stored_task_count(), 0);
    assert_eq!(import_view.writes.len(), 1);
    assert!(import_view.host_text.contains("No tasks yet"));
    let reopened_storage = import_view.storage.clone();
    let mut reopened = PlanEmptyView::mount(reopened_storage, false);
    reopened.boot();
    assert_eq!(reopened.title, "Empty import");
    assert_eq!(reopened.tasks.len(), 0);
    assert_eq!(reopened.writes.len(), 0);
    match reopened.stored_plan() {
        Some(plan) => assert_eq!(plan.get("tasks").and_then(|v| v.as_array()).map(|a| a.len()), Some(0)),
        None => assert!(false, "reopened stored plan missing"),
    }

    let damaged = "{ malformed";
    let storage = storage_with(CACHE_KEY, damaged);
    let mut broken_view = PlanEmptyView::mount(storage.clone(), true);
    broken_view.boot();
    assert_eq!(broken_view.load_state, "unreadable");
    assert!(broken_view.host_text.contains("Couldn't read this plan"));
    assert!(broken_view.content_hidden);
    assert_eq!(broken_view.toolbar_disabled.get("newTaskBtn"), Some(&true));
    assert_eq!(broken_view.toolbar_disabled.get("importBtn"), Some(&true));
    assert!(broken_view.title_disabled);
    assert!(!broken_view.apply_sample());
    assert!(!broken_view.seed());
    broken_view.save_now();
    assert_eq!(broken_view.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(damaged));
    assert_eq!(broken_view.writes.len(), 0);
    assert_eq!(broken_view.calls.len(), 0);

    let damaged_object = match serde_json::to_string(&json!({
        "id": "default", "title": "Broken", "tasks": {}
    })) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    let storage = storage_with(CACHE_KEY, &damaged_object);
    let mut object_view = PlanEmptyView::mount(storage, false);
    object_view.boot();
    assert_eq!(object_view.load_state, "unreadable");
    assert_eq!(
        object_view.storage_get(CACHE_KEY).map(|v| v.as_str()),
        Some(damaged_object.as_str())
    );
    assert_eq!(object_view.writes.len(), 0);

    let storage = storage_with(CACHE_KEY, damaged);
    let mut retry_view = PlanEmptyView::mount(storage, false);
    retry_view.boot();
    retry_view.click_host_button("Try again");
    assert_eq!(retry_view.load_state, "unreadable");
    assert_eq!(retry_view.writes.len(), 0);
    let repaired = plan_json("Alpha", Vec::new(), SERVER_ID);
    retry_view.storage_set(CACHE_KEY, &repaired);
    retry_view.click_host_button("Try again");
    assert_eq!(retry_view.load_state, "ready");
    assert_eq!(retry_view.title, "Alpha");
    assert_eq!(retry_view.tasks.len(), 0);
    assert_eq!(retry_view.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(repaired.as_str()));
    assert_eq!(retry_view.writes.len(), 0);
    assert!(retry_view.host_text.contains("No tasks yet"));
    assert!(retry_view.content_hidden);

    let storage = storage_with(CACHE_KEY, damaged);
    let mut reset_view = PlanEmptyView::mount(storage, false);
    reset_view.boot();
    reset_view.click_host_button("Start a new plan");
    assert_eq!(reset_view.load_state, "ready");
    assert!(reset_view.first_use);
    assert_eq!(reset_view.tasks.len(), 0);
    assert_eq!(reset_view.writes.len(), 1);
    assert_ne!(reset_view.storage_get(CACHE_KEY).map(|v| v.as_str()), Some(damaged));
    assert_eq!(reset_view.stored_task_count(), 0);
    assert!(reset_view.host_text.contains("No tasks yet"));

    let keys = [
        "plan-empty-title",
        "plan-empty-body",
        "plan-empty-new-task",
        "plan-empty-sample",
        "plan-empty-unreadable-title",
        "plan-empty-unreadable-body",
        "plan-empty-retry",
        "plan-empty-reset",
        "plan-empty-reset-confirm",
    ];
    for locale in LOCALES {
        let ftl = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in keys {
            let pattern = format!("(?m)^{key} = .+");
            assert!(matches(&ftl, &pattern), "{locale} is missing {key}");
        }
    }

    let mut action_view = PlanEmptyView::mount(BTreeMap::new(), false);
    action_view.boot();
    match action_view.button_by_text("New task") {
        Some(button) => {
            assert_eq!(button.button_type, "button");
            action_view.click_host_button("New task");
            assert!(action_view.editor_open);
            assert_eq!(action_view.active_element, "f-title");
        }
        None => assert!(false, "New task action missing"),
    }
}
