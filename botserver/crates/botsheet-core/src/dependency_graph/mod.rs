//! Dependency tracking and cascading recalculation for worksheet formulas.

pub mod extract;
pub mod incremental;
pub mod order;
pub mod workbook;

pub use extract::{extract_cross_sheet_cells, extract_referenced_cells};
pub use incremental::{DepGraph, RecalcOutcome};
pub use order::collect_dependents;
pub use workbook::{WorkbookCell, WorkbookDepGraph, WorkbookRecalcOutcome};

use std::collections::{HashMap, HashSet};

use crate::types::Worksheet;

pub type CellKey = (u32, u32);

pub fn cell_key(row: u32, col: u32) -> CellKey {
    (row, col)
}

pub fn key_to_string(k: CellKey) -> String {
    format!("{},{}", k.0, k.1)
}

pub fn key_from_string(s: &str) -> Option<CellKey> {
    let mut parts = s.split(',');
    let row: u32 = parts.next()?.parse().ok()?;
    let col: u32 = parts.next()?.parse().ok()?;
    Some((row, col))
}

pub fn build_dependency_graph(worksheet: &Worksheet) -> HashMap<CellKey, HashSet<CellKey>> {
    let mut deps: HashMap<CellKey, HashSet<CellKey>> = HashMap::new();

    for (key, cell) in &worksheet.data {
        let Some(formula) = &cell.formula else {
            continue;
        };
        let Some(target) = key_from_string(key) else {
            continue;
        };
        for referenced in extract_referenced_cells(formula) {
            // Self-references stay in the graph so `find_cycles` reports
            // them (`#CIRC!`); recalc reports cyclic nodes without evaluating
            // them (#3202).
            deps.entry(referenced).or_default().insert(target);
        }
    }

    deps
}

/// Recalculates every formula that depends on `changed`, in dependency order.
///
/// `max_iterations` bounds the number of formulas evaluated in one pass so that
/// a very large dependency chain cannot monopolize the request thread. Cells
/// refused by the bound and cycle members keep their previous values and are
/// returned in [`RecalcOutcome`] so the caller can surface them (#3202).
pub fn recalc_cascade<F>(
    worksheet: &mut Worksheet,
    changed: CellKey,
    evaluator: F,
    max_iterations: usize,
) -> RecalcOutcome
where
    F: Fn(&str, &Worksheet) -> String,
{
    let graph = build_dependency_graph(worksheet);
    let order = collect_dependents(&[changed], &graph);
    let cycles: HashSet<CellKey> = incremental::find_cycles_in(&graph).into_iter().collect();

    let mut outcome = RecalcOutcome::default();
    for cell_key in order {
        if cycles.contains(&cell_key) {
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
        if outcome.evaluated >= max_iterations {
            outcome.hit_cap = true;
            outcome.skipped_by_cap.push(cell_key);
            continue;
        }
        let result = evaluator(formula, worksheet);
        if let Some(target) = worksheet.data.get_mut(&key_str) {
            if target.value.as_deref() != Some(result.as_str()) {
                target.value = Some(result);
            }
        }
        outcome.evaluated += 1;
    }
    if outcome.hit_cap {
        log::warn!(
            "recalculation stopped after {max_iterations} cells; {} dependents of {changed:?} \
             keep their previous values (raise {})",
            outcome.skipped_by_cap.len(),
            crate::limits::MAX_RECALC_CELLS_ENV
        );
    }
    outcome.skipped_by_cap.sort_unstable();
    outcome.skipped_cycles.sort_unstable();
    outcome
}

/// Finds the cells that participate in a reference cycle, if any (#784).
///
/// A formula cell is reported when it is reachable from itself through the
/// dependency graph. The caller can surface these as `#CIRC!` instead of
/// silently evaluating them in a degraded order.
pub fn find_cycles(worksheet: &Worksheet) -> Vec<CellKey> {
    incremental::find_cycles_in(&build_dependency_graph(worksheet))
}

/// Recalculates dependents of `changed` using the typed engine, stopping when
/// the limit is reached. Cycle members are reported but not re-evaluated.
///
/// One-shot flavor: builds a fresh cached graph for the call. Session-bound
/// callers use [`DepGraph`] directly so the topology survives across edits
/// (#784).
pub fn recalc_cascade_typed(
    worksheet: &mut Worksheet,
    changed: CellKey,
    max_iterations: usize,
) -> RecalcOutcome {
    let graph = DepGraph::build(worksheet);
    graph.recalc_cascade_typed(worksheet, changed, max_iterations)
}

#[cfg(test)]
#[path = "dg_tests.rs"]
mod tests;
