//! Shared-formula group reconciliation for the preserve path (#4253).
//!
//! Shared formula groups are resolved inside each worksheet before any cell is
//! patched. Untouched groups stay byte-identical. When a member changes, the
//! group's surviving cells are materialized as ordinary formulas with the
//! correct translated expressions (and the edited cell carries its new desired
//! state), so no orphaned `si`, missing master or overlapping range survives.

use std::collections::HashMap;

use crate::types::Worksheet;

use super::xlsx_cell_cache::{formula_cache_from_cell, FormulaCache};
use super::xlsx_cell_scan::ScannedSheet;
use super::xlsx_formula::translate_formula;

pub(crate) enum SharedRewrite {
    Formula { body: String, cache: Option<FormulaCache>, changed: bool },
    Normal,
}

#[derive(Clone)]
struct Master {
    formula: String,
    row: u32,
    col: u32,
}

/// Expected translated formula for every shared-formula member, including
/// expressionless followers. Untouched groups compare against this so they
/// remain byte-identical instead of being materialized accidentally.
pub(crate) fn shared_derived_formulas(scan: &ScannedSheet) -> HashMap<String, String> {
    let (masters, members, _) = collect_groups(scan);
    let mut derived = HashMap::new();
    for (si, indexes) in members {
        let Some(master) = masters.get(&si) else {
            continue;
        };
        for index in indexes {
            let cell = &scan.cells[index];
            let formula = translate_formula(
                &master.formula,
                i64::from(cell.row) - i64::from(master.row),
                i64::from(cell.col) - i64::from(master.col),
            );
            derived.insert(cell.reference.clone(), formula);
        }
    }
    derived
}

fn collect_groups(
    scan: &ScannedSheet,
) -> (
    HashMap<String, Master>,
    HashMap<String, Vec<usize>>,
    HashMap<String, usize>,
) {
    let mut masters: HashMap<String, Master> = HashMap::new();
    let mut members: HashMap<String, Vec<usize>> = HashMap::new();
    let mut master_index: HashMap<String, usize> = HashMap::new();
    for (index, cell) in scan.cells.iter().enumerate() {
        let Some(formula) = &cell.formula else {
            continue;
        };
        if formula.formula_type.as_deref() != Some("shared") {
            continue;
        }
        let Some(si) = formula.si.as_ref() else {
            continue;
        };
        if si.is_empty() {
            continue;
        }
        members.entry(si.clone()).or_default().push(index);
        if !formula.text.trim().is_empty() {
            masters.entry(si.clone()).or_insert_with(|| Master {
                formula: formula.text.clone(),
                row: cell.row,
                col: cell.col,
            });
            master_index.entry(si.clone()).or_insert(index);
        }
    }
    (masters, members, master_index)
}

pub(crate) fn shared_rewrites(
    scan: &ScannedSheet,
    worksheet: &Worksheet,
) -> HashMap<String, SharedRewrite> {
    let (masters, members, master_index) = collect_groups(scan);
    let mut rewrites = HashMap::new();
    for (si, indexes) in members {
        let Some(master) = masters.get(&si) else {
            continue;
        };
        let master_cell = master_index.get(&si).copied();
        let affected = indexes.iter().any(|&index| {
            let cell = &scan.cells[index];
            let expected = if Some(index) == master_cell {
                master.formula.clone()
            } else {
                translate_formula(
                    &master.formula,
                    i64::from(cell.row) - i64::from(master.row),
                    i64::from(cell.col) - i64::from(master.col),
                )
            };
            member_changed(worksheet, cell, &expected)
        });
        if !affected {
            continue;
        }
        for &index in &indexes {
            let cell = &scan.cells[index];
            let old_formula = if Some(index) == master_cell {
                master.formula.clone()
            } else {
                translate_formula(
                    &master.formula,
                    i64::from(cell.row) - i64::from(master.row),
                    i64::from(cell.col) - i64::from(master.col),
                )
            };
            let key = format!("{},{}", cell.row, cell.col);
            match worksheet.data.get(&key) {
                Some(model) => match model.formula.as_deref() {
                    Some(formula) => {
                        let body = formula.strip_prefix('=').unwrap_or(formula);
                        if body.trim() == old_formula.trim() {
                            rewrites.insert(
                                cell.reference.clone(),
                                SharedRewrite::Formula {
                                    body: old_formula,
                                    cache: formula_cache_from_cell(model),
                                    changed: false,
                                },
                            );
                        } else {
                            rewrites.insert(
                                cell.reference.clone(),
                                SharedRewrite::Formula {
                                    body: body.trim().to_string(),
                                    cache: None,
                                    changed: true,
                                },
                            );
                        }
                    }
                    None => {
                        rewrites.insert(cell.reference.clone(), SharedRewrite::Normal);
                    }
                },
                None => {
                    rewrites.insert(
                        cell.reference.clone(),
                        SharedRewrite::Formula {
                            body: old_formula,
                            cache: None,
                            changed: false,
                        },
                    );
                }
            }
        }
    }
    rewrites
}

fn member_changed(
    worksheet: &Worksheet,
    cell: &super::xlsx_cell_scan::ScannedCell,
    expected: &str,
) -> bool {
    let key = format!("{},{}", cell.row, cell.col);
    let Some(model) = worksheet.data.get(&key) else {
        return false;
    };
    match model.formula.as_deref() {
        Some(formula) => {
            let body = formula.strip_prefix('=').unwrap_or(formula);
            body.trim() != expected.trim()
        }
        None => true,
    }
}
