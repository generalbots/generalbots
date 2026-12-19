use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const SERVER_ID: &str = "12345678-1234-1234-1234-123456789012";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub assignee: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translations {
    pub pt: bool,
}

impl Translations {
    pub fn t(&self, key: &str, fallback: &str) -> String {
        if self.pt {
            match key {
                "tasks-new-task" => return "Nova tarefa".to_string(),
                "tasks-new-task-create" => return "Criar tarefa".to_string(),
                "tasks-new-task-title-required" => return "Dê um título à tarefa.".to_string(),
                _ => {}
            }
        }
        fallback.to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorState {
    pub message: String,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub struct NewTaskHarness {
    pub tasks: Vec<Task>,
    pub writes: usize,
    pub task_calls: Vec<Value>,
    pub sends: usize,
    pub draft: Option<Draft>,
    pub open: bool,
    pub pending: bool,
    pub committed: bool,
    pub opener: String,
    pub active_element: String,
    pub error: Option<ErrorState>,
    pub create_disabled: bool,
    pub reject_task: bool,
    pub t: Translations,
    pub heading: String,
    pub create_label: String,
    pub card_tabindex: BTreeMap<String, String>,
    cache: String,
    fields: BTreeMap<String, String>,
    draft_counter: usize,
    pending_post: Option<Value>,
}

fn fixture_tasks() -> Vec<Task> {
    let mut tasks = Vec::new();
    for index in 0..7 {
        tasks.push(Task {
            id: format!("t_fixture_{index}"),
            title: format!("Fixture task {index}"),
            status: if index < 2 { "done" } else { "todo" }.to_string(),
        });
    }
    tasks
}

fn task_value(task: &Task) -> Value {
    json!({
        "id": task.id,
        "title": task.title,
        "status": task.status,
        "priority": "medium",
        "start": 1,
        "end": 2,
        "progress": 0,
        "assignee": "",
        "tags": []
    })
}

fn cache_json(tasks: &[Task]) -> String {
    let values: Vec<Value> = tasks.iter().map(task_value).collect();
    let value = json!({
        "id": SERVER_ID,
        "title": "Alpha",
        "tasks": values,
        "members": [],
        "createdAt": 1
    });
    match serde_json::to_string(&value) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

impl NewTaskHarness {
    pub fn mount(pt: bool) -> Self {
        let tasks = fixture_tasks();
        let cache = cache_json(&tasks);
        Self {
            tasks,
            writes: 0,
            task_calls: Vec::new(),
            sends: 0,
            draft: None,
            open: false,
            pending: false,
            committed: false,
            opener: String::new(),
            active_element: "body".to_string(),
            error: None,
            create_disabled: false,
            reject_task: false,
            t: Translations { pt },
            heading: String::new(),
            create_label: String::new(),
            card_tabindex: BTreeMap::new(),
            cache,
            fields: BTreeMap::new(),
            draft_counter: 0,
            pending_post: None,
        }
    }

    pub fn make_task_draft(&mut self, status: &str) -> Draft {
        self.draft_counter += 1;
        Draft {
            id: format!("t_draft_{}", self.draft_counter),
            title: String::new(),
            status: if status.is_empty() { "todo" } else { status }.to_string(),
            priority: "medium".to_string(),
            assignee: String::new(),
        }
    }

    pub fn stored_task_count(&self) -> usize {
        match serde_json::from_str::<Value>(&self.cache) {
            Ok(value) => match value.get("tasks").and_then(|tasks| tasks.as_array()) {
                Some(tasks) => tasks.len(),
                None => 0,
            },
            Err(_) => 0,
        }
    }

    pub fn rendered_cards(&self) -> usize {
        self.tasks.len()
    }

    pub fn field(&self, id: &str) -> Option<String> {
        if !self.open {
            return None;
        }
        self.fields.get(id).cloned()
    }

    pub fn set_field(&mut self, id: &str, value: &str) {
        if self.open {
            self.fields.insert(id.to_string(), value.to_string());
        }
    }

    pub fn toolbar_click(&mut self) {
        self.open_draft("todo", "newTaskBtn");
    }

    pub fn column_add_click(&mut self) {
        self.open_draft("inprogress", "plan-kanban-add");
    }

    pub fn open_draft(&mut self, status: &str, opener: &str) -> Option<Draft> {
        if self.open {
            self.active_element = "f-title".to_string();
            return self.draft.clone();
        }
        let draft = self.make_task_draft(status);
        self.open = true;
        self.pending = false;
        self.committed = false;
        self.opener = opener.to_string();
        self.draft = Some(draft.clone());
        self.fields.clear();
        self.fields.insert("f-title".to_string(), String::new());
        self.fields.insert("f-status".to_string(), draft.status.clone());
        self.fields.insert("f-priority".to_string(), draft.priority.clone());
        self.fields.insert("f-assignee".to_string(), String::new());
        self.fields.insert("f-progress".to_string(), "0".to_string());
        self.fields.insert("f-tags".to_string(), String::new());
        self.error = Some(ErrorState {
            message: String::new(),
            hidden: true,
        });
        self.create_disabled = false;
        self.active_element = "f-title".to_string();
        self.heading = self.t.t("tasks-new-task", "New task");
        self.create_label = self.t.t("tasks-new-task-create", "Create task");
        Some(draft)
    }

    pub fn click(&mut self, id: &str) {
        match id {
            "newTaskBtn" => self.toolbar_click(),
            "plan-newtask-cancel" | "plan-newtask-close" | "plan-newtask-backdrop" => self.cancel(),
            "plan-newtask-create" => self.submit(),
            _ => {}
        }
    }

    pub fn keydown(&mut self, key: &str) {
        if key == "Escape" {
            self.cancel();
        }
    }

    pub fn cancel(&mut self) {
        if !self.open || self.pending {
            return;
        }
        self.close();
        if self.opener.is_empty() {
            self.active_element = "newTaskBtn".to_string();
        } else {
            self.active_element = self.opener.clone();
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.pending = false;
        self.committed = false;
        self.opener.clear();
        self.draft = None;
        self.fields.clear();
    }

    fn show_error(&mut self, message: String) {
        self.error = Some(ErrorState {
            message,
            hidden: false,
        });
    }

    fn hide_error(&mut self) {
        self.error = Some(ErrorState {
            message: String::new(),
            hidden: true,
        });
    }

    fn submit(&mut self) {
        if !self.open || self.pending || self.committed {
            return;
        }
        let draft = match self.draft.clone() {
            Some(value) => value,
            None => return,
        };
        let title_value = self.field("f-title");
        let title = match title_value {
            Some(value) => value.trim().to_string(),
            None => String::new(),
        };
        if title.is_empty() {
            let message = self
                .t
                .t("tasks-new-task-title-required", "Give the task a title.");
            self.show_error(message);
            self.active_element = "f-title".to_string();
            return;
        }
        let status = match self.field("f-status") {
            Some(value) if !value.is_empty() => value,
            _ => draft.status.clone(),
        };
        let assignee = match self.field("f-assignee") {
            Some(value) => value.trim().to_string(),
            None => String::new(),
        };
        self.pending = true;
        self.create_disabled = true;
        self.hide_error();
        let payload = json!({
            "plan_id": SERVER_ID,
            "task_id": draft.id,
            "title": title,
            "status": status,
            "priority": draft.priority,
            "assignee": if assignee.is_empty() { Value::Null } else { json!(assignee) },
            "start": null,
            "end": null,
            "tags": []
        });
        self.task_calls.push(payload.clone());
        self.pending_post = Some(payload);
        self.settle_submit();
    }

    pub fn settle_submit(&mut self) {
        let payload = match self.pending_post.take() {
            Some(value) => value,
            None => return,
        };
        if self.reject_task {
            self.pending = false;
            self.create_disabled = false;
            let message = self.t.t("tasks-new-task-failed", "Could not create the task");
            self.show_error(message);
            return;
        }
        if !self.open {
            return;
        }
        let id = match payload.get("task_id").and_then(|value| value.as_str()) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        let title = match payload.get("title").and_then(|value| value.as_str()) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        let status = match payload.get("status").and_then(|value| value.as_str()) {
            Some(value) => value.to_string(),
            None => "todo".to_string(),
        };
        self.committed = true;
        self.pending = false;
        self.tasks.push(Task {
            id: id.clone(),
            title,
            status,
        });
        self.cache = cache_json(&self.tasks);
        self.writes += 1;
        self.close();
        self.card_tabindex.insert(id.clone(), "-1".to_string());
        self.active_element = format!("card_{id}");
    }

    pub fn card_exists(&self, id: &str) -> bool {
        self.tasks.iter().any(|task| task.id == id)
    }

    pub fn last_task(&self) -> Option<&Task> {
        self.tasks.last()
    }

    pub fn task_call_count_for_title(&self, title: &str) -> usize {
        self.task_calls
            .iter()
            .filter(|call| call.get("title").and_then(|v| v.as_str()) == Some(title))
            .count()
    }
}
