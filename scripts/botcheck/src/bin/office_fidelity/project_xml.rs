//! Standalone Project XML (MSPDI) comparison oracle for A04 (#4667).
//!
//! This is the fourth control pair next to DOCX/XLSX/PPTX. A standalone XML
//! document skips the ZIP/package step entirely: it is parsed into semantic
//! facts keyed by task/resource/assignment UID and compared by exact path. The
//! oracle is independent of the project revision/apply planner.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::super::support::{parse_xml, XmlElement};
use super::package::Delta;

const PROJECT_FORMATS: [&str; 3] = ["project-xml", "xml", "mspdi"];

pub fn is_project_kind(kind: &str) -> bool {
    PROJECT_FORMATS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(kind))
}

fn child<'a>(node: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    node.children.iter().find(|child| child.name == name)
}

fn child_text(node: &XmlElement, name: &str) -> Option<String> {
    let text = child(node, name)?.text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn collect_fields(node: &XmlElement, fields: &[&str], out: &mut BTreeMap<String, String>) {
    for field in fields {
        if let Some(value) = child_text(node, field) {
            out.insert((*field).to_string(), value);
        }
    }
}

fn predecessor_summary(task: &XmlElement) -> String {
    let mut rows: Vec<String> = task
        .children
        .iter()
        .filter(|child| child.name == "PredecessorLink")
        .map(|link| {
            format!(
                "{}:{}:{}",
                child_text(link, "PredecessorUID").unwrap_or_default(),
                child_text(link, "Type").unwrap_or_default(),
                child_text(link, "LinkLag").unwrap_or_default()
            )
        })
        .collect();
    rows.sort();
    rows.join(";")
}

fn count_nodes(node: &XmlElement, name: &str) -> usize {
    let own = usize::from(node.name == name);
    own + node
        .children
        .iter()
        .map(|child| count_nodes(child, name))
        .sum::<usize>()
}

pub fn snapshot_from_bytes(bytes: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let root = parse_xml(bytes).map_err(|_| "invalid-project-xml".to_string())?;
    if root.name != "Project" {
        return Err(format!("expected <Project> root, got <{}>", root.name));
    }
    let mut out = BTreeMap::new();
    let mut project = BTreeMap::new();
    collect_fields(
        &root,
        &[
            "Name",
            "StartDate",
            "FinishDate",
            "MinutesPerDay",
            "CalendarUID",
        ],
        &mut project,
    );
    for (key, value) in project {
        out.insert(format!("project.{key}"), value);
    }

    let mut tasks: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    if let Some(parent) = child(&root, "Tasks") {
        for task in parent.children.iter().filter(|child| child.name == "Task") {
            let uid = child_text(task, "UID")
                .unwrap_or_else(|| format!("<missing-{}>", tasks.len()));
            let mut fields = BTreeMap::new();
            collect_fields(
                task,
                &[
                    "Name",
                    "WBS",
                    "OutlineLevel",
                    "Start",
                    "Finish",
                    "Duration",
                    "Work",
                    "Milestone",
                ],
                &mut fields,
            );
            fields.insert("PredecessorLink".to_string(), predecessor_summary(task));
            tasks.insert(uid, fields);
        }
    }
    for (uid, fields) in &tasks {
        for (field, value) in fields {
            out.insert(format!("task[{uid}].{field}"), value.clone());
        }
    }

    let mut resources: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    if let Some(parent) = child(&root, "Resources") {
        for resource in parent
            .children
            .iter()
            .filter(|child| child.name == "Resource")
        {
            let uid = child_text(resource, "UID")
                .unwrap_or_else(|| format!("<missing-{}>", resources.len()));
            let mut fields = BTreeMap::new();
            collect_fields(resource, &["Name", "Type", "CalendarUID"], &mut fields);
            resources.insert(uid, fields);
        }
    }
    for (uid, fields) in &resources {
        for (field, value) in fields {
            out.insert(format!("resource[{uid}].{field}"), value.clone());
        }
    }

    if let Some(parent) = child(&root, "Assignments") {
        for assignment in parent
            .children
            .iter()
            .filter(|child| child.name == "Assignment")
        {
            let uid = child_text(assignment, "UID")
                .unwrap_or_else(|| "<missing>".to_string());
            let mut fields = BTreeMap::new();
            collect_fields(
                assignment,
                &[
                    "TaskUID",
                    "ResourceUID",
                    "Units",
                    "Work",
                    "Start",
                    "Finish",
                ],
                &mut fields,
            );
            for (field, reference, collection) in [
                ("TaskUID", "task", &tasks),
                ("ResourceUID", "resource", &resources),
            ] {
                if let Some(value) = fields.get(field) {
                    if !collection.contains_key(value) {
                        out.insert(
                            format!("integrity.assignment[{uid}].{field}"),
                            format!("missing {reference} UID {value}"),
                        );
                    }
                }
            }
            for (field, value) in &fields {
                out.insert(format!("assignment[{uid}].{field}"), value.clone());
            }
        }
    }

    for tag in [
        "Task",
        "Resource",
        "Assignment",
        "PredecessorLink",
        "Calendar",
        "WeekDay",
        "UID",
    ] {
        out.insert(format!("count.{tag}"), count_nodes(&root, tag).to_string());
    }
    Ok(out)
}

pub fn compare_project_xml_bytes(
    expected_bytes: &[u8],
    candidate_bytes: &[u8],
) -> Result<Vec<Delta>, String> {
    let expected = snapshot_from_bytes(expected_bytes)?;
    let candidate = snapshot_from_bytes(candidate_bytes)?;
    Ok(compare_maps(&expected, &candidate))
}

fn category_for(path: &str) -> &'static str {
    if path.starts_with("task[") {
        "task"
    } else if path.starts_with("resource[") {
        "resource"
    } else if path.starts_with("assignment[") || path.starts_with("integrity.assignment[") {
        "assignment"
    } else if path.starts_with("count.") {
        "count"
    } else {
        "project"
    }
}

fn value_label(value: Option<&String>) -> String {
    match value {
        Some(text) => format!("\"{text}\""),
        None => "<missing>".to_string(),
    }
}

fn compare_maps(
    expected: &BTreeMap<String, String>,
    candidate: &BTreeMap<String, String>,
) -> Vec<Delta> {
    let mut keys: BTreeSet<String> = expected.keys().cloned().collect();
    keys.extend(candidate.keys().cloned());
    let mut deltas = Vec::new();
    for key in keys {
        let before = expected.get(&key);
        let after = candidate.get(&key);
        if before != after {
            let message = format!(
                "{key}: {} -> {}",
                value_label(before),
                value_label(after)
            );
            deltas.push(Delta {
                category: category_for(&key).to_string(),
                path: key,
                message,
                before: before.cloned().unwrap_or_default(),
                after: after.cloned().unwrap_or_default(),
            });
        }
    }
    deltas
}

pub fn apply_allowed_deltas(original: &[u8], allowance: &Value) -> Result<Vec<u8>, String> {
    let edits = match allowance.get("allowed_deltas").and_then(Value::as_array) {
        Some(edits) => edits,
        None => return Ok(original.to_vec()),
    };
    let text = std::str::from_utf8(original).map_err(|_| "project-xml-not-utf8".to_string())?;
    let mut patched = text.to_string();
    for edit in edits {
        let kind = edit.get("kind").and_then(Value::as_str).unwrap_or("");
        match kind {
            "text_token_replacement" => {
                let from = edit
                    .get("from")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "allowance-missing-from".to_string())?;
                let to = edit
                    .get("to")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "allowance-missing-to".to_string())?;
                if from.is_empty() {
                    return Err("allowance-empty-from".to_string());
                }
                let expected_count =
                    edit.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
                let actual_count = patched.matches(from).count();
                if actual_count != expected_count {
                    return Err(format!(
                        "allowance-count-mismatch:{from}:expected {expected_count}:actual {actual_count}"
                    ));
                }
                patched = patched.replace(from, to);
            }
            other => return Err(format!("unsupported-project-allowance-kind:{other}")),
        }
    }
    Ok(patched.into_bytes())
}

pub fn mutate_text_replace(bytes: &[u8], from: &str, to: &str) -> Result<Vec<u8>, String> {
    if from.is_empty() {
        return Err("mutation-empty-from".to_string());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "project-xml-not-utf8".to_string())?;
    if !text.contains(from) {
        return Err(format!("mutation-token-missing:{from}"));
    }
    Ok(text.replace(from, to).into_bytes())
}

pub fn validate_expected_structure(bytes: &[u8], expected: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let snapshot = match snapshot_from_bytes(bytes) {
        Ok(snapshot) => snapshot,
        Err(error) => return vec![format!("unreadable project XML: {error}")],
    };
    if let Some(root) = expected.get("required_root").and_then(Value::as_str) {
        match parse_xml(bytes) {
            Ok(parsed) => {
                if parsed.name != root {
                    errors.push(format!(
                        "required_root expected {root}, actual {}",
                        parsed.name
                    ));
                }
            }
            Err(_) => errors.push("project XML root could not be parsed".to_string()),
        }
    }
    match expected.get("semantic_counts").and_then(Value::as_object) {
        Some(counts) => {
            for (tag, value) in counts {
                let expected = value.as_u64().unwrap_or(0);
                let actual = snapshot
                    .get(&format!("count.{tag}"))
                    .and_then(|text| text.parse::<u64>().ok())
                    .unwrap_or(0);
                if actual != expected {
                    errors.push(format!(
                        "semantic count {tag}: expected {expected}, actual {actual}"
                    ));
                }
            }
        }
        None => errors.push("expected_structure missing semantic_counts".to_string()),
    }
    errors
}
