use std::collections::HashMap;
use uuid::Uuid;

use crate::types::*;

fn progress(task: &ProjectTask) -> u8 {
    task.percent_complete.min(100)
}

fn is_open(task: &ProjectTask) -> bool {
    progress(task) < 100
        && task.status != TaskStatus::Completed
        && task.status != TaskStatus::Cancelled
}

fn has_started(task: &ProjectTask) -> bool {
    progress(task) > 0
        || task.status == TaskStatus::InProgress
        || task.actual_start.is_some()
}

/// Classify each dependency as an upcoming link, a satisfied link or an actual
/// blocking condition. A start-to-start link is satisfied once its predecessor
/// has started, even while both tasks are still open.
pub(super) fn classify(
    task: &ProjectTask,
    predecessor: &ProjectTask,
    dependency: &TaskDependency,
) -> (&'static str, &'static str) {
    if !is_open(task) {
        return ("satisfied", "task-complete");
    }
    if !is_open(predecessor) {
        return ("satisfied", "predecessor-complete");
    }
    match dependency.dependency_type {
        DependencyType::StartToStart | DependencyType::StartToFinish => {
            if has_started(predecessor) {
                return ("satisfied", "predecessor-started");
            }
            if has_started(task) {
                return ("blocking", "successor-started-before-predecessor");
            }
            ("upcoming", "predecessor-not-started")
        }
        DependencyType::FinishToStart | DependencyType::FinishToFinish => {
            if has_started(task) || has_started(predecessor) {
                return ("blocking", "predecessor-not-finished");
            }
            ("upcoming", "predecessor-not-started")
        }
    }
}

pub(super) fn build_blockers(
    order: &[Uuid],
    by_id: &HashMap<Uuid, &ProjectTask>,
) -> Vec<TaskBlocker> {
    let mut rows = Vec::new();
    for task_id in order {
        let Some(task) = by_id.get(task_id).copied() else {
            continue;
        };
        for dependency in &task.dependencies {
            let Some(predecessor) = by_id.get(&dependency.predecessor_id).copied() else {
                continue;
            };
            let (state, reason) = classify(task, predecessor, dependency);
            rows.push(TaskBlocker {
                task_id: task.id,
                predecessor_id: predecessor.id,
                dependency_type: dependency.dependency_type,
                state: state.to_string(),
                reason: reason.to_string(),
            });
        }
    }
    rows
}
