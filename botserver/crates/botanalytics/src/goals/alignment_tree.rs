//! Nesting and weighted rollup for the objective alignment tree (#3220).
//!
//! Pure functions: no database, no HTTP. [`build_alignment_forest`] turns the
//! flat rows returned by the recursive CTE into nested [`AlignmentNode`]s and
//! computes every parent's progress from its children.

use super::*;
use std::collections::{HashMap, HashSet, VecDeque};

/// Nest a flat list of nodes and roll progress up the tree.
///
/// A node with children takes the weighted average of those children
/// (`child.progress × child.weight`); leaves keep their stored progress. A
/// non-positive weight counts as `1` so a misconfigured row cannot zero the
/// rollup. Links to a parent outside the list (orphans) and links that would
/// close a loop are cut, so the result is always a forest — a `parent_id` cycle
/// can neither hang the recursion nor lose its members.
pub(crate) fn build_alignment_forest(mut nodes: Vec<AlignmentNode>) -> Vec<AlignmentNode> {
    let index: HashMap<Uuid, usize> = nodes
        .iter()
        .enumerate()
        .map(|(position, node)| (node.objective.id, position))
        .collect();

    let mut parent_of: Vec<Option<usize>> = nodes
        .iter()
        .map(|node| {
            node.objective
                .parent_id
                .and_then(|parent| index.get(&parent).copied())
        })
        .collect();

    // A → B → A becomes "A is a root, B is a child of A": cutting the edge of
    // every node whose ancestor walk loops removes all cycles.
    for position in 0..parent_of.len() {
        if chain_loops(position, &parent_of) {
            parent_of[position] = None;
        }
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (position, parent) in parent_of.iter().enumerate() {
        match parent {
            Some(parent) => {
                if let Some(list) = children.get_mut(*parent) {
                    list.push(position);
                }
            }
            None => roots.push(position),
        }
    }

    sort_by_created(&mut roots, &nodes);
    for list in children.iter_mut() {
        sort_by_created(list, &nodes);
    }

    // Breadth-first order visits a child after its parent, so walking it
    // backwards rolls every subtree up before its parent needs it.
    let mut order: Vec<usize> = Vec::new();
    let mut queue: VecDeque<usize> = roots.iter().copied().collect();
    while let Some(position) = queue.pop_front() {
        order.push(position);
        if let Some(list) = children.get(position) {
            queue.extend(list.iter().copied());
        }
    }

    for position in order.iter().rev() {
        let rollup = {
            let list = children.get(*position).map(Vec::as_slice).unwrap_or(&[]);
            let child_nodes: Vec<&AlignmentNode> =
                list.iter().filter_map(|child| nodes.get(*child)).collect();
            weighted_progress(&child_nodes)
        };
        if let Some(progress) = rollup {
            if let Some(node) = nodes.get_mut(*position) {
                node.objective.progress = progress;
            }
        }
    }

    let mut arena: Vec<Option<AlignmentNode>> = nodes.into_iter().map(Some).collect();
    let mut forest = Vec::with_capacity(roots.len());
    for root in roots {
        if let Some(node) = take_node(root, &mut arena, &children) {
            forest.push(node);
        }
    }
    forest
}

fn chain_loops(start: usize, parent_of: &[Option<usize>]) -> bool {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut current = parent_of.get(start).copied().flatten();
    while let Some(position) = current {
        if !seen.insert(position) {
            return true;
        }
        current = parent_of.get(position).copied().flatten();
    }
    false
}

fn sort_by_created(positions: &mut [usize], nodes: &[AlignmentNode]) {
    positions.sort_by(|left, right| match (nodes.get(*left), nodes.get(*right)) {
        (Some(left_node), Some(right_node)) => left_node
            .objective
            .created_at
            .cmp(&right_node.objective.created_at)
            .then_with(|| left_node.objective.id.cmp(&right_node.objective.id)),
        _ => std::cmp::Ordering::Equal,
    });
}

fn weighted_progress(children: &[&AlignmentNode]) -> Option<f32> {
    if children.is_empty() {
        return None;
    }
    let mut weighted_total = 0.0_f64;
    let mut total_weight = 0.0_f64;
    for child in children {
        let weight = f64::from(child.objective.weight);
        let weight = if weight > 0.0 { weight } else { 1.0 };
        weighted_total += f64::from(child.objective.progress) * weight;
        total_weight += weight;
    }
    if total_weight <= 0.0 {
        None
    } else {
        Some((weighted_total / total_weight) as f32)
    }
}

/// Move a node out of the arena and paste its descendants underneath it.
fn take_node(
    position: usize,
    arena: &mut [Option<AlignmentNode>],
    children: &[Vec<usize>],
) -> Option<AlignmentNode> {
    let mut node = arena.get_mut(position).and_then(|slot| slot.take())?;
    if let Some(list) = children.get(position) {
        for child in list.iter().copied() {
            if let Some(child_node) = take_node(child, arena, children) {
                node.children.push(child_node);
            }
        }
    }
    Some(node)
}

#[cfg(test)]
#[path = "alignment_tree_tests.rs"]
mod alignment_tree_tests;
