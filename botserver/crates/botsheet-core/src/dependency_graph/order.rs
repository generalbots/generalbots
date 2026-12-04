//! Evaluation ordering for dependent cells.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::Hash;

/// Returns the cells that must be recalculated after `roots` change, in an
/// order where every cell appears after the cells it depends on.
///
/// The result is limited to cells reachable from `roots` through the dependency
/// graph. Cells taking part in a reference cycle cannot be ordered and are
/// appended last in coordinate order; the caller reports them instead of
/// evaluating them (#3202). A min-heap keeps the emitted order independent of
/// `HashMap` iteration order, so a capped pass always stops at the same cell.
///
/// The key type is generic so the per-worksheet graph (`(row, col)`) and the
/// workbook graph (`(sheet, row, col)`, #3203) share one implementation.
pub fn collect_dependents<K>(roots: &[K], graph: &HashMap<K, HashSet<K>>) -> Vec<K>
where
    K: Clone + Hash + Eq + Ord,
{
    // Reachable set: every dependent of every root, transitively.
    let mut reachable: HashSet<K> = HashSet::new();
    let mut queue: VecDeque<K> = VecDeque::new();
    for root in roots {
        if reachable.insert(root.clone()) {
            queue.push_back(root.clone());
        }
    }
    while let Some(node) = queue.pop_front() {
        let Some(dependents) = graph.get(&node) else {
            continue;
        };
        for next in dependents {
            if reachable.insert(next.clone()) {
                queue.push_back(next.clone());
            }
        }
    }

    // In-degree counted only over edges internal to the reachable subgraph.
    let mut in_degree: HashMap<K, usize> = reachable.iter().map(|k| (k.clone(), 0)).collect();
    for node in &reachable {
        let Some(dependents) = graph.get(node) else {
            continue;
        };
        for next in dependents {
            if let Some(degree) = in_degree.get_mut(next) {
                *degree += 1;
            }
        }
    }

    let mut ready: BinaryHeap<Reverse<K>> = in_degree
        .iter()
        .filter(|(_, &degree)| degree == 0)
        .map(|(key, _)| Reverse(key.clone()))
        .collect();

    let mut ordered: Vec<K> = Vec::with_capacity(reachable.len());
    let mut emitted: HashSet<K> = HashSet::with_capacity(reachable.len());

    while let Some(Reverse(node)) = ready.pop() {
        if !emitted.insert(node.clone()) {
            continue;
        }
        ordered.push(node.clone());
        let Some(dependents) = graph.get(&node) else {
            continue;
        };
        for next in dependents {
            let Some(degree) = in_degree.get_mut(next) else {
                continue;
            };
            *degree = degree.saturating_sub(1);
            if *degree == 0 && !emitted.contains(next) {
                ready.push(Reverse(next.clone()));
            }
        }
    }

    // Anything left is part of a cycle; keep it in a stable order for the
    // caller to report (#3202).
    if ordered.len() < reachable.len() {
        let mut cyclic: Vec<K> = reachable
            .into_iter()
            .filter(|k| !emitted.contains(k))
            .collect();
        cyclic.sort();
        ordered.extend(cyclic);
    }

    ordered
}
