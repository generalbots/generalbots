//! WBS ordering, leaf rollups and pre-scheduling validation (#4289).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::types::*;
use super::MAX_WBS_TASKS;
use super::WBS_BATCH_SIZE;

pub fn recalculate_wbs_codes(tasks: &mut [PlanningTask]) {
    let ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let mut by_parent: HashMap<Option<Uuid>, Vec<usize>> = HashMap::new();
    for (index, task) in tasks.iter().enumerate() {
        let parent = task.parent_id.filter(|id| ids.contains(id));
        by_parent.entry(parent).or_default().push(index);
    }
    for (_, mut indexes) in by_parent {
        indexes.sort_by_key(|i| (tasks[*i].sibling_order, tasks[*i].id));
        for (position, index) in indexes.into_iter().enumerate() {
            tasks[index].sibling_order = position as u32;
        }
    }
    let order_by_id: HashMap<Uuid, (u32, Uuid)> = tasks
        .iter()
        .map(|t| (t.id, (t.sibling_order, t.id)))
        .collect();
    let mut children: HashMap<Option<Uuid>, Vec<Uuid>> = HashMap::new();
    for task in tasks.iter() {
        let parent = task.parent_id.filter(|id| ids.contains(id));
        children.entry(parent).or_default().push(task.id);
    }
    for list in children.values_mut() {
        list.sort_by_key(|id| order_by_id.get(id).copied().unwrap_or((0, *id)));
    }
    let roots = children.get(&None).cloned().unwrap_or_default();
    let mut wbs_by_id: HashMap<Uuid, (String, u32)> = HashMap::new();
    let mut stack: Vec<(Uuid, String, u32)> = roots
        .into_iter()
        .enumerate()
        .rev()
        .map(|(i, id)| (id, format!("{}", i + 1), 1))
        .collect();
    while let Some((id, code, level)) = stack.pop() {
        wbs_by_id.insert(id, (code.clone(), level));
        let kids = children.get(&Some(id)).cloned().unwrap_or_default();
        for (i, child) in kids.into_iter().enumerate().rev() {
            stack.push((child, format!("{code}.{}", i + 1), level + 1));
        }
    }
    for task in tasks.iter_mut() {
        if let Some((code, level)) = wbs_by_id.get(&task.id) {
            task.wbs = code.clone();
            task.outline_level = *level;
        }
    }
}

/// Rolls leaf work effort up each summary chain exactly once. Summary rows
/// never contribute their previous rolled-up value, so nested rollups cannot
/// double count. A summary with no leaf work clears its stale effort.
pub fn rollup_summaries(tasks: &mut [PlanningTask]) {
    let ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let parents: HashMap<Uuid, Option<Uuid>> = tasks
        .iter()
        .map(|t| (t.id, t.parent_id.filter(|id| ids.contains(id))))
        .collect();
    let mut has_children: HashSet<Uuid> = HashSet::new();
    for task in tasks.iter() {
        if let Some(parent) = task.parent_id.filter(|id| ids.contains(id)) {
            has_children.insert(parent);
        }
    }
    let leaf_effort: HashMap<Uuid, (f32, f32)> = tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Work && !has_children.contains(&t.id))
        .map(|t| {
            let (low, high) = match &t.effort {
                Some(range) => (range.low_hours, range.high_hours),
                None => {
                    let hours = f32::from(t.duration_days.unwrap_or(1)) * 8.0;
                    (hours, hours)
                }
            };
            (t.id, (low, high))
        })
        .collect();
    let mut totals: HashMap<Uuid, (f32, f32)> = HashMap::new();
    for (leaf_id, effort) in &leaf_effort {
        let mut cursor = parents.get(leaf_id).copied().flatten();
        let mut visited = HashSet::new();
        while let Some(parent) = cursor {
            if !visited.insert(parent) {
                break;
            }
            let entry = totals.entry(parent).or_insert((0.0, 0.0));
            entry.0 += effort.0;
            entry.1 += effort.1;
            cursor = parents.get(&parent).copied().flatten();
        }
    }
    for task in tasks.iter_mut() {
        if task.kind == PlanningTaskKind::Summary {
            task.effort = totals.get(&task.id).map(|(low, high)| EstimateRange {
                low_hours: *low,
                high_hours: *high,
                confidence: 0.6,
                provenance: EstimateProvenance::ModelInferred,
            });
        }
    }
}

fn push_error(errors: &mut Vec<WbsValidationError>, code: &str, message: String, task_id: Option<Uuid>) {
    errors.push(WbsValidationError {
        code: code.to_string(),
        message,
        task_id,
    });
}

pub fn validate_wbs(tasks: &[PlanningTask]) -> WbsValidation {
    let mut errors = Vec::new();
    let mut seen: HashSet<Uuid> = HashSet::new();
    for task in tasks {
        if !seen.insert(task.id) {
            push_error(
                &mut errors,
                "duplicate_id",
                format!("Conflicting duplicate task id {} at {}", task.id, task.name),
                Some(task.id),
            );
        }
    }
    let ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let parents: HashMap<Uuid, Option<Uuid>> = tasks.iter().map(|t| (t.id, t.parent_id)).collect();
    let dependency_graph: HashMap<Uuid, Vec<Uuid>> = tasks
        .iter()
        .map(|t| {
            let preds = t
                .dependencies
                .iter()
                .filter(|d| d.predecessor_id != t.id && ids.contains(&d.predecessor_id))
                .map(|d| d.predecessor_id)
                .collect();
            (t.id, preds)
        })
        .collect();
    for task in tasks {
        if let Some(parent) = task.parent_id {
            if !ids.contains(&parent) {
                push_error(
                    &mut errors,
                    "missing_parent",
                    format!("Task {} references missing parent {}", task.name, parent),
                    Some(task.id),
                );
            } else {
                let mut cursor = parent;
                let mut visited = HashSet::new();
                while let Some(next) = parents.get(&cursor).copied().flatten() {
                    if !visited.insert(cursor) || next == task.id {
                        push_error(
                            &mut errors,
                            "cyclic_hierarchy",
                            format!("Task {} has a cyclic hierarchy", task.name),
                            Some(task.id),
                        );
                        break;
                    }
                    cursor = next;
                }
            }
        }
        if let Some(effort) = &task.effort {
            if !effort.low_hours.is_finite()
                || !effort.high_hours.is_finite()
                || effort.low_hours <= 0.0
                || effort.high_hours < effort.low_hours
                || !effort.confidence.is_finite()
                || effort.confidence < 0.0
                || effort.confidence > 1.0
            {
                push_error(
                    &mut errors,
                    "invalid_estimate",
                    format!("Task {} has an invalid effort range or confidence", task.name),
                    Some(task.id),
                );
            }
        }
        if task.kind == PlanningTaskKind::Work
            && task.duration_days == Some(0)
            && task.effort.is_none()
        {
            push_error(
                &mut errors,
                "invalid_estimate",
                format!("Task {} has neither a positive duration nor an effort range", task.name),
                Some(task.id),
            );
        }
        for dependency in &task.dependencies {
            if dependency.predecessor_id == task.id {
                push_error(
                    &mut errors,
                    "self_dependency",
                    format!("Task {} depends on itself", task.name),
                    Some(task.id),
                );
            } else if !ids.contains(&dependency.predecessor_id) {
                push_error(
                    &mut errors,
                    "missing_predecessor",
                    format!(
                        "Task {} references missing predecessor {}",
                        task.name, dependency.predecessor_id
                    ),
                    Some(task.id),
                );
            }
        }
        if (task.is_approval_gate || task.kind == PlanningTaskKind::Milestone)
            && task.dependencies.is_empty()
        {
            push_error(
                &mut errors,
                "orphan_gate",
                format!("Gate {} has no predecessor", task.name),
                Some(task.id),
            );
        }
    }
    // Dependency cycles (DFS with colouring); missing predecessors were
    // already reported above and are excluded from the graph.
    let mut state: HashMap<Uuid, u8> = HashMap::new();
    for task in tasks {
        if state.get(&task.id).copied().unwrap_or(0) != 0 {
            continue;
        }
        let mut stack = vec![(task.id, 0usize)];
        while let Some((id, idx)) = stack.pop() {
            let state_id = state.get(&id).copied().unwrap_or(0);
            if state_id == 2 {
                continue;
            }
            if idx == 0 && state_id == 0 {
                state.insert(id, 1);
            }
            let preds = dependency_graph.get(&id).cloned().unwrap_or_default();
            if idx < preds.len() {
                let pred = preds[idx];
                stack.push((id, idx + 1));
                let pred_state = state.get(&pred).copied().unwrap_or(0);
                if pred_state == 1 {
                    push_error(
                        &mut errors,
                        "cyclic_dependency",
                        format!("Dependency cycle at task {pred}"),
                        Some(pred),
                    );
                } else if pred_state == 0 {
                    stack.push((pred, 0));
                }
            } else {
                state.insert(id, 2);
            }
        }
    }
    if tasks.len() > MAX_WBS_TASKS {
        push_error(
            &mut errors,
            "oversized_response",
            format!("WBS has {} rows; limit is {MAX_WBS_TASKS}", tasks.len()),
            None,
        );
    }
    WbsValidation {
        valid: errors.is_empty(),
        errors,
        unresolved_questions: Vec::new(),
        batch_size: WBS_BATCH_SIZE,
        resumable: tasks.len() > WBS_BATCH_SIZE as usize,
    }
}

pub fn summary_task_ids(tasks: &[PlanningTask]) -> HashSet<Uuid> {
    tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Summary)
        .map(|t| t.id)
        .collect()
}

pub fn validation_summary(validation: &WbsValidation) -> String {
    if validation.valid {
        return "valid".to_string();
    }
    validation
        .errors
        .iter()
        .map(|error| format!("{}: {}", error.code, error.message))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn default_plan_name(inputs: &PlanningInputs, brief: &str) -> String {
    let trimmed = brief.trim();
    if !trimmed.is_empty() {
        let short: String = trimmed.chars().take(72).collect();
        return short;
    }
    match inputs.domain.as_str() {
        "aircraft" => "Commercial aircraft development".to_string(),
        "construction" => "Construction project".to_string(),
        "software" => "Software project".to_string(),
        _ => "Project schedule".to_string(),
    }
}
