//! Pure hierarchy model helpers used by the #3251 harness fixtures.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::common::{html_escape, js_encode_uri_component};
use super::hierarchy::{normalize_level, LEVELS};

pub fn empty_hierarchy() -> Value {
    let levels: Vec<Value> = LEVELS
        .iter()
        .map(|level| json!({ "level": *level, "objectives": [] }))
        .collect();
    json!({ "levels": levels })
}

pub fn merge_hierarchy(payload: &Value) -> Value {
    let mut hierarchy = empty_hierarchy();
    let groups = payload
        .get("levels")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let levels = match hierarchy.get_mut("levels").and_then(Value::as_array_mut) {
        Some(levels) => levels,
        None => return empty_hierarchy(),
    };
    for group in groups {
        let level = normalize_level(group.get("level").and_then(Value::as_str).unwrap_or(""));
        if level.is_empty() {
            continue;
        }
        let roots: Vec<Value> = group
            .get("objectives")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter(|node| node.is_object()).cloned().collect())
            .unwrap_or_default();
        if let Some(slot) = levels.iter_mut().find(|slot| {
            slot.get("level").and_then(Value::as_str) == Some(level.as_str())
        }) {
            if let Some(object) = slot.as_object_mut() {
                object.insert("objectives".to_string(), Value::Array(roots));
            }
        }
    }
    hierarchy
}

fn node_objective(node: &Value) -> Option<Value> {
    if !node.is_object() {
        return None;
    }
    match node.get("objective") {
        Some(Value::Object(_)) => node.get("objective").cloned(),
        _ => Some(node.clone()),
    }
}

fn node_children(node: &Value) -> Vec<Value> {
    node.get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlatNode {
    pub objective: Value,
    pub depth: i32,
}

pub fn flatten_hierarchy(hierarchy: &Value) -> Vec<FlatNode> {
    let mut out = Vec::new();
    fn walk(node: &Value, depth: i32, out: &mut Vec<FlatNode>) {
        let Some(objective) = node_objective(node) else {
            return;
        };
        out.push(FlatNode {
            objective,
            depth,
        });
        for child in node_children(node) {
            walk(&child, depth + 1, out);
        }
    }
    if let Some(groups) = hierarchy.get("levels").and_then(Value::as_array) {
        for group in groups {
            if let Some(roots) = group.get("objectives").and_then(Value::as_array) {
                for root in roots {
                    walk(root, 0, &mut out);
                }
            }
        }
    }
    out
}

pub fn hierarchy_count(hierarchy: &Value) -> usize {
    flatten_hierarchy(hierarchy).len()
}

pub fn index_hierarchy(hierarchy: &Value) -> BTreeMap<String, Value> {
    let mut index = BTreeMap::new();
    for entry in flatten_hierarchy(hierarchy) {
        if let Some(id) = entry.objective.get("id").and_then(Value::as_str) {
            index.insert(id.to_string(), entry.objective);
        }
    }
    index
}

fn js_number(value: Option<&Value>) -> Option<f64> {
    match value {
        None => None,
        Some(Value::Null) => Some(0.0),
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        Some(Value::Bool(true)) => Some(1.0),
        Some(Value::Bool(false)) => Some(0.0),
        Some(_) => None,
    }
}

pub fn node_score(objective: &Value) -> i64 {
    if let Some(score) = js_number(objective.get("score")) {
        if score.is_finite() {
            return (score * 100.0).round().clamp(0.0, 100.0) as i64;
        }
    }
    if let Some(progress) = js_number(objective.get("progress")) {
        if progress.is_finite() {
            let scaled = if progress <= 1.0 {
                progress * 100.0
            } else {
                progress
            };
            return scaled.round().clamp(0.0, 100.0) as i64;
        }
    }
    0
}

pub fn status_text(status: &str) -> String {
    let trimmed = status.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut words = String::new();
    let mut in_separator = false;
    for ch in trimmed.chars() {
        if ch == '_' || ch == '-' {
            if !in_separator {
                words.push(' ');
                in_separator = true;
            }
        } else {
            words.push(ch);
            in_separator = false;
        }
    }
    let words = words.trim();
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[derive(Debug, Clone)]
pub struct HierarchyScenario {
    pub app_levels: Vec<String>,
    pub app_state_objectives: Vec<Value>,
    pub app_state_hierarchy: Option<Value>,
    pub net_url: String,
    pub net_default_rejects: bool,
    pub location_search: String,
}

impl HierarchyScenario {
    pub fn new() -> Self {
        Self {
            app_levels: LEVELS.iter().map(|level| level.to_string()).collect(),
            app_state_objectives: Vec::new(),
            app_state_hierarchy: None,
            net_url: String::new(),
            net_default_rejects: true,
            location_search: String::new(),
        }
    }

    pub fn normalize_level(&self, value: &str) -> String {
        normalize_level(value)
    }

    pub fn fetch(&mut self, url: &str) -> Result<Value, String> {
        self.net_url = url.to_string();
        Err("no network in tests".to_string())
    }
}

pub fn objective_filters_query(
    level: &str,
    period: &str,
    status: &str,
    owner: &str,
) -> String {
    let mut params = Vec::new();
    let normalized = normalize_level(level);
    if !normalized.is_empty() {
        params.push(format!("level={}", js_encode_uri_component(&normalized)));
    }
    let period = period.trim();
    if !period.is_empty() && period != "all" {
        params.push(format!("period={}", js_encode_uri_component(period)));
    }
    let status = status.trim();
    if !status.is_empty() && status != "all" {
        params.push(format!("status={}", js_encode_uri_component(status)));
    }
    let owner = owner.trim();
    if !owner.is_empty() && owner != "all" {
        params.push(format!("owner_id={}", js_encode_uri_component(owner)));
    }
    if params.is_empty() {
        "/api/goals/objectives".to_string()
    } else {
        format!("/api/goals/objectives?{}", params.join("&"))
    }
}

pub fn html_escape_value(value: &str) -> String {
    html_escape(value)
}

