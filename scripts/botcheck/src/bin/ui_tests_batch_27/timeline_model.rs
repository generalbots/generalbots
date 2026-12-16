//! Pure tasks step timeline model (#3488), reimplemented from
//! `tasks-step-timeline-data.js`.

use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: String,
    pub group: String,
    pub name: String,
    pub status: String,
    pub detail: String,
    pub deps: Vec<String>,
}

pub fn step_status(step: &Value) -> String {
    let status = step
        .get("status")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| step.get("state").and_then(Value::as_str))
        .unwrap_or("pending");
    status.to_lowercase()
}

pub fn is_done(status: &str) -> bool {
    matches!(
        status,
        "completed" | "complete" | "done" | "ok" | "success" | "resolved"
    )
}

pub fn is_blocked(status: &str) -> bool {
    matches!(
        status,
        "blocked" | "failed" | "error" | "awaiting" | "waiting" | "pending_approval"
    )
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Null => None,
                    other => Some(other.to_string()),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn first_string<'a>(values: &[Option<&'a Value>], fallback: &'a str) -> String {
    for value in values {
        if let Some(text) = value.and_then(Value::as_str) {
            if !text.is_empty() {
                return text.to_string();
            }
        }
    }
    fallback.to_string()
}

fn step_field(step: &Value, primary: &str, secondary: &str) -> String {
    step.get(primary)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| step.get(secondary).and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn push_step(out: &mut Vec<Step>, group: &str, step: &Value, index: usize) {
    let id_group = if group.is_empty() { "item" } else { group };
    let name = first_string(
        &[
            step.get("name"),
            step.get("id"),
        ],
        &index.to_string(),
    );
    let deps = {
        let primary = step.get("depends_on");
        let fallback = step.get("dependencies");
        if primary.map(Value::is_array).unwrap_or(false) {
            string_list(primary)
        } else {
            string_list(fallback)
        }
    };
    out.push(Step {
        id: format!("{id_group}::{name}"),
        group: group.to_string(),
        name,
        status: step_status(step),
        detail: step_field(step, "detail", "reason"),
        deps,
    });
}

pub fn collect_steps(manifest: &Value) -> Vec<Step> {
    let mut out = Vec::new();
    if let Some(items) = manifest.get("items").and_then(Value::as_array) {
        for item in items {
            let group = item.get("name").and_then(Value::as_str).unwrap_or("");
            let steps = item
                .get("steps")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if steps.is_empty() {
                push_step(&mut out, "", item, 0);
            } else {
                for (index, step) in steps.iter().enumerate() {
                    push_step(&mut out, group, step, index);
                }
            }
        }
    }
    if let Some(sections) = manifest.get("sections").and_then(Value::as_array) {
        for section in sections {
            let section_name = section.get("name").and_then(Value::as_str).unwrap_or("");
            let mut groups = vec![section.clone()];
            if let Some(children) = section.get("children").and_then(Value::as_array) {
                groups.extend(children.iter().cloned());
            }
            for group in &groups {
                let group_name = group
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(section_name);
                let mut items = group
                    .get("item_groups")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some(own) = group.get("items").and_then(Value::as_array) {
                    items.extend(own.iter().cloned());
                }
                for (index, item) in items.iter().enumerate() {
                    push_step(&mut out, group_name, item, index);
                }
            }
        }
    }
    out
}

pub fn first_blocked(
    steps: &[Step],
    task: Option<&Value>,
    manifest: Option<&Value>,
) -> Option<Step> {
    for step in steps {
        if is_blocked(&step.status) {
            return Some(step.clone());
        }
    }
    if let Some(task_value) = task {
        let task_status = task_value
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        if is_blocked(&task_status) {
            let empty = Map::new();
            let current = manifest
                .and_then(|value| value.get("current_status"))
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            let current_value = Value::Object(current.clone());
            let name = first_string(
                &[
                    current_value.get("title"),
                    task_value.get("title"),
                ],
                "Blocked step",
            );
            let detail = first_string(
                &[
                    current_value.get("detail"),
                    task_value.get("description"),
                ],
                "",
            );
            return Some(Step {
                id: "current".to_string(),
                group: String::new(),
                name,
                status: "blocked".to_string(),
                detail,
                deps: string_list(task_value.get("dependencies")),
            });
        }
    }
    None
}

pub fn duration(seconds: Option<f64>) -> String {
    let Some(value) = seconds.filter(|v| v.is_finite()) else {
        return String::new();
    };
    let value = value.max(0.0);
    if value < 60.0 {
        return format!("{}s", value.round() as i64);
    }
    let minutes = (value / 60.0).floor() as i64;
    let remaining = (value % 60.0).round() as i64;
    format!("{minutes}m {remaining}s")
}

fn manifest_value_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "true".to_string(),
        _ => String::new(),
    }
}

pub fn snapshot(manifest: &Value, blocked: Option<&Step>) -> String {
    let status = manifest
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("");
    let completed_text = manifest_value_text(manifest.get("completed_steps"));
    let completed = if completed_text.is_empty() {
        "0".to_string()
    } else {
        completed_text
    };
    let (id, detail) = match blocked {
        Some(step) => (step.id.as_str(), step.detail.as_str()),
        None => ("", ""),
    };
    format!("{status}|{completed}|{id}|{detail}")
}
