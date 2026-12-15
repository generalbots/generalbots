//! #4110 — validate the inter-task prerequisite graph before persisting a
//! manual dependency edit.
//!
//! `tasks.dependencies` is the canonical edge list: the tasks a task is
//! *blocked by* (its upstream prerequisites). A new edge may not point at the
//! task itself, repeat an existing edge, name a task outside the caller's
//! branch, or close a path back to the edited task. The cycle is returned in
//! reading order so the UI can show `Design → Review → Build → Design`.

use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Refusal shared by the handler and its unit tests. `code` is machine
/// readable so the UI can localize the message; `path` carries the ids in
/// reading order (`path[0]` is the edited task for a cycle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DependencyError {
    pub code: &'static str,
    pub path: Vec<Uuid>,
}

impl DependencyError {
    fn new(code: &'static str, path: Vec<Uuid>) -> Self {
        Self { code, path }
    }
}

/// Rejects self-links, duplicate links, unknown tasks and cycles. `branch_tasks`
/// is the latest branch-scoped graph read immediately before the write.
pub(crate) fn validate_dependency_set(
    task_id: Uuid,
    branch_tasks: &[(Uuid, Vec<Uuid>)],
    proposed: &[Uuid],
) -> Result<(), DependencyError> {
    let mut seen = HashSet::new();
    for candidate in proposed {
        if *candidate == task_id {
            return Err(DependencyError::new(
                "dependency_self",
                vec![task_id, task_id],
            ));
        }
        if !seen.insert(*candidate) {
            return Err(DependencyError::new(
                "dependency_duplicate",
                vec![*candidate, *candidate],
            ));
        }
    }

    let mut adjacency: HashMap<Uuid, Vec<Uuid>> = branch_tasks.iter().cloned().collect();
    for candidate in proposed {
        if !adjacency.contains_key(candidate) {
            return Err(DependencyError::new(
                "dependency_unavailable",
                vec![*candidate],
            ));
        }
    }
    adjacency.insert(task_id, proposed.to_vec());

    match cycle_from(&adjacency, task_id) {
        Some(path) => Err(DependencyError::new("dependency_cycle", path)),
        None => Ok(()),
    }
}

fn cycle_from(adjacency: &HashMap<Uuid, Vec<Uuid>>, start: Uuid) -> Option<Vec<Uuid>> {
    let mut stack = Vec::new();
    let mut on_stack = HashSet::new();
    let mut visited = HashSet::new();
    walk(start, adjacency, &mut stack, &mut on_stack, &mut visited)
}

fn walk(
    id: Uuid,
    adjacency: &HashMap<Uuid, Vec<Uuid>>,
    stack: &mut Vec<Uuid>,
    on_stack: &mut HashSet<Uuid>,
    visited: &mut HashSet<Uuid>,
) -> Option<Vec<Uuid>> {
    if on_stack.contains(&id) {
        let at = stack.iter().position(|entry| *entry == id).unwrap_or(0);
        let mut path = stack[at..].to_vec();
        path.push(id);
        return Some(path);
    }
    if !visited.insert(id) {
        return None;
    }
    on_stack.insert(id);
    stack.push(id);
    if let Some(dependencies) = adjacency.get(&id) {
        for dependency in dependencies {
            if let Some(path) = walk(*dependency, adjacency, stack, on_stack, visited) {
                return Some(path);
            }
        }
    }
    stack.pop();
    on_stack.remove(&id);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    #[test]
    fn a_cycle_is_reported_in_reading_order() {
        let design = id(1);
        let build = id(2);
        let review = id(3);
        let graph = vec![
            (design, vec![]),
            (build, vec![design]),
            (review, vec![build]),
        ];

        let error = validate_dependency_set(design, &graph, &[review])
            .expect_err("review already waits for build, which waits for design");

        assert_eq!(error.code, "dependency_cycle");
        assert_eq!(error.path, vec![design, review, build, design]);
    }

    #[test]
    fn a_valid_fourth_prerequisite_is_accepted() {
        let design = id(1);
        let build = id(2);
        let review = id(3);
        let docs = id(4);
        let graph = vec![
            (design, vec![]),
            (build, vec![design]),
            (review, vec![build]),
            (docs, vec![]),
        ];

        assert!(
            validate_dependency_set(design, &graph, &[docs]).is_ok(),
            "an unrelated fourth task cannot close a path"
        );
    }

    #[test]
    fn self_links_and_duplicates_are_refused_before_the_cycle_walk() {
        let task = id(1);

        let self_link = validate_dependency_set(task, &[(task, vec![])], &[task])
            .expect_err("a task cannot be its own prerequisite");
        assert_eq!(self_link.code, "dependency_self");

        let duplicate = validate_dependency_set(task, &[(task, vec![])], &[id(2), id(2)])
            .expect_err("the same edge cannot be listed twice");
        assert_eq!(duplicate.code, "dependency_duplicate");
    }

    #[test]
    fn a_task_outside_the_branch_graph_is_unavailable() {
        let task = id(1);
        let error = validate_dependency_set(task, &[(task, vec![])], &[id(9)])
            .expect_err("unknown candidates are refused");
        assert_eq!(error.code, "dependency_unavailable");
        assert_eq!(error.path, vec![id(9)]);
    }
}
