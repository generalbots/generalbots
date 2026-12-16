//! Workbook-wide dependency graph (#3203).
//!
//! The per-worksheet [`super::DepGraph`] deliberately ignores sheet-qualified
//! references so the grid keeps its cheap local topology (#783, #784). The
//! edit-time cascade, however, must refresh dependents on *any* worksheet of
//! the same workbook: a formula on `Sheet2` reading `Data!A1` has to be
//! re-evaluated when `Data!A1` changes.
//!
//! This module keys every formula cell by `(worksheet, row, col)`, records
//! both local and cross-sheet edges, and re-evaluates the reachable cells in
//! workbook order, sharing the configurable cap and the cycle report with the
//! per-sheet pass (#3202).
//!
//! The graph is built from the worksheet set on each edit instead of being
//! cached per session: the workbook is the only source of truth for worksheet
//! names and indexes, and a rebuild costs the same order of work the edit
//! already spends pricing its cascade. Caching it would need invalidation on
//! every structural edit (add/rename/delete/reorder), which no caller does
//! today.

use std::collections::{HashMap, HashSet};

use super::extract::{extract_cross_sheet_cells, extract_referenced_cells};
use super::incremental::find_cycles_in;
use super::order::collect_dependents;
use super::{key_from_string, key_to_string, CellKey};
use crate::types::Worksheet;

/// A workbook-scoped cell address: worksheet key, row, column.
///
/// The worksheet key is the lowercased sheet name, because sheet lookups are
/// case-insensitive (`engine::eval::resolve_reference`), or `#<index>` for an
/// unnamed worksheet, which no `sheet!cell` reference can target.
pub type WorkbookCell = (String, u32, u32);

/// Outcome of one workbook-wide recalculation pass.
///
/// The skipped lists keep the worksheet name, which the per-worksheet
/// [`RecalcOutcome`](super::RecalcOutcome) cannot carry: a cycle on `Sheet2`
/// is not the same cell as a cycle at the same coordinates on the edited
/// sheet (#3202, #3203).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkbookRecalcOutcome {
    /// Formula cells evaluated in this pass, across every worksheet.
    pub evaluated: usize,
    /// Formula cells kept at their previous value because the cap was hit.
    pub skipped_by_cap: Vec<WorkbookCell>,
    /// Cells kept at their previous value because they form a cycle.
    pub skipped_cycles: Vec<WorkbookCell>,
    /// True when at least one dependent was refused by the configured cap.
    pub hit_cap: bool,
}

impl WorkbookRecalcOutcome {
    /// Number of cells that were not recalculated, whatever the reason.
    pub fn skipped_total(&self) -> usize {
        self.skipped_by_cap.len() + self.skipped_cycles.len()
    }

    /// True when every reachable cell was evaluated.
    pub fn is_complete(&self) -> bool {
        self.skipped_by_cap.is_empty() && self.skipped_cycles.is_empty()
    }
}

/// Mutable dependency graph for a whole workbook.
///
/// `dependents` maps a referenced cell to the formula cells that read it;
/// `formula_refs` records, per formula cell, the cells it reads so an edit can
/// remove exactly the edges that no longer apply. `cycles` caches the cells
/// participating in reference loops, recomputed on structural edits.
#[derive(Default)]
pub struct WorkbookDepGraph {
    dependents: HashMap<WorkbookCell, HashSet<WorkbookCell>>,
    formula_refs: HashMap<WorkbookCell, HashSet<WorkbookCell>>,
    cycles: Vec<WorkbookCell>,
    /// Lowercased worksheet keys this graph was built from, in workbook order.
    /// A rename, insert, delete or reorder changes this signature, so a cached
    /// graph can tell it no longer covers the workbook (#3704).
    sheet_keys: Vec<String>,
}

impl WorkbookDepGraph {
    /// Builds the graph and cycle list for every worksheet of a workbook.
    pub fn build(worksheets: &[Worksheet]) -> Self {
        let mut graph = Self {
            sheet_keys: worksheets
                .iter()
                .enumerate()
                .map(|(index, worksheet)| sheet_key(worksheet, index))
                .collect(),
            ..Self::default()
        };
        for (index, worksheet) in worksheets.iter().enumerate() {
            let cells: Vec<CellKey> = worksheet
                .data
                .keys()
                .filter_map(|k| key_from_string(k))
                .collect();
            graph.apply(worksheets, index, &cells);
        }
        graph.recompute_cycles();
        graph
    }

    /// Applies the formulas of the given cells to the graph: edges of previous
    /// formulas are removed, edges of the current formulas are added, and the
    /// cycle list is refreshed. Cells without a formula lose their old edges.
    pub fn on_edit(&mut self, worksheets: &[Worksheet], index: usize, keys: &[CellKey]) {
        if self.apply(worksheets, index, keys) {
            self.recompute_cycles();
        }
    }

    /// Edge maintenance without the cycle pass, so building a workbook does it
    /// once instead of once per worksheet. Returns true when a formula
    /// appeared, disappeared or changed its referenced set (#3704).
    fn apply(&mut self, worksheets: &[Worksheet], index: usize, keys: &[CellKey]) -> bool {
        let Some(worksheet) = worksheets.get(index) else {
            return false;
        };
        let owner = sheet_key(worksheet, index);
        let mut changed = false;
        for &(row, col) in keys {
            let cell_id = (owner.clone(), row, col);
            let new_refs = worksheet
                .data
                .get(&key_to_string((row, col)))
                .and_then(|cell| cell.formula.as_deref())
                .map(|formula| workbook_refs(formula, &owner));
            let old_refs = self.formula_refs.get(&cell_id).cloned();
            if old_refs == new_refs {
                continue;
            }
            if let Some(old_refs) = old_refs {
                for referenced in old_refs {
                    if let Some(dependents) = self.dependents.get_mut(&referenced) {
                        dependents.remove(&cell_id);
                        if dependents.is_empty() {
                            self.dependents.remove(&referenced);
                        }
                    }
                }
            }
            match new_refs {
                Some(new_refs) => {
                    for referenced in &new_refs {
                        self.dependents
                            .entry(referenced.clone())
                            .or_default()
                            .insert(cell_id.clone());
                    }
                    self.formula_refs.insert(cell_id, new_refs);
                }
                None => {
                    self.formula_refs.remove(&cell_id);
                }
            }
            changed = true;
        }
        changed
    }

    /// Cells currently participating in reference cycles, cached since the
    /// last structural edit. Recalculation skips them.
    pub fn cycles(&self) -> &[WorkbookCell] {
        &self.cycles
    }

    /// Number of formula cells tracked by the graph. The edit path reuses this
    /// count to price a cascade instead of walking every cell again (#3704).
    pub fn formula_count(&self) -> usize {
        self.formula_refs.len()
    }

    /// True when this graph was built from exactly these worksheets (same
    /// count, order and lowercased names). A rename, insert, delete or reorder
    /// makes a cached graph stale and forces a rebuild.
    pub fn covers(&self, worksheets: &[Worksheet]) -> bool {
        if self.sheet_keys.len() != worksheets.len() {
            return false;
        }
        worksheets
            .iter()
            .enumerate()
            .all(|(index, worksheet)| self.sheet_keys[index] == sheet_key(worksheet, index))
    }

    /// Number of dependent cells reachable from `roots` (cells of worksheet
    /// `index`) anywhere in the workbook. Used to price a cascade before it
    /// runs, so the estimate covers cross-sheet dependents too (#2435, #3203).
    pub fn reachable_dependent_count(
        &self,
        worksheets: &[Worksheet],
        index: usize,
        roots: &[CellKey],
    ) -> usize {
        let Some(owner) = worksheets
            .get(index)
            .map(|worksheet| sheet_key(worksheet, index))
        else {
            return 0;
        };
        let roots = scoped_roots(&owner, roots);
        collect_dependents(&roots, &self.dependents)
            .len()
            .saturating_sub(roots.len())
    }

    /// Recalculates every dependent of `roots` (cells of worksheet `index`)
    /// across the workbook, using the cached topology, in dependency order.
    ///
    /// Cycle members are reported but not re-evaluated; `max_iterations`
    /// bounds the whole pass so a very large chain cannot monopolize the
    /// request thread. A reference to a worksheet that does not exist has no
    /// owner here, so it is never recalculated and its `#REF!` value stands.
    pub fn recalc_cascade_typed(
        &self,
        worksheets: &mut [Worksheet],
        index: usize,
        roots: &[CellKey],
        max_iterations: usize,
    ) -> WorkbookRecalcOutcome {
        let mut outcome = WorkbookRecalcOutcome::default();
        let Some(owner) = worksheets.get(index).map(|ws| sheet_key(ws, index)) else {
            return outcome;
        };
        let roots = scoped_roots(&owner, roots);
        let order = collect_dependents(&roots, &self.dependents);
        let cyclic: HashSet<WorkbookCell> = self.cycles.iter().cloned().collect();

        for cell in order {
            if cyclic.contains(&cell) {
                // Deterministic and explicit: a cycle is never re-evaluated
                // and never counted as a successful recalculation (#3202).
                outcome.skipped_cycles.push(cell);
                continue;
            }
            let Some(sheet) = sheet_index(worksheets, &cell.0) else {
                // The owner worksheet disappeared between build and cascade;
                // keep its cached value instead of guessing a target.
                continue;
            };
            let key_str = key_to_string((cell.1, cell.2));
            let Some(formula) = worksheets
                .get(sheet)
                .and_then(|ws| ws.data.get(&key_str))
                .and_then(|ws_cell| ws_cell.formula.clone())
            else {
                continue;
            };
            // The cap counts evaluated formulas; the rest keep their previous
            // value and are reported to the caller. Tested before evaluating
            // (and before cloning) so a huge fan-out stays cheap.
            if outcome.evaluated >= max_iterations {
                outcome.hit_cap = true;
                outcome.skipped_by_cap.push(cell);
                continue;
            }
            let result = crate::engine::evaluate_typed_in(&formula, worksheets, sheet);
            let display = result.display();
            if let Some(target) = worksheets
                .get_mut(sheet)
                .and_then(|ws| ws.data.get_mut(&key_str))
            {
                if target.value.as_deref() != Some(display.as_str()) {
                    target.value = Some(display);
                }
                target.typed = Some(result);
            }
            outcome.evaluated += 1;
        }

        if outcome.hit_cap {
            log::warn!(
                "workbook recalculation stopped after {max_iterations} cells; {} dependents \
                 keep their previous values (raise {})",
                outcome.skipped_by_cap.len(),
                crate::limits::MAX_RECALC_CELLS_ENV
            );
        }
        outcome.skipped_by_cap.sort();
        outcome.skipped_cycles.sort();
        outcome
    }

    fn recompute_cycles(&mut self) {
        self.cycles = find_cycles_in(&self.dependents);
    }
}

/// Every cell a formula reads, addressed in workbook scope: local references
/// stay on the formula's own worksheet, `Sheet!A1` references point at the
/// worksheet they name.
fn workbook_refs(formula: &str, owner: &str) -> HashSet<WorkbookCell> {
    let mut refs: HashSet<WorkbookCell> = HashSet::new();
    for (row, col) in extract_referenced_cells(formula) {
        refs.insert((owner.to_string(), row, col));
    }
    for (sheet, (row, col)) in extract_cross_sheet_cells(formula) {
        refs.insert((sheet.to_ascii_lowercase(), row, col));
    }
    refs
}

/// Graph key for a worksheet: its lowercased name, or a stable placeholder for
/// an unnamed sheet (which no `sheet!cell` reference can target).
fn sheet_key(worksheet: &Worksheet, index: usize) -> String {
    if worksheet.name.is_empty() {
        format!("#{index}")
    } else {
        worksheet.name.to_ascii_lowercase()
    }
}

/// Addresses `roots` in workbook scope, all on the worksheet `owner`.
fn scoped_roots(owner: &str, roots: &[CellKey]) -> Vec<WorkbookCell> {
    roots
        .iter()
        .map(|&(row, col)| (owner.to_string(), row, col))
        .collect()
}

/// Index of the worksheet a [`WorkbookCell`] key belongs to.
fn sheet_index(worksheets: &[Worksheet], key: &str) -> Option<usize> {
    if let Some(rest) = key.strip_prefix('#') {
        if let Ok(index) = rest.parse::<usize>() {
            match worksheets.get(index) {
                Some(worksheet) if worksheet.name.is_empty() => return Some(index),
                _ => {}
            }
        }
    }
    worksheets
        .iter()
        .position(|worksheet| worksheet.name.eq_ignore_ascii_case(key))
}

#[cfg(test)]
#[path = "workbook_tests.rs"]
mod tests;
