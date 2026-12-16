//! Rust port of the Tasks dependency graph model (#4110).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, Default)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub dependencies: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    pub title: String,
    pub status: String,
    pub available: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Validation {
    pub ok: bool,
    pub code: String,
    pub cycle: Vec<String>,
}

fn dependency_id(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(number) = value.as_i64() {
        return number.to_string();
    }
    if let Some(object) = value.as_object() {
        for key in ["id", "task_id", "depends_on_task_id", "predecessor_id"] {
            if let Some(text) = object.get(key).and_then(Value::as_str) {
                if !text.is_empty() {
                    return text.to_string();
                }
            }
        }
    }
    String::new()
}

pub fn normalize_dependencies(raw: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(entries)) = raw else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for entry in entries {
        let id = dependency_id(entry);
        if !id.is_empty() && seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

pub fn index_tasks(tasks: &[Value]) -> BTreeMap<String, Task> {
    let mut index = BTreeMap::new();
    for row in tasks {
        let id = match row.get("id").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => continue,
        };
        index.insert(
            id.clone(),
            Task {
                id,
                title: row
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                status: row
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                dependencies: normalize_dependencies(row.get("dependencies")),
            },
        );
    }
    index
}

pub fn link_for(index: &BTreeMap<String, Task>, id: &str) -> Link {
    match index.get(id) {
        Some(task) => Link {
            id: id.to_string(),
            title: task.title.clone(),
            status: task.status.clone(),
            available: true,
        },
        None => Link {
            id: id.to_string(),
            title: String::new(),
            status: String::new(),
            available: false,
        },
    }
}

pub fn link_model(index: &BTreeMap<String, Task>, task_id: &str) -> (Vec<Link>, Vec<Link>) {
    let empty = Vec::new();
    let deps = index
        .get(task_id)
        .map(|task| &task.dependencies)
        .unwrap_or(&empty);
    let upstream: Vec<Link> = deps.iter().map(|dep| link_for(index, dep)).collect();
    let downstream: Vec<Link> = index
        .values()
        .filter(|candidate| candidate.id != task_id && candidate.dependencies.iter().any(|dep| dep == task_id))
        .map(|candidate| link_for(index, &candidate.id))
        .collect();
    (upstream, downstream)
}

pub fn path_following_prerequisites(
    index: &BTreeMap<String, Task>,
    candidate_id: &str,
    task_id: &str,
) -> Option<Vec<String>> {
    if candidate_id.is_empty() || task_id.is_empty() {
        return None;
    }
    let mut previous: BTreeMap<String, Option<String>> = BTreeMap::new();
    previous.insert(candidate_id.to_string(), None);
    let mut queue = VecDeque::new();
    queue.push_back(candidate_id.to_string());
    while let Some(id) = queue.pop_front() {
        let deps = index
            .get(&id)
            .map(|task| task.dependencies.clone())
            .unwrap_or_default();
        for dep in deps {
            if previous.contains_key(&dep) {
                continue;
            }
            previous.insert(dep.clone(), Some(id.clone()));
            if dep == task_id {
                let mut chain = Vec::new();
                let mut cursor = Some(dep);
                while let Some(current) = cursor {
                    chain.insert(0, current.clone());
                    cursor = match previous.get(&current) {
                        Some(link) => link.clone(),
                        None => None,
                    };
                }
                return Some(chain);
            }
            queue.push_back(dep);
        }
    }
    None
}

fn cycle_walk(
    id: &str,
    adjacency: &BTreeMap<String, Vec<String>>,
    stack: &mut Vec<String>,
    on_stack: &mut BTreeSet<String>,
    visited: &mut BTreeSet<String>,
) -> Option<Vec<String>> {
    if on_stack.contains(id) {
        let at = stack.iter().position(|item| item == id).unwrap_or(0);
        let mut cycle: Vec<String> = stack[at..].to_vec();
        cycle.push(id.to_string());
        return Some(cycle);
    }
    if visited.contains(id) {
        return None;
    }
    visited.insert(id.to_string());
    on_stack.insert(id.to_string());
    stack.push(id.to_string());
    let deps = adjacency.get(id).cloned().unwrap_or_default();
    for dep in deps {
        if let Some(found) = cycle_walk(&dep, adjacency, stack, on_stack, visited) {
            return Some(found);
        }
    }
    stack.pop();
    on_stack.remove(id);
    None
}

pub fn cycle_for_set(
    index: &BTreeMap<String, Task>,
    task_id: &str,
    links: &[String],
) -> Option<Vec<String>> {
    let mut adjacency: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for task in index.values() {
        adjacency.insert(task.id.clone(), task.dependencies.clone());
    }
    adjacency.insert(task_id.to_string(), links.to_vec());
    let mut stack = Vec::new();
    let mut on_stack = BTreeSet::new();
    let mut visited = BTreeSet::new();
    cycle_walk(task_id, &adjacency, &mut stack, &mut on_stack, &mut visited)
}

pub fn validate_set(
    index: &BTreeMap<String, Task>,
    task_id: &str,
    links: &[String],
) -> Validation {
    let mut seen = BTreeSet::new();
    for candidate in links {
        if candidate == task_id {
            return Validation {
                ok: false,
                code: "self".to_string(),
                cycle: vec![task_id.to_string(), task_id.to_string()],
            };
        }
        if !seen.insert(candidate.clone()) {
            return Validation {
                ok: false,
                code: "duplicate".to_string(),
                cycle: vec![candidate.clone(), candidate.clone()],
            };
        }
    }
    if let Some(cycle) = cycle_for_set(index, task_id, links) {
        return Validation {
            ok: false,
            code: "cycle".to_string(),
            cycle,
        };
    }
    Validation {
        ok: true,
        code: String::new(),
        cycle: Vec::new(),
    }
}

pub fn validate_add(
    index: &BTreeMap<String, Task>,
    task_id: &str,
    links: &[String],
    candidate_id: &str,
) -> Validation {
    if candidate_id.is_empty() {
        return Validation {
            ok: false,
            code: "unavailable".to_string(),
            cycle: vec![candidate_id.to_string()],
        };
    }
    if candidate_id == task_id {
        return Validation {
            ok: false,
            code: "self".to_string(),
            cycle: vec![task_id.to_string(), task_id.to_string()],
        };
    }
    if links.iter().any(|link| link == candidate_id) {
        return Validation {
            ok: false,
            code: "duplicate".to_string(),
            cycle: vec![candidate_id.to_string(), candidate_id.to_string()],
        };
    }
    if !index.contains_key(candidate_id) {
        return Validation {
            ok: false,
            code: "unavailable".to_string(),
            cycle: vec![candidate_id.to_string()],
        };
    }
    if let Some(chain) = path_following_prerequisites(index, candidate_id, task_id) {
        let mut cycle = vec![task_id.to_string()];
        cycle.extend(chain);
        return Validation {
            ok: false,
            code: "cycle".to_string(),
            cycle,
        };
    }
    let mut proposed = links.to_vec();
    proposed.push(candidate_id.to_string());
    validate_set(index, task_id, &proposed)
}

pub fn search_tasks(
    index: &BTreeMap<String, Task>,
    task_id: &str,
    links: &[String],
    query: &str,
) -> Vec<Task> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut excluded = BTreeSet::new();
    excluded.insert(task_id.to_string());
    for link in links {
        excluded.insert(link.clone());
    }
    let mut results: Vec<Task> = index
        .values()
        .filter(|task| {
            !excluded.contains(&task.id)
                && (task.title.to_lowercase().contains(&needle)
                    || task.id.to_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    results.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    results.truncate(8);
    results
}

pub fn cycle_text(index: &BTreeMap<String, Task>, cycle: &[String]) -> String {
    cycle
        .iter()
        .map(|id| match index.get(id) {
            Some(task) if !task.title.is_empty() => task.title.clone(),
            _ => "Unavailable task".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" \u{2192} ")
}

pub fn same_set(left: &[String], right: &[String]) -> bool {
    let mut counts: BTreeMap<&str, i32> = BTreeMap::new();
    for id in left {
        *counts.entry(id.as_str()).or_insert(0) += 1;
    }
    for id in right {
        let count = counts.entry(id.as_str()).or_insert(0);
        if *count == 0 {
            return false;
        }
        *count -= 1;
    }
    counts.values().all(|count| *count == 0) && left.len() == right.len()
}

pub fn draft_count(baseline: &[String], links: &[String]) -> usize {
    let mut counts: BTreeMap<&str, i32> = BTreeMap::new();
    for id in baseline {
        *counts.entry(id.as_str()).or_insert(0) += 1;
    }
    let mut count = 0_i32;
    for id in links {
        let found = counts.entry(id.as_str()).or_insert(0);
        if *found > 0 {
            *found -= 1;
        } else {
            count += 1;
        }
    }
    for value in counts.values() {
        count += *value;
    }
    count.unsigned_abs() as usize
}
