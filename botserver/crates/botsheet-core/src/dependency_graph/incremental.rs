//! Cached, incrementally-maintained dependency graph (#784).
//!
//! Every edit used to rebuild the whole graph (`build_dependency_graph` +
//! `find_cycles`) before recalculating, which is O(cells) of formula parsing
//! per keystroke. A [`DepGraph`] is built once when a sheet session loads and
//! only the edited cells' edges change afterwards: `on_edit` removes the
//! previous referenced set of a formula cell and adds its new one, then
//! recomputes the cycle list. Recalculation reuses the cached topology, so the
//! per-keystroke cost is proportional to the edited formula only.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::types::Worksheet;

use super::extract::extract_referenced_cells;
use super::order::collect_dependents;
use super::{key_to_string, CellKey};

/// Outcome of one recalculation pass.
///
/// The caller must treat a non-empty `skipped_*` list as an incomplete
/// recalculation: those cells keep their previous value. Cycle members are
/// always reported and never evaluated; cells refused by the configured cap
/// are reported in coordinate order (#3202).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecalcOutcome {
    /// Formula cells evaluated in this pass.
    pub evaluated: usize,
    /// Formula cells kept at their previous value because the cap was hit.
    pub skipped_by_cap: Vec<CellKey>,
    /// Cells kept at their previous value because they form a reference cycle.
    pub skipped_cycles: Vec<CellKey>,
    /// True when at least one dependent was refused by the configured cap.
    pub hit_cap: bool,
}

impl RecalcOutcome {
    /// Number of cells that were not recalculated, whatever the reason.
    pub fn skipped_total(&self) -> usize {
        self.skipped_by_cap.len() + self.skipped_cycles.len()
    }

    /// True when every reachable cell was evaluated.
    pub fn is_complete(&self) -> bool {
        self.skipped_by_cap.is_empty() && self.skipped_cycles.is_empty()
    }
}

/// Mutable dependency graph for one worksheet.
///
/// `dependents` maps a referenced cell to the formula cells that read it;
/// `formula_refs` records, per formula cell, the cells it reads so an edit can
/// remove exactly the edges that no longer apply. `cycles` caches the cells
/// participating in reference loops, recomputed on structural edits.
#[derive(Default)]
pub struct DepGraph {
    dependents: HashMap<CellKey, HashSet<CellKey>>,
    formula_refs: HashMap<CellKey, HashSet<CellKey>>,
    cycles: Vec<CellKey>,
}

impl DepGraph {
    /// Builds the graph and cycle list for a whole worksheet (session load,
    /// worksheet addition, or any structural bulk change).
    pub fn build(worksheet: &Worksheet) -> Self {
        let mut graph = Self::default();
        let keys: Vec<CellKey> = worksheet
            .data
            .keys()
            .filter_map(|k| {
                k.split_once(',')
                    .and_then(|(r, c)| Some((r.parse().ok()?, c.parse().ok()?)))
            })
            .collect();
        graph.on_edit(worksheet, &keys);
        graph
    }

    /// Applies the formula of the given cells to the graph: edges of previous
    /// formulas are removed, edges of the current formulas are added, and the
    /// cycle list is refreshed. Cells without a formula are treated as
    /// formula-less (their old edges are removed).
    pub fn on_edit(&mut self, worksheet: &Worksheet, keys: &[CellKey]) {
        for &key in keys {
            if let Some(old_refs) = self.formula_refs.remove(&key) {
                for referenced in old_refs {
                    if let Some(dependents) = self.dependents.get_mut(&referenced) {
                        dependents.remove(&key);
                        if dependents.is_empty() {
                            self.dependents.remove(&referenced);
                        }
                    }
                }
            }
            let key_str = key_to_string(key);
            let Some(cell) = worksheet.data.get(&key_str) else {
                continue;
            };
            let Some(formula) = &cell.formula else {
                continue;
            };
            let new_refs: HashSet<CellKey> =
                extract_referenced_cells(formula).into_iter().collect();
            for referenced in &new_refs {
                self.dependents.entry(*referenced).or_default().insert(key);
            }
            self.formula_refs.insert(key, new_refs);
        }
        self.recompute_cycles();
    }

    /// Cells currently participating in reference cycles, cached since the
    /// last structural edit. Recalculation skips them.
    pub fn cycles(&self) -> &[CellKey] {
        &self.cycles
    }

    /// Recalculates the dependents of a single changed cell (typed engine).
    pub fn recalc_cascade_typed(
        &self,
        worksheet: &mut Worksheet,
        changed: CellKey,
        max_iterations: usize,
    ) -> RecalcOutcome {
        self.recalc_cascade_typed_many(worksheet, std::slice::from_ref(&changed), max_iterations)
    }

    /// Recalculates the dependents of several roots (paste, clear, resize)
    /// using the cached topology, in dependency order. Cycle members are
    /// reported but not re-evaluated; `max_iterations` bounds a pass so a very
    /// large chain cannot monopolize the request thread.
    pub fn recalc_cascade_typed_many(
        &self,
        worksheet: &mut Worksheet,
        roots: &[CellKey],
        max_iterations: usize,
    ) -> RecalcOutcome {
        let order = collect_dependents(roots, &self.dependents);
        self.run_cascade(worksheet, roots, order, max_iterations)
    }

    fn run_cascade(
        &self,
        worksheet: &mut Worksheet,
        roots: &[CellKey],
        order: Vec<CellKey>,
        max_iterations: usize,
    ) -> RecalcOutcome {
        let cyclic: HashSet<CellKey> = self.cycles.iter().copied().collect();
        let mut outcome = RecalcOutcome::default();
        for cell_key in order {
            if cyclic.contains(&cell_key) {
                // Deterministic and explicit: a cycle is never re-evaluated
                // and never counted as a successful recalculation (#3202).
                outcome.skipped_cycles.push(cell_key);
                continue;
            }
            let key_str = key_to_string(cell_key);
            let Some(cell) = worksheet.data.get(&key_str) else {
                continue;
            };
            let Some(formula) = cell.formula.as_deref() else {
                continue;
            };
            // The cap counts evaluated formulas; the rest keep their previous
            // value and are reported to the caller. Tested before evaluating
            // (and before cloning) so a huge fan-out stays cheap.
            if outcome.evaluated >= max_iterations {
                outcome.hit_cap = true;
                outcome.skipped_by_cap.push(cell_key);
                continue;
            }
            let result = crate::engine::evaluate_typed(formula, worksheet);
            let display = result.display();
            if let Some(target) = worksheet.data.get_mut(&key_str) {
                if target.value.as_deref() != Some(display.as_str()) {
                    target.value = Some(display);
                }
                target.typed = Some(result);
            }
            outcome.evaluated += 1;
        }
        if outcome.hit_cap {
            log::warn!(
                "recalculation stopped after {max_iterations} cells; {} dependents of {roots:?} \
                 keep their previous values (raise {})",
                outcome.skipped_by_cap.len(),
                crate::limits::MAX_RECALC_CELLS_ENV
            );
        }
        outcome.skipped_by_cap.sort_unstable();
        outcome.skipped_cycles.sort_unstable();
        outcome
    }

    fn recompute_cycles(&mut self) {
        self.cycles = find_cycles_in(&self.dependents);
    }
}

/// Kahn-style cycle detection over a `referenced -> dependents` map: nodes
/// that survive full stripping take part in at least one cycle (#784).
///
/// Generic over the key so the workbook graph reuses it (#3203).
pub fn find_cycles_in<K>(graph: &HashMap<K, HashSet<K>>) -> Vec<K>
where
    K: Clone + std::hash::Hash + Eq + Ord,
{
    let mut in_degree: HashMap<K, usize> = HashMap::new();
    for node in graph.keys() {
        in_degree.entry(node.clone()).or_insert(0);
    }
    for dependents in graph.values() {
        for d in dependents {
            *in_degree.entry(d.clone()).or_insert(0) += 1;
        }
    }
    let mut queue: VecDeque<K> = in_degree
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut removed: HashSet<K> = HashSet::new();
    while let Some(node) = queue.pop_front() {
        removed.insert(node.clone());
        if let Some(dependents) = graph.get(&node) {
            for d in dependents {
                if let Some(deg) = in_degree.get_mut(d) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 && !removed.contains(d) {
                        queue.push_back(d.clone());
                    }
                }
            }
        }
    }
    let mut cyclic: Vec<K> = in_degree
        .keys()
        .filter(|k| !removed.contains(*k))
        .cloned()
        .collect();
    cyclic.sort();
    cyclic
}

#[cfg(test)]
#[path = "incremental_tests.rs"]
mod tests;
