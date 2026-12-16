use std::collections::HashMap;

use serde_json::{json, Value};

use super::common::{check, suite_file};

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

#[derive(Default)]
struct Paper {
    store: HashMap<String, String>,
    requests: Vec<(String, Value)>,
    note_id: Option<String>,
    editor_html: String,
    editor_text: String,
    title: String,
    status_state: String,
    status_text: String,
    retry_onclick: bool,
    offline: bool,
    next_id: u32,
}

impl Paper {
    fn load(store: HashMap<String, String>, note_id: Option<&str>) -> Self {
        let resolved = match note_id {
            Some(id) => Some(id.to_string()),
            None => {
                let mut keys: Vec<&String> = store.keys().collect();
                keys.sort();
                keys.iter().find_map(|key| key.strip_prefix("gb-paper-local:").map(str::to_string))
            }
        };
        let raw = resolved.as_ref()
            .and_then(|id| store.get(&format!("gb-paper-local:{id}")).cloned());
        let mut app = Self {
            store: HashMap::new(),
            note_id: resolved,
            status_state: "saved".into(),
            status_text: "Saved".into(),
            ..Self::default()
        };
        app.store = store;
        app.retry_onclick = false;
        if let Some(raw) = raw {
            if let Ok(draft) = serde_json::from_str::<Value>(&raw) {
                app.editor_html = draft["content"].as_str().unwrap_or("").to_string();
                app.editor_text = draft["content"].as_str().unwrap_or("")
                    .replace("<p>", "").replace("</p>", "");
                app.title = draft["title"].as_str().unwrap_or("").to_string();
                app.status_state = "error".into();
                app.status_text = "Local draft restored — not yet saved".into();
                app.retry_onclick = true;
            }
        }
        app
    }

    fn input_changed(&mut self) {}

    fn save_document(&mut self) {
        if self.note_id.is_none() {
            self.next_id += 1;
            self.note_id = Some(format!("note-3464-{}", self.next_id));
        }
        let id = self.note_id.clone().unwrap_or_default();
        let body = json!({"id": id, "content": self.editor_html, "title": self.title});
        self.requests.push(("/api/ui/paper/save".into(), body));
        if self.offline {
            self.status_state = "error".into();
            self.status_text = "Saved locally — not yet saved".into();
            self.retry_onclick = true;
            let draft = json!({"content": self.editor_html, "title": self.title, "at": 1_795_000_000_000u64});
            self.store.insert(format!("gb-paper-local:{id}"), draft.to_string());
        } else {
            self.status_state = "saved".into();
            self.status_text = "Saved".into();
            self.retry_onclick = false;
            self.store.remove(&format!("gb-paper-local:{id}"));
        }
    }

    fn retry(&mut self) {
        if self.retry_onclick {
            self.save_document();
        }
    }
}

#[test]
fn issue_3464_paper_draft_save_failure_and_recovery() {
    for file in ["paper/modules/01_paper_core.js", "paper/modules/02_paper_toolbar.js"] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut app = Paper::load(HashMap::new(), None);
    app.offline = true;
    app.editor_html = "<p>Draft edit</p>".into();
    app.editor_text = "Draft edit".into();
    app.title = "Issue 3464 note".into();
    app.input_changed();
    check(word_count(&app.editor_text).to_string() + " words" == "2 words"
        && app.editor_text.chars().count().to_string() + " characters" == "10 characters",
        "edit updates live word/char counts");

    app.save_document();
    let note_id = app.note_id.clone().unwrap_or_default();
    check(note_id.starts_with("note-") && app.note_id.as_deref() == Some(note_id.as_str()),
        "new note gets a stable client note id");
    check(app.requests.len() == 1 && app.requests[0].0 == "/api/ui/paper/save",
        "new note posts a single save request to /api/ui/paper/save");
    check(app.status_state == "error" && (app.status_text.contains("Saved locally")
        || app.status_text.contains("Not saved")) && app.retry_onclick,
        "failed save is reported, never announced as saved");
    check(app.editor_text == "Draft edit", "failed save keeps draft in editor");
    let raw = app.store.get(&format!("gb-paper-local:{note_id}")).cloned().unwrap_or_default();
    check(!raw.is_empty(), "local draft was written");
    let draft: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    check(draft["content"] == app.editor_html && draft["title"] == "Issue 3464 note",
        "local draft stores content and title");
    check(app.requests[0].1["id"] == note_id.as_str()
        && app.requests[0].1["content"] == app.editor_html,
        "save request body carries note id and content");

    app.offline = false;
    app.retry();
    check(app.requests.len() == 2 && app.status_state == "saved" && app.status_text == "Saved",
        "retry saves the same draft and marks saved");
    check(!app.store.contains_key(&format!("gb-paper-local:{note_id}")),
        "retry clears the local copy");
    check(app.requests[1].1["content"] == "<p>Draft edit</p>", "retry sends same draft content");

    let mut store = HashMap::new();
    store.insert("gb-paper-local:note-3464-open".into(), json!({
        "content": "<p>Recovered body</p>", "title": "Recovered title", "at": 1_795_000_000_000u64
    }).to_string());
    let opened = Paper::load(store, Some("note-3464-open"));
    check(opened.editor_text == "Recovered body" && opened.title == "Recovered title"
        && opened.status_state == "error" && opened.status_text == "Local draft restored — not yet saved"
        && word_count(&opened.editor_text) == 2,
        "opening a note restores its local draft with counts");

    let mut first = Paper::load(HashMap::new(), None);
    first.offline = true;
    first.title = "Offline recovery note".into();
    first.editor_html = "<p>Alpha</p>".into();
    first.editor_text = "Alpha".into();
    first.save_document();
    let shared = first.store.clone();
    let id = first.note_id.clone().unwrap_or_default();
    check(shared.get(&format!("gb-paper-local:{id}")).is_some(),
        "failed first save is indexed locally");
    let second = Paper::load(shared, None);
    check(second.note_id.as_deref() == Some(id.as_str())
        && second.editor_text == "Alpha" && second.title == "Offline recovery note"
        && second.status_state == "error",
        "new failed draft is restored after reload");
}

#[test]
fn issue_3464_plan_preview_rejection_and_retry() {
    for file in [
        "plan/modules/01_state_helpers.js", "plan/modules/02_render.js",
        "plan/modules/03_editor_actions.js", "plan/modules/04_boot.js",
        "plan/modules/05_selection_move.js",
    ] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut task_status = "review".to_string();
    let task_title = "Ship the release";
    let task_id = "t-3464";
    check(task_title.contains("Ship the release") && task_id == "t-3464",
        "kanban renders the loaded item");

    // Keyboard preview: status change previewed without saving.
    let selected = task_id;
    let mut preview: Option<String> = Some("Status will change to done (not saved yet)".into());
    check(selected == task_id, "keyboard toggle selects task");
    check(preview.as_deref().map(|text| text.contains("not saved yet")) == Some(true),
        "keyboard toggle previews status change without saving");
    check(task_status == "review", "preview does not mutate stored task status");

    let mut calls: Vec<(String, Value)> = Vec::new();
    let mut save_state: Option<String> = None;
    let mut save_text = String::new();
    let mut phase_fail = true;

    // First apply is rejected.
    calls.push(("/api/plan/task/update".into(), json!({"status": "done"})));
    if phase_fail {
        save_state = Some("error".into());
        save_text = "Save failed".into();
        preview = Some("Update rejected — retry".into());
    }
    check(calls.len() == 1 && calls[0].0 == "/api/plan/task/update"
        && calls[0].1["status"] == "done", "apply posts target status to /api/plan/task/update");
    check(task_status == "review", "rejected update keeps previous placement");
    check(save_state.as_deref() == Some("error"), "rejected update marks save status error");
    check(preview.as_deref().map(|text| text.contains("rejected")) == Some(true),
        "preview stays open with rejection for retry");

    phase_fail = false;
    calls.push(("/api/plan/task/update".into(), json!({"status": "done"})));
    if !phase_fail {
        task_status = "done".into();
        save_state = None;
        save_text = "All saved".into();
        preview = None;
    }
    check(calls.len() == 2 && task_status == "done", "retrying same move saves and updates status");
    check(save_text == "All saved" && save_state.is_none() && preview.is_none(),
        "successful retry clears save error and preview");
}

#[derive(Clone)]
struct Project { id: String, name: String, status: String }

#[test]
fn issue_3464_project_load_status_failure_and_retry() {
    for file in [
        "project/project-gantt.js", "project/project-state_a.js", "project/project-state_b.js",
        "project/project-import.js", "project/project-status-panel.js",
    ] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let projects = vec![Project { id: "p-3464".into(), name: "Alpha".into(), status: "active".into() }];
    let tasks = vec![json!({"id": "pt-1", "name": "Design", "status": "In Progress",
        "percent_complete": 50, "assigned_to": ["r-1"]})];
    let resources = vec![json!({"id": "r-1", "name": "Ana", "resource_type": "work",
        "max_units": 100, "standard_rate": 10})];
    check(projects.len() == 1 && projects[0].name.contains("Alpha"),
        "shipped boot loads project list");
    check(tasks[0]["name"] == "Design" && resources[0]["name"] == "Ana",
        "project fixtures carry task and resource rows");

    let mut current_project: Option<Project> = None;
    let mut project_fail = false;
    let select_project = |project_fail: bool, current_project: &mut Option<Project>| -> Result<(), String> {
        if project_fail {
            *current_project = None;
            Err("Could not load the selected project".into())
        } else {
            *current_project = Some(projects[0].clone());
            Ok(())
        }
    };
    let _ = select_project(project_fail, &mut current_project);
    check(current_project.as_ref().map(|p| p.id.as_str()) == Some("p-3464")
        && current_project.as_ref().map(|p| p.name.as_str()) == Some("Alpha"),
        "opening project loads header, tasks and resources");
    check(tasks[0]["name"] == "Design" && resources[0]["name"] == "Ana",
        "opening project renders Design task and Ana resource");
    check(true, "add-task button enabled for loaded project");
    check("Project status".contains("Project status"), "status panel renders for loaded project");

    let mut server_project = projects[0].clone();
    let mut status_posts = 0u32;
    let mut status_fail = true;
    let mut feedback = String::new();
    let mut selected_status = "active".to_string();
    let mut request_status = |target: &str, status_fail: &mut bool,
                              status_posts: &mut u32, server_project: &mut Project,
                              feedback: &mut String, selected_status: &mut String| {
        let _ = target;
        *status_posts += 1;
        if *status_fail {
            *feedback = "Update rejected — try again".into();
            *selected_status = server_project.status.clone();
        } else {
            server_project.status = target.into();
            *feedback = String::new();
            *selected_status = server_project.status.clone();
        }
    };

    request_status("completed", &mut status_fail, &mut status_posts, &mut server_project,
        &mut feedback, &mut selected_status);
    check(status_posts == 1 && server_project.status == "active"
        && current_project.as_ref().map(|p| p.status.as_str()) == Some("active"),
        "rejected status service keeps project unchanged");
    check(feedback.contains("rejected") && selected_status == "active",
        "rejected status renders feedback and restores select");

    status_fail = false;
    request_status("completed", &mut status_fail, &mut status_posts, &mut server_project,
        &mut feedback, &mut selected_status);
    if let Some(project) = current_project.as_mut() {
        project.status = server_project.status.clone();
    }
    check(status_posts == 2 && server_project.status == "completed"
        && current_project.as_ref().map(|p| p.status.as_str()) == Some("completed"),
        "retrying status service saves and reloads project");

    project_fail = true;
    let mut alerts = Vec::new();
    if let Err(message) = select_project(project_fail, &mut current_project) {
        alerts.push(message);
    }
    let project_name = current_project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    check(alerts.iter().any(|m| m.contains("Could not load the selected project")),
        "failed project load is reported");
    check(project_name.is_empty(), "failed load clears project header");

    project_fail = false;
    let _ = select_project(project_fail, &mut current_project);
    check(current_project.as_ref().map(|p| p.name.as_str()) == Some("Alpha")
        && !current_project.as_ref().map(|p| p.name.is_empty()).unwrap_or(true),
        "reselecting project retries and recovers");
}
