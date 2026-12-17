//! Shared-formula group reconciliation for the preserve path (#4253).
//!
//! Shared formula groups are resolved inside each worksheet before any cell is
//! patched. Untouched groups stay byte-identical. When a member changes, the
//! group's surviving cells are materialized as ordinary formulas with the
//! correct translated expressions (and the edited cell carries its new desired
//! state), so no orphaned `si`, missing master or overlapping range survives.
//! Array and data-table formulas are distinct structures and are never treated
//! as shared groups.

use std::collections::{HashMap, HashSet};

use crate::types::Worksheet;

use super::xlsx_cell_cache::{formula_cache_from_cell, formula_cache_from_source, FormulaCache};
use super::xlsx_cell_emit::parse_cell_key;
use super::xlsx_cell_scan::{parse_reference, ScannedCell, ScannedSheet};
use super::xlsx_formula::{formulas_equivalent, translate_formula};

pub(crate) enum SharedRewrite {
    Formula {
        body: String,
        cache: Option<FormulaCache>,
        changed: bool,
    },
    Normal,
}

#[derive(Clone, Copy)]
struct CellRange {
    min_row: u32,
    max_row: u32,
    min_col: u32,
    max_col: u32,
}

impl CellRange {
    fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let (start, end) = trimmed.split_once(':').unwrap_or((trimmed, trimmed));
        let clean = |part: &str| part.chars().filter(|ch| *ch != '$').collect::<String>();
        let (row_a, col_a) = parse_reference(&clean(start))?;
        let (row_b, col_b) = parse_reference(&clean(end))?;
        Some(Self {
            min_row: row_a.min(row_b),
            max_row: row_a.max(row_b),
            min_col: col_a.min(col_b),
            max_col: col_a.max(col_b),
        })
    }

    fn contains(self, row: u32, col: u32) -> bool {
        row >= self.min_row
            && row <= self.max_row
            && col >= self.min_col
            && col <= self.max_col
    }
}

#[derive(Clone)]
struct Master {
    formula: String,
    row: u32,
    col: u32,
    range: Option<CellRange>,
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
        if !formula
            .formula_type
            .as_deref()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("shared"))
        {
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
            let range = formula.shared_ref.as_deref().and_then(CellRange::parse);
            masters.entry(si.clone()).or_insert_with(|| Master {
                formula: formula.text.clone(),
                row: cell.row,
                col: cell.col,
                range,
            });
            master_index.entry(si.clone()).or_insert(index);
        }
    }
    for (si, master) in masters.iter_mut() {
        if master.range.is_some() {
            continue;
        }
        if let Some(indexes) = members.get(si) {
            let bounds = indexes.iter().fold(None::<CellRange>, |current, &index| {
                let cell = &scan.cells[index];
                Some(match current {
                    None => CellRange {
                        min_row: cell.row,
                        max_row: cell.row,
                        min_col: cell.col,
                        max_col: cell.col,
                    },
                    Some(range) => CellRange {
                        min_row: range.min_row.min(cell.row),
                        max_row: range.max_row.max(cell.row),
                        min_col: range.min_col.min(cell.col),
                        max_col: range.max_col.max(cell.col),
                    },
                })
            });
            master.range = bounds;
        }
    }
    (masters, members, master_index)
}

pub(crate) fn shared_rewrites(
    scan: &ScannedSheet,
    worksheet: &Worksheet,
    source_xml: &str,
) -> HashMap<String, SharedRewrite> {
    let (masters, members, master_index) = collect_groups(scan);
    let mut rewrites = HashMap::new();
    let mut forced: HashSet<String> = HashSet::new();
    let scan_coords: HashSet<(u32, u32)> =
        scan.cells.iter().map(|cell| (cell.row, cell.col)).collect();
    let new_cells: Vec<(u32, u32)> = worksheet
        .data
        .keys()
        .filter_map(|key| parse_cell_key(key).ok())
        .filter(|coord| !scan_coords.contains(coord))
        .collect();
    if !new_cells.is_empty() {
        for (si, master) in &masters {
            if master
                .range
                .is_some_and(|range| new_cells.iter().any(|&(row, col)| range.contains(row, col)))
            {
                forced.insert(si.clone());
            }
        }
    }
    for (si, indexes) in &members {
        let Some(master) = masters.get(si) else {
            continue;
        };
        let master_cell = master_index.get(si).copied();
        let affected = forced.contains(si)
            || indexes.iter().any(|&index| {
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
        for &index in indexes {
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
            let rewrite = match worksheet.data.get(&key) {
                Some(model) => match model.formula.as_deref() {
                    Some(formula) => {
                        let body = formula.strip_prefix('=').unwrap_or(formula);
                        if formulas_equivalent(body, &old_formula) {
                            SharedRewrite::Formula {
                                body: old_formula,
                                cache: formula_cache_from_cell(model),
                                changed: false,
                            }
                        } else {
                            SharedRewrite::Formula {
                                body: body.trim().to_string(),
                                cache: None,
                                changed: true,
                            }
                        }
                    }
                    None => SharedRewrite::Normal,
                },
                None => SharedRewrite::Formula {
                    body: old_formula,
                    cache: source_xml
                        .get(cell.start..cell.end)
                        .and_then(formula_cache_from_source),
                    changed: false,
                },
            };
            rewrites.insert(cell.reference.clone(), rewrite);
        }
    }
    rewrites
}

fn member_changed(
    worksheet: &Worksheet,
    cell: &ScannedCell,
    expected: &str,
) -> bool {
    let key = format!("{},{}", cell.row, cell.col);
    let Some(model) = worksheet.data.get(&key) else {
        return false;
    };
    match model.formula.as_deref() {
        Some(formula) => {
            let body = formula.strip_prefix('=').unwrap_or(formula);
            !formulas_equivalent(body, expected)
        }
        None => true,
    }
}
