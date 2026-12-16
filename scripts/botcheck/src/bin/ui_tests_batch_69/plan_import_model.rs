use super::support::parse_ftl;
use serde_json::{json, Value};

const STATUSES: [&str; 4] = ["todo", "inprogress", "review", "done"];
const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];
const SERVER_PLAN_ID: &str = "22222222-2222-2222-2222-222222222222";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub message: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Validation {
    Valid(Vec<Value>),
    Error(String),
    Task { index: usize, reason: String },
}

fn is_timestamp(value: &Value) -> bool {
    match value.as_f64() {
        Some(number) => number.is_finite(),
        None => false,
    }
}

fn is_text_list(value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    match value.as_array() {
        Some(items) => items.iter().all(|item| item.is_string()),
        None => false,
    }
}

fn import_task_issue(task: &Value, seen_ids: &mut Vec<String>) -> Option<&'static str> {
    if !task.is_object() || task.is_array() {
        return Some("shape");
    }
    let title_ok = match task.get("title").and_then(|v| v.as_str()) {
        Some(text) => !text.trim().is_empty(),
        None => false,
    };
    if !title_ok {
        return Some("title");
    }
    if let Some(id_value) = task.get("id") {
        if !id_value.is_null() {
            let id = match id_value.as_str() {
                Some(text) if !text.trim().is_empty() => text.to_string(),
                _ => return Some("id"),
            };
            if seen_ids.contains(&id) {
                return Some("id");
            }
            seen_ids.push(id);
        }
    }
    for key in ["start", "end"] {
        if let Some(value) = task.get(key) {
            if !value.is_null() && !is_timestamp(value) {
                return Some("dates");
            }
        }
    }
    let start = task.get("start").filter(|v| is_timestamp(v)).and_then(|v| v.as_f64());
    let end = task.get("end").filter(|v| is_timestamp(v)).and_then(|v| v.as_f64());
    if let (Some(start_value), Some(end_value)) = (start, end) {
        if end_value < start_value {
            return Some("range");
        }
    }
    if let Some(progress) = task.get("progress") {
        if !progress.is_null() {
            let valid = match progress.as_f64() {
                Some(number) => number.is_finite() && (0.0..=100.0).contains(&number),
                None => false,
            };
            if !valid {
                return Some("progress");
            }
        }
    }
    if let Some(status) = task.get("status") {
        if !status.is_null() {
            let valid = match status.as_str() {
                Some(text) => STATUSES.contains(&text),
                None => false,
            };
            if !valid {
                return Some("status");
            }
        }
    }
    if let Some(priority) = task.get("priority") {
        if !priority.is_null() {
            let valid = match priority.as_str() {
                Some(text) => PRIORITIES.contains(&text),
                None => false,
            };
            if !valid {
                return Some("priority");
            }
        }
    }
    if let Some(tags) = task.get("tags") {
        if !is_text_list(tags) {
            return Some("lists");
        }
    }
    if let Some(depends) = task.get("depends") {
        if !is_text_list(depends) {
            return Some("lists");
        }
    }
    None
}

pub fn validate_plan_import(parsed: &Value) -> Validation {
    if !parsed.is_object() || parsed.is_array() {
        return Validation::Error("plan-invalid-file".to_string());
    }
    let tasks = match parsed.get("tasks").and_then(|value| value.as_array()) {
        Some(values) => values.clone(),
        None => return Validation::Error("plan-import-error-tasks".to_string()),
    };
    let mut seen_ids = Vec::new();
    for (index, task) in tasks.iter().enumerate() {
        if let Some(reason) = import_task_issue(task, &mut seen_ids) {
            return Validation::Task {
                index: index + 1,
                reason: reason.to_string(),
            };
        }
    }
    Validation::Valid(tasks)
}

fn imported_task(task: &Value, index: usize) -> Value {
    let now = 1;
    let id = match task.get("id").and_then(|v| v.as_str()) {
        Some(text) if !text.trim().is_empty() => text.to_string(),
        _ => format!("t_import_{}", index + 1),
    };
    let title = match task.get("title").and_then(|v| v.as_str()) {
        Some(text) => text.trim().to_string(),
        None => String::new(),
    };
    let status = match task.get("status").and_then(|v| v.as_str()) {
        Some(text) if STATUSES.contains(&text) => text.to_string(),
        _ => "todo".to_string(),
    };
    let priority = match task.get("priority").and_then(|v| v.as_str()) {
        Some(text) if PRIORITIES.contains(&text) => text.to_string(),
        _ => "medium".to_string(),
    };
    let timestamp = |key: &str, fallback: i64| -> i64 {
        match task.get(key) {
            Some(value) => {
                if !is_timestamp(value) {
                    return fallback;
                }
                match value.as_f64() {
                    Some(number) => number as i64,
                    None => fallback,
                }
            }
            None => fallback,
        }
    };
    let start = timestamp("start", now);
    let end = timestamp("end", now);
    let progress = timestamp("progress", 0);
    let assignee = match task.get("assignee").and_then(|v| v.as_str()) {
        Some(text) => text.to_string(),
        None => String::new(),
    };
    let tags = match task.get("tags").and_then(|v| v.as_array()) {
        Some(values) => values.clone(),
        None => Vec::new(),
    };
    let depends = match task.get("depends").and_then(|v| v.as_array()) {
        Some(values) => values.clone(),
        None => Vec::new(),
    };
    json!({
        "id": id,
        "title": title,
        "status": status,
        "priority": priority,
        "start": start,
        "end": end,
        "progress": progress,
        "assignee": assignee,
        "tags": tags,
        "depends": depends
    })
}

fn build_imported_plan(parsed: &Value, tasks: &[Value], previous: &Value) -> Value {
    let parsed_title = match parsed.get("title").and_then(|v| v.as_str()) {
        Some(text) if !text.trim().is_empty() => text.to_string(),
        _ => match previous.get("title").and_then(|v| v.as_str()) {
            Some(text) => text.to_string(),
            None => String::new(),
        },
    };
    let imported: Vec<Value> = tasks
        .iter()
        .enumerate()
        .map(|(index, task)| imported_task(task, index))
        .collect();
    let members = match parsed.get("members").and_then(|v| v.as_array()) {
        Some(values) => values.clone(),
        None => Vec::new(),
    };
    let created_at = match parsed.get("createdAt") {
        Some(value) if is_timestamp(value) => value.clone(),
        _ => json!(1),
    };
    json!({
        "id": "default",
        "title": parsed_title,
        "tasks": imported,
        "members": members,
        "createdAt": created_at
    })
}

fn reason_spec(reason: &str) -> (&'static str, &'static str) {
    match reason {
        "shape" => ("plan-import-reason-shape", "it is not a task object"),
        "title" => ("plan-import-reason-title", "it has no title"),
        "id" => ("plan-import-reason-id", "its identifier is missing or duplicated"),
        "dates" => ("plan-import-reason-dates", "its start or end date is not a valid date"),
        "range" => ("plan-import-reason-range", "its end date is before its start date"),
        "progress" => (
            "plan-import-reason-progress",
            "its progress is not a number from 0 to 100",
        ),
        "status" => (
            "plan-import-reason-status",
            "its status is not one of the board columns",
        ),
        "priority" => (
            "plan-import-reason-priority",
            "its priority is not a known priority",
        ),
        _ => ("plan-import-reason-lists", "its tags or dependencies are not lists"),
    }
}

fn apply_params(template: &str, params: &[(&str, String)]) -> String {
    let mut value = template.to_string();
    for (name, replacement) in params {
        value = value.replace(&format!("{{{name}}}"), replacement);
    }
    value
}

#[derive(Clone, Debug)]
pub struct ImportRun {
    pub data: Value,
    pub cache: String,
    pub writes: usize,
    pub calls: Vec<Value>,
    pub alerts: Vec<String>,
    pub confirms: Vec<Confirm>,
    pub modal_answer: bool,
    pub locale: String,
    pub input_value: String,
}

impl ImportRun {
    pub fn boot(seed: &Value) -> Self {
        let cache = match serde_json::to_string(seed) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        Self {
            data: seed.clone(),
            cache,
            writes: 0,
            calls: Vec::new(),
            alerts: Vec::new(),
            confirms: Vec::new(),
            modal_answer: true,
            locale: "en".to_string(),
            input_value: "C:\\fakepath\\plan.json".to_string(),
        }
    }

    pub fn snapshot(&self) -> (String, String, usize, usize) {
        let data = match serde_json::to_string(&self.data) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        (data, self.cache.clone(), self.writes, self.calls.len())
    }

    fn translate(&self, key: &str, fallback: &str, params: &[(&str, String)]) -> String {
        let table = parse_ftl(&format!("botlib/locales/{}/plan-import.ftl", self.locale));
        let text = match table.get(key) {
            Some(value) => value.clone(),
            None => fallback.to_string(),
        };
        apply_params(&text, params)
    }

    fn alert(&mut self, message: String) {
        self.alerts.push(message);
    }

    pub fn import_text(&mut self, text: &str, reject_read: bool) {
        self.input_value = "C:\\fakepath\\plan.json".to_string();
        let result = self.import_inner(text, reject_read);
        self.input_value.clear();
        if let Err(message) = result {
            self.alert(message);
        }
    }

    fn import_inner(&mut self, text: &str, reject_read: bool) -> Result<(), String> {
        if reject_read {
            return Err(self.translate(
                "plan-import-error-read",
                "That file could not be read. Choose it again.",
                &[],
            ));
        }
        let parsed = match serde_json::from_str::<Value>(text) {
            Ok(value) => value,
            Err(_) => {
                return Err(self.translate(
                    "plan-import-error-json",
                    "That file is not valid JSON. Choose the corrected file and try again.",
                    &[],
                ));
            }
        };
        let tasks = match validate_plan_import(&parsed) {
            Validation::Task { index, reason } => {
                let (key, fallback) = reason_spec(&reason);
                let reason_text = self.translate(key, fallback, &[]);
                let message = self.translate(
                    "plan-import-error-task",
                    "Task {index} cannot be imported: {reason}. Fix it and choose the file again.",
                    &[
                        ("index", index.to_string()),
                        ("reason", reason_text),
                    ],
                );
                return Err(message);
            }
            Validation::Error(code) => {
                return Err(self.translate(&code, "Invalid plan file.", &[]));
            }
            Validation::Valid(values) => values,
        };
        let current = match self.data.get("tasks").and_then(|v| v.as_array()) {
            Some(values) => values.len(),
            None => 0,
        };
        let count = tasks.len();
        let message = self.translate(
            "plan-import-confirm",
            "Import {count} task(s)? This replaces the current plan and its {current} task(s). Cancel keeps the current plan.",
            &[
                ("count", count.to_string()),
                ("current", current.to_string()),
            ],
        );
        let title = self.translate(
            "plan-import-confirm-title",
            "Replace the current plan?",
            &[],
        );
        self.confirms.push(Confirm { message, title });
        if !self.modal_answer {
            return Err(self.translate(
                "plan-import-cancelled",
                "Import cancelled. The current plan was kept.",
                &[],
            ));
        }
        let previous = self.data.clone();
        let candidate = build_imported_plan(&parsed, &tasks, &previous);
        self.data = candidate;
        self.persist();
        self.calls
            .push(json!({"url": "/api/plan", "method": "POST"}));
        self.data["id"] = json!(SERVER_PLAN_ID);
        self.persist();
        for _ in 0..count {
            self.calls
                .push(json!({"url": "/api/plan/task", "method": "POST"}));
        }
        let success = self.translate(
            "plan-import-success",
            "Plan imported with {count} task(s).",
            &[("count", count.to_string())],
        );
        self.alert(success);
        Ok(())
    }

    fn persist(&mut self) {
        self.cache = match serde_json::to_string(&self.data) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        self.writes += 1;
    }

    pub fn task_calls(&self) -> usize {
        self.calls
            .iter()
            .filter(|call| call.get("url").and_then(|v| v.as_str()) == Some("/api/plan/task"))
            .count()
    }

    pub fn plan_calls(&self) -> usize {
        self.calls
            .iter()
            .filter(|call| call.get("url").and_then(|v| v.as_str()) == Some("/api/plan"))
            .count()
    }

    pub fn last_alert(&self) -> String {
        match self.alerts.last() {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }
}

pub fn make_tasks(count: usize) -> Vec<Value> {
    let now = 1;
    let statuses = ["todo", "inprogress", "review", "done"];
    let priorities = ["low", "medium", "high", "urgent"];
    let mut tasks = Vec::new();
    for index in 0..count {
        tasks.push(json!({
            "id": format!("t-{}", index + 1),
            "title": format!("Task {}", index + 1),
            "status": statuses[index % 4],
            "priority": priorities[index % 4],
            "start": now + (index as i64) * 86_400_000,
            "end": now + ((index as i64) + 2) * 86_400_000,
            "progress": 10 * index,
            "assignee": "Ana",
            "tags": ["tag"],
            "depends": []
        }));
    }
    tasks
}

pub fn seed_plan(count: usize) -> Value {
    json!({
        "id": "11111111-1111-1111-1111-111111111111",
        "title": "Release plan",
        "tasks": make_tasks(count),
        "members": [],
        "createdAt": 1
    })
}
