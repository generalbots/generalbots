use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const CACHE_KEY: &str = "gb-plan-data:default:anonymous";
pub const SERVER_ID: &str = "12345678-1234-1234-1234-123456789012";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostButton {
    pub text: String,
    pub kind: String,
    pub button_type: String,
}

#[derive(Clone, Debug)]
pub struct PlanEmptyView {
    pub load_state: String,
    pub first_use: bool,
    pub title: String,
    pub plan_id: String,
    pub tasks: Vec<Value>,
    pub storage: BTreeMap<String, String>,
    pub writes: Vec<(String, String)>,
    pub calls: Vec<Value>,
    pub host_hidden: bool,
    pub content_hidden: bool,
    pub host_text: String,
    pub buttons: Vec<HostButton>,
    pub toolbar_disabled: BTreeMap<String, bool>,
    pub title_disabled: bool,
    pub active_element: String,
    pub editor_open: bool,
    pub online: bool,
    pub import_input_exists: bool,
}

fn blank_plan() -> Value {
    json!({
        "id": "default",
        "title": "Meu Plano",
        "tasks": [],
        "members": [],
        "createdAt": 1
    })
}

fn task_json(id: &str, title: &str) -> Value {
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

fn save_plan(data: &Value) -> String {
    match serde_json::to_string(data) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

impl PlanEmptyView {
    pub fn mount(initial: BTreeMap<String, String>, online: bool) -> Self {
        let mut view = Self {
            load_state: "loading".to_string(),
            first_use: false,
            title: String::new(),
            plan_id: "default".to_string(),
            tasks: Vec::new(),
            storage: initial,
            writes: Vec::new(),
            calls: Vec::new(),
            host_hidden: false,
            content_hidden: true,
            host_text: String::new(),
            buttons: Vec::new(),
            toolbar_disabled: BTreeMap::new(),
            title_disabled: true,
            active_element: "body".to_string(),
            editor_open: false,
            online,
            import_input_exists: false,
        };
        view.render_empty_state();
        view
    }

    pub fn storage_get(&self, key: &str) -> Option<&String> {
        self.storage.get(key)
    }

    pub fn storage_set(&mut self, key: &str, value: &str) {
        self.storage.insert(key.to_string(), value.to_string());
    }

    pub fn storage_size(&self) -> usize {
        self.storage.len()
    }

    pub fn stored_plan(&self) -> Option<Value> {
        match self.storage.get(CACHE_KEY) {
            Some(raw) => match serde_json::from_str::<Value>(raw) {
                Ok(value) => Some(value),
                Err(_) => None,
            },
            None => None,
        }
    }

    pub fn stored_task_count(&self) -> usize {
        match self.stored_plan() {
            Some(plan) => match plan.get("tasks").and_then(|tasks| tasks.as_array()) {
                Some(tasks) => tasks.len(),
                None => 0,
            },
            None => 0,
        }
    }

    pub fn boot(&mut self) {
        self.import_input_exists = true;
        self.store_load();
        self.render_empty_state();
        if self.load_state == "ready" {
            self.ensure_server_plan();
        }
    }

    fn ensure_server_plan(&mut self) {
        if self.plan_id == SERVER_ID {
            return;
        }
        self.calls.push(json!({"url": "/api/plan", "body": {"title": self.title}}));
        if self.online {
            self.plan_id = SERVER_ID.to_string();
            self.save();
        }
    }

    fn store_load(&mut self) {
        self.load_state = "loading".to_string();
        self.first_use = false;
        self.title = "Meu Plano".to_string();
        self.plan_id = "default".to_string();
        self.tasks = Vec::new();
        let raw = match self.storage.get(CACHE_KEY) {
            Some(value) => value.clone(),
            None => {
                self.load_state = "ready".to_string();
                self.first_use = true;
                return;
            }
        };
        let saved = match serde_json::from_str::<Value>(&raw) {
            Ok(value) => value,
            Err(_) => {
                self.load_state = "unreadable".to_string();
                return;
            }
        };
        let valid = match saved.as_object() {
            Some(_) => matches!(saved.get("tasks").and_then(|v| v.as_array()), Some(_)),
            None => false,
        };
        if !valid {
            self.load_state = "unreadable".to_string();
            return;
        }
        self.plan_id = match saved.get("id").and_then(|v| v.as_str()) {
            Some(value) => value.to_string(),
            None => "default".to_string(),
        };
        self.title = match saved.get("title").and_then(|v| v.as_str()) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        self.tasks = match saved.get("tasks").and_then(|v| v.as_array()) {
            Some(values) => values.clone(),
            None => Vec::new(),
        };
        self.load_state = "ready".to_string();
    }

    fn save(&mut self) {
        if self.load_state == "unreadable" {
            return;
        }
        let data = json!({
            "id": self.plan_id,
            "title": self.title,
            "tasks": self.tasks,
            "members": [],
            "createdAt": 1
        });
        let encoded = save_plan(&data);
        self.storage.insert(CACHE_KEY.to_string(), encoded.clone());
        self.writes.push((CACHE_KEY.to_string(), encoded));
    }

    fn notify(&mut self) {
        self.render_empty_state();
        self.save();
    }

    pub fn seed(&mut self) -> bool {
        if self.load_state != "ready" || !self.tasks.is_empty() {
            return false;
        }
        let mut seeded = Vec::new();
        for index in 0..7 {
            seeded.push(task_json(
                &format!("t_seed_{index}"),
                &format!("Demo task {index}"),
            ));
        }
        self.tasks = seeded;
        self.first_use = false;
        self.notify();
        true
    }

    pub fn apply_sample(&mut self) -> bool {
        if self.load_state != "ready" || !self.tasks.is_empty() {
            return false;
        }
        self.seed();
        true
    }

    pub fn reset(&mut self) {
        self.title = "Meu Plano".to_string();
        self.plan_id = "default".to_string();
        self.tasks = Vec::new();
        self.load_state = "ready".to_string();
        self.first_use = true;
        self.notify();
    }

    pub fn save_now(&mut self) {
        self.save();
    }

    fn plan_state(&self) -> &'static str {
        if self.load_state == "unreadable" {
            return "unreadable";
        }
        if self.load_state == "loading" {
            return "loading";
        }
        if !self.tasks.is_empty() {
            return "ready";
        }
        if self.first_use {
            "first-use"
        } else {
            "empty"
        }
    }

    fn render_empty_state(&mut self) {
        let state = self.plan_state();
        let usable = state == "ready" || state == "empty" || state == "first-use";
        self.host_hidden = state == "ready";
        self.content_hidden = state != "ready";
        for id in ["newTaskBtn", "aiAssistBtn", "exportBtn", "importBtn"] {
            self.toolbar_disabled.insert(id.to_string(), !usable);
        }
        self.title_disabled = !usable;
        self.buttons.clear();
        self.host_text = match state {
            "loading" => "Loading…".to_string(),
            "unreadable" => {
                self.buttons.push(HostButton {
                    text: "Try again".to_string(),
                    kind: "retry".to_string(),
                    button_type: "button".to_string(),
                });
                self.buttons.push(HostButton {
                    text: "Start a new plan".to_string(),
                    kind: "reset".to_string(),
                    button_type: "button".to_string(),
                });
                "Couldn't read this plan The saved plan on this device couldn't be read. Nothing was overwritten."
                    .to_string()
            }
            "ready" => String::new(),
            _ => {
                self.buttons.push(HostButton {
                    text: "New task".to_string(),
                    kind: "new-task".to_string(),
                    button_type: "button".to_string(),
                });
                self.buttons.push(HostButton {
                    text: "Add sample tasks".to_string(),
                    kind: "sample".to_string(),
                    button_type: "button".to_string(),
                });
                "No tasks yet Add your first task, or add sample work to explore the board."
                    .to_string()
            }
        };
    }

    pub fn button_by_text(&self, text: &str) -> Option<HostButton> {
        self.buttons.iter().find(|button| button.text == text).cloned()
    }

    pub fn rendered_cards(&self) -> usize {
        if self.content_hidden {
            0
        } else {
            self.tasks.len()
        }
    }

    pub fn click_host_button(&mut self, text: &str) {
        let button = match self.button_by_text(text) {
            Some(value) => value,
            None => return,
        };
        match button.kind.as_str() {
            "new-task" => {
                self.editor_open = true;
                self.active_element = "f-title".to_string();
                self.render_empty_state();
            }
            "sample" => {
                if !self.apply_sample() {
                    self.render_empty_state();
                    return;
                }
                let ids: Vec<String> = self
                    .tasks
                    .iter()
                    .filter_map(|task| task.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .collect();
                for id in ids {
                    self.calls.push(json!({
                        "url": "/api/plan/task",
                        "body": {"task_id": id, "mode": "create"}
                    }));
                }
                self.render_empty_state();
                self.active_element = "newTaskBtn".to_string();
            }
            "retry" => {
                self.store_load();
                self.render_empty_state();
                if let Some(first) = self.buttons.first() {
                    self.active_element = first.kind.clone();
                }
            }
            "reset" => {
                self.reset();
                self.render_empty_state();
                if let Some(first) = self.buttons.first() {
                    self.active_element = first.kind.clone();
                }
            }
            _ => {}
        }
    }

    pub fn import_text(&mut self, text: &str) {
        let parsed = match serde_json::from_str::<Value>(text) {
            Ok(value) => value,
            Err(_) => return,
        };
        let title = match parsed.get("title").and_then(|v| v.as_str()) {
            Some(value) if !value.trim().is_empty() => value.to_string(),
            _ => self.title.clone(),
        };
        let tasks = match parsed.get("tasks").and_then(|v| v.as_array()) {
            Some(values) => values.clone(),
            None => return,
        };
        self.plan_id = "default".to_string();
        self.title = title;
        self.tasks = tasks;
        self.load_state = "ready".to_string();
        self.first_use = false;
        self.notify();
        self.render_empty_state();
    }
}
