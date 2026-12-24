//! Derived-reference closure policy for the xlsx preserve path (#4691).
//!
//! Defined names, structured table references and dynamic spill/array
//! formulas are classified in the changed-cell closure. Resolvable ranges add
//! dependency edges; any reached derived construct that cannot be recalculated
//! or verified offline refuses preservation instead of writing a stale cache.

use std::collections::{HashMap, HashSet, VecDeque};

use botsheet_core::dependency_graph::{extract_cross_sheet_cells, extract_referenced_cells};
use botsheet_core::types::{ArrayFormula, Worksheet};

use super::xlsx_calc_guard::{
    a1, has_external_workbook_ref, label, parse_key, sheet_key, workbook_cycles, CellId,
    ChangedCells,
};
use super::xlsx_derived_arrays::RawArrayRange;
use super::xlsx_derived_refs::{DerivedContext, NameResolution, RangeBox, TableResolution};
use super::xlsx_derived_classify::classify_formula;

/// Extended closure policy that also classifies defined names, structured
/// table references and dynamic spill/array formulas (#4691). Derived ranges
/// become dependency edges; any derived construct reached by the closure is
/// refused when it cannot be traced or recalculated safely offline.
pub(crate) fn refusal_for_changed_cells_with(
    worksheets: &[Worksheet],
    changed: &ChangedCells,
    context: &DerivedContext,
    raw_arrays: &[RawArrayRange],
) -> Option<String> {
    if changed.is_empty() {
        return None;
    }
    let keys: Vec<String> = worksheets
        .iter()
        .enumerate()
        .map(|(index, worksheet)| sheet_key(worksheet, index))
        .collect();
    let known: HashSet<&str> = keys.iter().map(String::as_str).collect();

    let mut dependents: HashMap<CellId, Vec<CellId>> = HashMap::new();
    let mut derived_edges: Vec<(RangeBox, CellId)> = Vec::new();
    let mut formulas: HashMap<CellId, String> = HashMap::new();
    for (index, worksheet) in worksheets.iter().enumerate() {
        let owner = &keys[index];
        for (key, cell) in &worksheet.data {
            let Some(formula) = cell.formula.as_deref() else {
                continue;
            };
            let Some((row, col)) = parse_key(key) else {
                continue;
            };
            let id = (owner.clone(), row, col);
            formulas.insert(id.clone(), formula.to_string());
            let refs = classify_formula(formula);
            for name_ref in &refs.names {
                if let NameResolution::Range(range) =
                    context.resolve_name(name_ref, index, owner)
                {
                    derived_edges.push((range, id.clone()));
                }
            }
            for table_ref in &refs.tables {
                if let TableResolution::Range(range) = context.resolve_table(
                    table_ref.as_deref(),
                    owner,
                    row,
                    col,
                ) {
                    derived_edges.push((range, id.clone()));
                }
            }
            let mut refs: HashSet<CellId> = extract_referenced_cells(formula)
                .into_iter()
                .map(|(r, c)| (owner.clone(), r, c))
                .collect();
            for (sheet, (r, c)) in extract_cross_sheet_cells(formula) {
                refs.insert((sheet.to_ascii_lowercase(), r, c));
            }
            for reference in refs {
                dependents.entry(reference).or_default().push(id.clone());
            }
        }
    }

    let mut roots: Vec<CellId> = Vec::new();
    for (name, row, col) in changed {
        let key = name.to_ascii_lowercase();
        if keys.iter().any(|candidate| *candidate == key) {
            roots.push((key, *row, *col));
        }
    }

    let cycles = workbook_cycles(&dependents);
    let mut visited: HashSet<CellId> = HashSet::new();
    let mut queue: VecDeque<CellId> = VecDeque::new();
    for root in &roots {
        visited.insert(root.clone());
        queue.push_back(root.clone());
    }
    let mut reachable: Vec<CellId> = Vec::new();
    while let Some(cell) = queue.pop_front() {
        if let Some(next) = dependents.get(&cell) {
            for dependent in next {
                if visited.insert(dependent.clone()) {
                    reachable.push(dependent.clone());
                    queue.push_back(dependent.clone());
                }
            }
        }
        for (range, reader) in &derived_edges {
            if range.contains(&cell.0, cell.1, cell.2) && visited.insert(reader.clone()) {
                reachable.push(reader.clone());
                queue.push_back(reader.clone());
            }
        }
    }

    for root in &roots {
        if let Some(reason) = array_root_refusal(worksheets, raw_arrays, root) {
            return Some(reason);
        }
    }

    for cell in roots.iter().chain(reachable.iter()) {
        if cycles.contains(cell) {
            return Some(format!(
                "cell {}{}! refusing to preserve a cache whose dependency closure reaches a cycle",
                label(&cell.0),
                a1(cell.1, cell.2)
            ));
        }
        if let Some(formula) = formulas.get(cell) {
            if has_external_workbook_ref(formula) {
                return Some(format!(
                    "cell {}{}! references an external workbook that cannot be verified offline",
                    label(&cell.0),
                    a1(cell.1, cell.2)
                ));
            }
            for (sheet, _) in extract_cross_sheet_cells(formula) {
                let lowered = sheet.to_ascii_lowercase();
                if !known.contains(lowered.as_str()) && !has_external_workbook_ref(formula) {
                    return Some(format!(
                        "cell {}{}! references missing worksheet '{sheet}', so its cached value cannot be verified",
                        label(&cell.0),
                        a1(cell.1, cell.2)
                    ));
                }
            }
            if let Some(reason) = derived_formula_refusal(cell, formula, worksheets, context) {
                return Some(reason);
            }
            let is_root = roots.iter().any(|root| root == cell);
            if let Some(reason) = array_member_refusal(cell, worksheets, raw_arrays, is_root) {
                return Some(reason);
            }
        }
    }
    None
}

fn derived_formula_refusal(
    cell: &CellId,
    formula: &str,
    worksheets: &[Worksheet],
    context: &DerivedContext,
) -> Option<String> {
    let refs = classify_formula(formula);
    let location = format!(
        "cell {}{}!",
        label(&cell.0),
        a1(cell.1, cell.2)
    );
    let owner_index = context.sheet_index(&cell.0).or_else(|| {
        worksheets
            .iter()
            .enumerate()
            .find(|(index, worksheet)| sheet_key(*worksheet, *index) == cell.0)
            .map(|(index, _)| index)
    })?;
    if let Some(name_ref) = refs.names.first() {
        let shown = match &name_ref.sheet {
            Some(sheet) => format!("{sheet}!{}", name_ref.name),
            None => name_ref.name.clone(),
        };
        let detail = match context.resolve_name(name_ref, owner_index, &cell.0) {
            NameResolution::Unknown => "is not defined in the workbook",
            NameResolution::Untraceable => "has a definition that cannot be traced offline",
            NameResolution::Range(_) | NameResolution::Constant => {
                "cannot be recalculated by the local formula engine"
            }
        };
        return Some(format!(
            "{location} references defined name '{shown}', which {detail}; refusing to preserve a stale cache"
        ));
    }
    if let Some(table_ref) = refs.tables.first() {
        let target = table_ref
            .as_deref()
            .map(|name| format!("'{name}' "))
            .unwrap_or_default();
        let detail = match context.resolve_table(
            table_ref.as_deref(),
            &cell.0,
            cell.1,
            cell.2,
        ) {
            TableResolution::Range(_) => {
                "uses a structured table reference that the local formula engine cannot recalculate"
            }
            TableResolution::Untraceable => {
                "uses a structured table reference whose table range cannot be traced offline"
            }
        };
        return Some(format!(
            "{location} {target}{detail}; refusing to preserve a stale cache"
        ));
    }
    if let Some(function) = &refs.dynamic_function {
        return Some(format!(
            "{location} uses dynamic array function {function}, whose spill range cannot be verified offline; refusing to preserve a stale cache"
        ));
    }
    if refs.spill_operator {
        return Some(format!(
            "{location} uses the spill range operator '#', whose derived range cannot be verified offline; refusing to preserve a stale cache"
        ));
    }
    None
}

fn array_range_for(owner: &str, array: &ArrayFormula) -> RangeBox {
    RangeBox {
        sheet_key: owner.to_string(),
        min_row: array.start_row.min(array.end_row),
        max_row: array.start_row.max(array.end_row),
        min_col: array.start_col.min(array.end_col),
        max_col: array.start_col.max(array.end_col),
    }
}

fn array_root_refusal(
    worksheets: &[Worksheet],
    raw_arrays: &[RawArrayRange],
    root: &CellId,
) -> Option<String> {
    let location = format!("cell {}{}!", label(&root.0), a1(root.1, root.2));
    for array in raw_arrays {
        if !array.range.contains(&root.0, root.1, root.2) {
            continue;
        }
        let anchor = root.1 == array.anchor_row && root.2 == array.anchor_col;
        if array.dynamic {
            return Some(format!(
                "{location} lies inside dynamic spill or array range {}, which cannot be verified offline; refusing to preserve a stale cache",
                array.range.label()
            ));
        }
        if !anchor {
            return Some(format!(
                "{location} is a follower of array or spill range {}; a member cannot be rewritten individually without a group plan",
                array.range.label()
            ));
        }
    }
    for (index, worksheet) in worksheets.iter().enumerate() {
        let owner = sheet_key(worksheet, index);
        for array in worksheet.array_formulas.iter().flatten() {
            let range = array_range_for(&owner, array);
            if !range.contains(&root.0, root.1, root.2) {
                continue;
            }
            let dynamic = array.is_dynamic || classify_formula(&array.formula).is_dynamic();
            let anchor = root.1 == array.start_row && root.2 == array.start_col;
            if dynamic {
                return Some(format!(
                    "{location} lies inside dynamic spill or array formula range {}, which cannot be verified offline; refusing to preserve a stale cache",
                    range.label()
                ));
            }
            if !anchor {
                return Some(format!(
                    "{location} is a follower of array or spill range {}; a member cannot be rewritten individually without a group plan",
                    range.label()
                ));
            }
            return Some(format!(
                "{location} is an anchor of array formula range {}, which cannot be rewritten safely in preserve mode",
                range.label()
            ));
        }
    }
    None
}

fn array_member_refusal(
    cell: &CellId,
    worksheets: &[Worksheet],
    raw_arrays: &[RawArrayRange],
    is_root: bool,
) -> Option<String> {
    let location = format!("cell {}{}!", label(&cell.0), a1(cell.1, cell.2));
    for array in raw_arrays {
        if !array.range.contains(&cell.0, cell.1, cell.2) {
            continue;
        }
        let anchor = cell.1 == array.anchor_row && cell.2 == array.anchor_col;
        if array.dynamic || !anchor || !is_root {
            return Some(format!(
                "{location} belongs to dynamic or array formula range {}, which cannot be verified offline; refusing to preserve a stale cache",
                array.range.label()
            ));
        }
    }
    for (index, worksheet) in worksheets.iter().enumerate() {
        let owner = sheet_key(worksheet, index);
        for array in worksheet.array_formulas.iter().flatten() {
            let range = array_range_for(&owner, array);
            if range.contains(&cell.0, cell.1, cell.2) {
                return Some(format!(
                    "{location} belongs to array formula range {}, which cannot be verified offline; refusing to preserve a stale cache",
                    range.label()
                ));
            }
        }
    }
    None
}
