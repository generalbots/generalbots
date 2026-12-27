//! Server-side execution of a planned row sort (#4835).
//!
//! The plan is pure Rust (`botsheet_core::sort_plan`) and shared with WASM.
//! This module turns the plan into one staged mutation: protected targets are
//! refused first, recalculation is priced against the dependency graph, the
//! permutation and formula edits are applied, the cached worksheet/workbook
//! graphs are refreshed and affected formulas recalculated before the whole
//! sort is committed as one atomic undoable change.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use axum::{http::StatusCode, Json};
use botsheet_core::engine::CellValue;
use botsheet_core::limits::max_recalc_cells;
use botsheet_core::sessions::SheetSession;
use botsheet_core::sort_plan::{
    plan_row_sort, FormulaCell, SortMode, SortPlanRequest, SortRefusal, SortRowInput,
};
use botsheet_core::types::{CellData, SortRequest, Spreadsheet};

use crate::collaboration::{commit_sort_changes, CellKey};
use crate::handlers::cascade::{preflight_recalc_workbook, recalc_after_edit};

type HttpError = (StatusCode, Json<serde_json::Value>);

/// Mirrors the shared planner's row bound (`sort_plan::MAX_SORT_ROWS`).
const MAX_SORT_ROWS: u32 = 1_048_576;

fn sort_error(status: StatusCode, code: &str, message: String) -> HttpError {
    (
        status,
        Json(serde_json::json!({ "error": message, "code": code })),
    )
}

fn cell_key(row: u32, col: u32) -> String {
    format!("{row},{col}")
}

fn parse_cell_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

fn cell_raw(cell: Option<&CellData>) -> Option<String> {
    match cell {
        Some(cell) => match cell.formula.as_deref() {
            Some(formula) => Some(formula.to_string()),
            None => cell.value.clone(),
        },
        None => None,
    }
}

fn default_cell() -> CellData {
    CellData {
        value: None,
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn worksheet_index(sheet: &Spreadsheet, name: &str) -> Option<usize> {
    sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name.eq_ignore_ascii_case(name))
}

/// Applies a validated sort request to an already-locked workbook.
pub(super) async fn apply_sort_request(
    session: &Arc<SheetSession>,
    sheet: &mut Spreadsheet,
    user_id: &str,
    req: &SortRequest,
) -> Result<(), HttpError> {
    // Validate the rectangle before materializing rows/formulas so a hostile
    // or reversed request cannot turn into an unbounded allocation.
    if req.start_row > req.end_row || req.start_col > req.end_col {
        return Err(sort_error(
            StatusCode::BAD_REQUEST,
            "invalid-range",
            "Sort range has reversed bounds".to_string(),
        ));
    }
    if req.sort_col < req.start_col || req.sort_col > req.end_col {
        return Err(sort_error(
            StatusCode::BAD_REQUEST,
            "sort-column-outside-range",
            "Sort column is outside the selected range".to_string(),
        ));
    }
    if req.end_row - req.start_row >= MAX_SORT_ROWS {
        return Err(sort_error(
            StatusCode::BAD_REQUEST,
            "invalid-range",
            "Sort range is too large".to_string(),
        ));
    }
    let index = req.worksheet_index;
    let sheet_name = sheet
        .worksheets
        .get(index)
        .map(|worksheet| worksheet.name.clone())
        .ok_or_else(|| {
            sort_error(
                StatusCode::BAD_REQUEST,
                "invalid-range",
                "Invalid worksheet index".to_string(),
            )
        })?;

    let mut rows: Vec<SortRowInput> = Vec::new();
    for row in req.start_row..=req.end_row {
        let cell = sheet.worksheets[index]
            .data
            .get(&cell_key(row, req.sort_col));
        let text = cell.and_then(|cell| cell.value.clone()).unwrap_or_default();
        let typed_number = match cell.and_then(|cell| cell.typed.as_ref()) {
            Some(CellValue::Number(number)) if number.is_finite() => Some(*number),
            _ => None,
        };
        rows.push(SortRowInput {
            row,
            typed_number,
            text,
        });
    }

    let mut formulas: Vec<FormulaCell> = Vec::new();
    for worksheet in &sheet.worksheets {
        for (key, cell) in &worksheet.data {
            let Some((row, col)) = parse_cell_key(key) else {
                continue;
            };
            let Some(formula) = cell.formula.as_deref() else {
                continue;
            };
            formulas.push(FormulaCell {
                sheet: worksheet.name.clone(),
                row,
                col,
                formula: formula.to_string(),
            });
        }
    }

    let request = SortPlanRequest {
        sheet_id: req.sheet_id.clone(),
        sheet_name,
        start_row: req.start_row,
        start_col: req.start_col,
        end_row: req.end_row,
        end_col: req.end_col,
        sort_col: req.sort_col,
        ascending: req.ascending,
        mode: if req.follow_references {
            SortMode::FollowRecords
        } else {
            SortMode::Address
        },
        rows,
        formulas,
    };
    let plan = plan_row_sort(&request)
        .map_err(|refusal| refusal_http(&refusal))?;

    // Collect every target cell before mutation: the sorted rectangle plus the
    // external formula cells the follow mode rewrites.
    let mut target_cells: BTreeSet<(usize, u32, u32)> = BTreeSet::new();
    for row in req.start_row..=req.end_row {
        for col in req.start_col..=req.end_col {
            target_cells.insert((index, row, col));
        }
    }
    let mut edit_lookup: HashMap<(usize, u32, u32), String> = HashMap::new();
    for edit in &plan.edits {
        let Some(sheet_index) = worksheet_index(sheet, &edit.sheet) else {
            continue;
        };
        let key = (sheet_index, edit.row, edit.col);
        target_cells.insert(key);
        edit_lookup.insert(key, edit.formula.clone());
    }

    for (sheet_index, row, col) in &target_cells {
        crate::handlers::write_validation::check_protection_and_policy(
            sheet,
            user_id,
            *sheet_index,
            *row,
            *col,
        )?;
    }

    let mut roots_by_sheet: HashMap<usize, Vec<(u32, u32)>> = HashMap::new();
    for (sheet_index, row, col) in &target_cells {
        roots_by_sheet
            .entry(*sheet_index)
            .or_default()
            .push((*row, *col));
    }
    let sorted_roots = roots_by_sheet.get(&index).cloned().unwrap_or_default();
    {
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet
                .worksheets
                .iter()
                .map(botsheet_core::dependency_graph::DepGraph::build)
                .collect();
        }
        let workbook = session.lock_workbook_graph(&sheet.worksheets);
        preflight_recalc_workbook(
            &sheet.worksheets,
            workbook.as_ref(),
            index,
            &sorted_roots,
        )?;
    }

    let before_raw: HashMap<(usize, u32, u32), Option<String>> = target_cells
        .iter()
        .map(|&(sheet_index, row, col)| {
            let raw = sheet
                .worksheets
                .get(sheet_index)
                .and_then(|worksheet| worksheet.data.get(&cell_key(row, col)))
                .and_then(|cell| cell_raw(Some(cell)));
            ((sheet_index, row, col), raw)
        })
        .collect();

    // Snapshot the selected rows before overwriting the rectangle.
    let mut source_rows: Vec<(u32, Vec<Option<CellData>>)> = Vec::new();
    for row in req.start_row..=req.end_row {
        let mut cells = Vec::new();
        for col in req.start_col..=req.end_col {
            cells.push(
                sheet.worksheets[index]
                    .data
                    .get(&cell_key(row, col))
                    .cloned(),
            );
        }
        source_rows.push((row, cells));
    }
    // Apply moved-formula translations to the staged source cells so they
    // travel with their record and never get rewritten a second time.
    for (source_row, cells) in &mut source_rows {
        for (offset, cell_slot) in cells.iter_mut().enumerate() {
            let Some(cell) = cell_slot.as_mut() else {
                continue;
            };
            let col = req.start_col + offset as u32;
            if let Some(formula) = edit_lookup.get(&(index, *source_row, col)) {
                cell.formula = Some(formula.clone());
                cell.value = None;
                cell.typed = None;
            }
        }
    }
    let plan_by_source: HashMap<u32, u32> = plan
        .permutation
        .iter()
        .map(|row| (row.source_row, row.dest_row))
        .collect();
    {
        let worksheet = &mut sheet.worksheets[index];
        for (source_row, cells) in &source_rows {
            let dest_row = *plan_by_source.get(source_row).unwrap_or(source_row);
            for (offset, cell) in cells.iter().enumerate() {
                let col = req.start_col + offset as u32;
                let key = cell_key(dest_row, col);
                match cell {
                    Some(cell) => {
                        worksheet.data.insert(key, cell.clone());
                    }
                    None => {
                        worksheet.data.remove(&key);
                    }
                }
            }
        }
    }

    // Apply external formula edits after the permutation; cells inside the
    // rectangle were already updated on their staged source cell above.
    for edit in &plan.edits {
        let Some(sheet_index) = worksheet_index(sheet, &edit.sheet) else {
            continue;
        };
        let inside_rectangle = sheet_index == index
            && edit.row >= req.start_row
            && edit.row <= req.end_row
            && edit.col >= req.start_col
            && edit.col <= req.end_col;
        if inside_rectangle {
            continue;
        }
        let key = cell_key(edit.row, edit.col);
        if let Some(worksheet) = sheet.worksheets.get_mut(sheet_index) {
            let cell = worksheet.data.entry(key).or_insert_with(default_cell);
            cell.formula = Some(edit.formula.clone());
            cell.value = None;
            cell.typed = None;
        }
    }

    {
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet
                .worksheets
                .iter()
                .map(botsheet_core::dependency_graph::DepGraph::build)
                .collect();
        }
        let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
        let mut indexes: Vec<usize> = roots_by_sheet.keys().copied().collect();
        indexes.sort_unstable();
        for sheet_index in indexes {
            let Some(roots) = roots_by_sheet.get(&sheet_index) else {
                continue;
            };
            recalc_after_edit(
                &mut sheet.worksheets,
                &mut graphs,
                sheet_index,
                roots,
                max_recalc_cells(),
                workbook.as_mut(),
            );
        }
    }

    let mut changes: Vec<(CellKey, Option<String>, Option<String>)> = Vec::new();
    for (sheet_index, row, col) in &target_cells {
        let before = before_raw
            .get(&(*sheet_index, *row, *col))
            .cloned()
            .flatten();
        let after = sheet
            .worksheets
            .get(*sheet_index)
            .and_then(|worksheet| worksheet.data.get(&cell_key(*row, *col)))
            .and_then(|cell| cell_raw(Some(cell)));
        if before != after {
            changes.push((
                CellKey::new(*sheet_index, *row, *col),
                before,
                after,
            ));
        }
    }
    commit_sort_changes(session, &req.sheet_id, user_id, &changes).await;
    Ok(())
}

fn refusal_http(refusal: &SortRefusal) -> HttpError {
    sort_error(StatusCode::BAD_REQUEST, refusal.code(), refusal.detail())
}
