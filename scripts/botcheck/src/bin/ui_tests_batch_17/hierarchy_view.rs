//! Hierarchy rendering (ported from `14b_hierarchy_view.js`).

use super::hierarchy_model::{level_empty, level_label, normalize_level, translate, LEVELS};
use super::{escape_html, field_str};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct LevelGroup {
    pub level: String,
    pub objectives: Vec<Value>,
}

#[derive(Clone, Debug)]
pub struct Hierarchy {
    pub levels: Vec<LevelGroup>,
}

pub fn empty_hierarchy() -> Hierarchy {
    Hierarchy {
        levels: LEVELS
            .iter()
            .map(|level| LevelGroup { level: (*level).to_string(), objectives: Vec::new() })
            .collect(),
    }
}

pub fn merge_hierarchy(payload: &Value) -> Hierarchy {
    let mut hierarchy = empty_hierarchy();
    let groups = match payload.get("levels").and_then(Value::as_array) {
        Some(entries) => entries,
        None => return hierarchy,
    };
    for group in groups {
        let level = normalize_level(field_str(group, "level"));
        if level.is_empty() {
            continue;
        }
        if let Some(slot) = hierarchy.levels.iter_mut().find(|entry| entry.level == level) {
            let roots = match group.get("objectives").and_then(Value::as_array) {
                Some(entries) => entries.clone(),
                None => Vec::new(),
            };
            slot.objectives = roots.into_iter().filter(Value::is_object).collect();
        }
    }
    hierarchy
}

fn node_objective(node: &Value) -> Option<Value> {
    if !node.is_object() {
        return None;
    }
    match node.get("objective") {
        Some(objective) if objective.is_object() => Some(objective.clone()),
        _ => Some(node.clone()),
    }
}

fn node_children(node: &Value) -> Vec<Value> {
    match node.get("children").and_then(Value::as_array) {
        Some(children) => children.clone(),
        None => Vec::new(),
    }
}

fn walk(node: &Value, depth: usize, out: &mut Vec<(Value, usize)>) {
    if let Some(objective) = node_objective(node) {
        out.push((objective, depth));
        for child in node_children(node) {
            walk(&child, depth + 1, out);
        }
    }
}

pub fn flatten_hierarchy(hierarchy: &Hierarchy) -> Vec<(Value, usize)> {
    let mut out = Vec::new();
    for group in &hierarchy.levels {
        for root in &group.objectives {
            walk(root, 0, &mut out);
        }
    }
    out
}

pub fn hierarchy_count(hierarchy: &Hierarchy) -> usize {
    flatten_hierarchy(hierarchy).len()
}

pub fn index_hierarchy(hierarchy: &Hierarchy) -> HashMap<String, Value> {
    let mut index = HashMap::new();
    for (objective, _) in flatten_hierarchy(hierarchy) {
        let id = field_str(&objective, "id");
        if !id.is_empty() {
            index.insert(id.to_string(), objective);
        }
    }
    index
}

fn node_score(objective: &Value) -> i64 {
    if let Some(score) = objective.get("score").and_then(Value::as_f64) {
        if score.is_finite() {
            return (score * 100.0).round().clamp(0.0, 100.0) as i64;
        }
    }
    match objective.get("progress").and_then(Value::as_f64) {
        Some(progress) if progress.is_finite() => {
            let percent = if progress <= 1.0 { progress * 100.0 } else { progress };
            percent.round().clamp(0.0, 100.0) as i64
        }
        _ => 0,
    }
}

fn status_text(status: &str) -> String {
    let mut words = String::new();
    let mut previous_separator = false;
    for ch in status.trim().chars() {
        if ch == '_' || ch == '-' {
            if !previous_separator && !words.is_empty() {
                words.push(' ');
            }
            previous_separator = true;
        } else {
            words.push(ch);
            previous_separator = false;
        }
    }
    let trimmed = words.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn node_aria_label(objective: &Value, score: i64) -> String {
    translate(
        "goals-hierarchy-node-label",
        "{ $title }, { $status }, { $level }, score { $score }%",
        &[
            ("title", field_str(objective, "title").to_string()),
            ("status", status_text(field_str(objective, "status"))),
            ("level", level_label(field_str(objective, "level"))),
            ("score", score.to_string()),
        ],
    )
}

fn node_html(node: &Value, level: &str, depth: usize) -> String {
    let objective = match node_objective(node) {
        Some(value) => value,
        None => return String::new(),
    };
    let id = field_str(&objective, "id");
    if id.is_empty() {
        return String::new();
    }
    let children = node_children(node);
    let score = node_score(&objective);
    let raw_status = field_str(&objective, "status");
    let status = if raw_status.is_empty() { "draft" } else { raw_status };
    let has_children = !children.is_empty();
    let escaped_id = escape_html(id);
    let children_html = if has_children {
        let mut nested = String::from("<ul class=\"hierarchy-children\" role=\"group\">");
        for child in &children {
            nested.push_str(&node_html(child, level, depth + 1));
        }
        nested.push_str("</ul>");
        nested
    } else {
        String::new()
    };
    let expanded = if has_children { " aria-expanded=\"true\"" } else { "" };
    format!(
        "<li class=\"hierarchy-node\" role=\"treeitem\" data-objective-id=\"{escaped_id}\" data-level=\"{}\" aria-level=\"{}\"{} tabindex=\"-1\" aria-label=\"{}\"><div class=\"hierarchy-node-row\">{}<span class=\"hierarchy-node-title\">{}</span><span class=\"hierarchy-node-status\" data-status=\"{}\">{}</span><span class=\"hierarchy-node-score\" aria-hidden=\"true\">{}%</span></div>{}</li>",
        escape_html(level),
        depth + 1,
        expanded,
        escape_html(&node_aria_label(&objective, score)),
        if has_children {
            "<span class=\"hierarchy-toggle\" aria-hidden=\"true\" data-hierarchy-toggle=\"true\"></span>".to_string()
        } else {
            "<span class=\"hierarchy-toggle is-leaf\" aria-hidden=\"true\"></span>".to_string()
        },
        escape_html(field_str(&objective, "title")),
        escape_html(status),
        escape_html(&status_text(status)),
        score,
        children_html,
    )
}

fn section_html(group: &LevelGroup) -> String {
    let level = group.level.as_str();
    let label = level_label(level);
    let heading_id = format!("hierarchy-heading-{level}");
    let body = if group.objectives.is_empty() {
        format!("<p class=\"hierarchy-empty\">{}</p>", escape_html(&level_empty(level)))
    } else {
        let mut tree = format!(
            "<ul class=\"hierarchy-tree\" role=\"tree\" aria-label=\"{}\">",
            escape_html(&label)
        );
        for root in &group.objectives {
            tree.push_str(&node_html(root, level, 0));
        }
        tree.push_str("</ul>");
        tree
    };
    format!(
        "<section class=\"hierarchy-section\" data-level=\"{}\" aria-labelledby=\"{}\"><h3 class=\"hierarchy-section-title\" id=\"{}\">{}<span class=\"hierarchy-count\" aria-hidden=\"true\">{}</span></h3>{}</section>",
        escape_html(level),
        heading_id,
        heading_id,
        escape_html(&label),
        group.objectives.len(),
        body,
    )
}

pub fn hierarchy_html(hierarchy: &Hierarchy) -> String {
    let mut html = String::new();
    for group in &hierarchy.levels {
        html.push_str(&section_html(group));
    }
    html
}

pub fn alignment_list_html(hierarchy: &Hierarchy) -> String {
    let rows = flatten_hierarchy(hierarchy);
    if rows.is_empty() {
        return format!(
            "<li class=\"alignment-empty\">{}</li>",
            escape_html(&translate(
                "goals-hierarchy-no-objectives",
                "This hierarchy has no objectives yet.",
                &[],
            ))
        );
    }
    let mut html = String::new();
    for (objective, depth) in rows {
        let score = node_score(&objective);
        let id = escape_html(field_str(&objective, "id"));
        html.push_str(&format!(
            "<li class=\"alignment-item\" data-depth=\"{}\" data-objective-id=\"{}\"><button type=\"button\" class=\"alignment-open\" data-objective-id=\"{}\">{}</button><span class=\"alignment-level\">{}</span><span class=\"alignment-status\" data-status=\"{}\">{}</span><span class=\"alignment-score\">{}%</span></li>",
            if depth > 3 { 3 } else { depth },
            id,
            id,
            escape_html(field_str(&objective, "title")),
            escape_html(&level_label(field_str(&objective, "level"))),
            escape_html(field_str(&objective, "status")),
            escape_html(&status_text(field_str(&objective, "status"))),
            score,
        ));
    }
    html
}

pub fn hierarchy_error_html() -> String {
    format!(
        "<div class=\"hierarchy-error\" role=\"alert\"><p class=\"hierarchy-error-title\">{}</p><p class=\"hierarchy-error-hint\">{}</p><button type=\"button\" class=\"btn-runs\" data-hierarchy-retry=\"true\">{}</button></div>",
        escape_html(&translate("goals-hierarchy-unavailable", "Hierarchy unavailable.", &[])),
        escape_html(&translate("goals-hierarchy-unavailable-hint", "The hierarchy could not be loaded. Check the service and try again.", &[])),
        escape_html(&translate("goals-hierarchy-retry", "Try again", &[])),
    )
}

pub fn hierarchy_loading_html() -> String {
    format!(
        "<p class=\"loading-placeholder\">{}</p>",
        escape_html(&translate("goals-hierarchy-loading", "Loading hierarchy…", &[]))
    )
}

pub fn objectives_empty_message(search: &str, level: &str) -> String {
    if !search.trim().is_empty() {
        return "No objective matches that search.".to_string();
    }
    let normalized = normalize_level(level);
    if !normalized.is_empty() {
        return level_empty(&normalized);
    }
    "No objectives yet".to_string()
}

