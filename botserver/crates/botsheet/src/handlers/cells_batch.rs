//! Atomic multi-cell batch writes (#4840).
//!
//! Scenario Apply commits every changing cell in one request, one validation
//! pass, one sequence, one recalculation and one persistence write. A refused
//! or invalid cell rejects the whole batch before any cell, graph or session
//! state is mutated, so the workbook never holds half a scenario.

use crate::auth::{resolve_user_id, resolve_user_name, SheetError, SheetUser};
use crate::collaboration::{broadcast_sheet_change, commit_cell_batch, CellKey};
use crate::handlers::cascade::{
    preflight_recalc_with_graph, preflight_recalc_workbook, recalc_after_edit, CascadeOutcome,
};
use crate::handlers::cell_conflict::stale_write;
use crate::handlers::cell_ops::{MAX_COLS, MAX_ROWS};
use crate::handlers::create::internal;
use crate::handlers::write_validation;
use crate::state::SheetState;
use crate::types::{CellData, CellUpdateResponse};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botcore::shared::analytics::record_office_recalc_optional;
use botsheet_core::{dependency_graph::DepGraph, limits::max_recalc_cells};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

const MAX_BATCH_CELLS: usize = 500;

#[derive(Debug, Deserialize)]
pub struct BatchCellsRequest {
    #[serde(alias = "id", alias = "file_id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    pub cells: Vec<BatchCellUpdate>,
    /// Version cursor: the last op `seq` this browser applied (#3208/#4840).
    /// If any target cell moved past it the whole batch is refused as stale
    /// before anything is mutated.
    #[serde(default)]
    pub since: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct BatchCellUpdate {
    #[serde(default)]
    pub row: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
    #[serde(default, rename = "ref")]
    pub cell_ref: Option<String>,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub formula: Option<String>,
    #[serde(default)]
    pub text: Option<bool>,
}

fn bad_request(message: &str) -> SheetError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "success": false, "error": message })),
    )
}

fn coordinates(cell: &BatchCellUpdate) -> Result<(u32, u32), SheetError> {
    if let (Some(row), Some(col)) = (cell.row, cell.col) {
        return Ok((row, col));
    }
    if let Some(reference) = cell.cell_ref.as_deref() {
        if let Some(position) = botsheet_core::formulas::parse_cell_ref(reference) {
            return Ok(position);
        }
    }
    Err(bad_request(
        "Every cell needs row/col or a valid A1 reference.",
    ))
}

fn normalize_input(cell: &BatchCellUpdate) -> (String, Option<String>, bool) {
    if cell.text == Some(true) {
        return (cell.value.clone(), None, true);
    }
    if let Some(raw) = cell
        .formula
        .as_deref()
        .map(str::trim)
        .filter(|formula| !formula.is_empty())
    {
        let formula = if raw.starts_with('=') {
            raw.to_string()
        } else {
            format!("={raw}")
        };
        return (formula.clone(), Some(formula), false);
    }
    if let Some(literal) = cell.value.strip_prefix('\'') {
        return (literal.to_string(), None, true);
    }
    let formula = if cell.value.starts_with('=') {
        Some(cell.value.clone())
    } else {
        None
    };
    (cell.value.clone(), formula, false)
}

/// `POST /api/sheet/cells/batch` — write an explicit set of cells as one
/// workbook change. Each entry names `row`/`col` or an A1 `ref`; values follow
/// the same formula/text rules as `/api/sheet/cell`.
pub async fn handle_update_cells_batch(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<BatchCellsRequest>,
) -> Result<Json<CellUpdateResponse>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;
    if req.cells.is_empty() {
        return Err(bad_request("No cells to update."));
    }
    if req.cells.len() > MAX_BATCH_CELLS {
        return Err(bad_request(&format!(
            "Update at most {MAX_BATCH_CELLS} cells at once."
        )));
    }

    let mut seen: HashSet<(u32, u32)> = HashSet::with_capacity(req.cells.len());
    let mut planned: Vec<(u32, u32, String, Option<String>, bool)> =
        Vec::with_capacity(req.cells.len());
    for cell in &req.cells {
        let (row, col) = coordinates(cell)?;
        if row >= MAX_ROWS || col >= MAX_COLS {
            return Err(bad_request("Cell out of grid bounds."));
        }
        if !seen.insert((row, col)) {
            return Err(bad_request(
                "Each cell may appear only once in a batch.",
            ));
        }
        let (input, formula_text, force_text) = normalize_input(cell);
        planned.push((row, col, input, formula_text, force_text));
    }

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|error| {
            if crate::handlers::sheet_is_missing(&error) {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "success": false, "error": "Sheet not found" })),
                )
            } else {
                crate::handlers::sheet_load_error(error)
            }
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(error) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": error, "code": "sheet_read_only" })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index."));
    }
    for &(row, col, _, _, _) in &planned {
        write_validation::check_protection_and_policy(
            &sheet,
            &user_id,
            req.worksheet_index,
            row,
            col,
        )?;
    }

    let validation_inputs: Vec<(u32, u32, String, bool)> = planned
        .iter()
        .map(|(row, col, input, _, force_text)| (*row, *col, input.clone(), *force_text))
        .collect();
    let proposed = write_validation::propose_batch_values(
        &sheet.worksheets,
        req.worksheet_index,
        &validation_inputs,
    );
    let candidates: Vec<(u32, u32, botsheet_core::engine::CellValue)> = planned
        .iter()
        .zip(proposed.iter().cloned())
        .map(|((row, col, _, _, _), value)| (*row, *col, value))
        .collect();
    write_validation::check_cells(&sheet, req.worksheet_index, &candidates)
        .map_err(|refusal| write_validation::refusal_http(&refusal, &req.sheet_id))?;

    let roots: Vec<(u32, u32)> = planned.iter().map(|(row, col, _, _, _)| (*row, *col)).collect();
    let recalc_started = std::time::Instant::now();
    if sheet.worksheets.len() > 1 {
        let workbook = session.lock_workbook_graph(&sheet.worksheets);
        preflight_recalc_workbook(
            &sheet.worksheets,
            workbook.as_ref(),
            req.worksheet_index,
            &roots,
        )?;
    } else {
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
        }
        preflight_recalc_with_graph(
            &sheet.worksheets[req.worksheet_index],
            &graphs[req.worksheet_index],
            &roots,
        )?;
    }

    let batch_writes: Vec<(CellKey, Option<String>)> = planned
        .iter()
        .map(|(row, col, input, _, _)| {
            (
                CellKey::new(req.worksheet_index, *row, *col),
                Some(input.clone()),
            )
        })
        .collect();
    let seq = commit_cell_batch(
        &state,
        &session,
        &req.sheet_id,
        &user_id,
        &batch_writes,
        req.since,
    )
    .await
    .map_err(|stale| stale_write(&stale))?;

    let mut written = 0usize;
    {
        let worksheet = &mut sheet.worksheets[req.worksheet_index];
        for (index, (row, col, input, formula_text, force_text)) in planned.iter().enumerate() {
            let typed = proposed
                .get(index)
                .cloned()
                .unwrap_or(botsheet_core::engine::CellValue::Empty);
            let is_formula = formula_text.is_some() || (!*force_text && input.starts_with('='));
            let formula = if is_formula {
                Some(
                    formula_text
                        .clone()
                        .unwrap_or_else(|| input.clone()),
                )
            } else {
                None
            };
            let display = if *force_text {
                input.clone()
            } else if is_formula {
                typed.display()
            } else {
                input.clone()
            };
            let key = format!("{row},{col}");
            let cell = worksheet.data.entry(key).or_insert_with(|| CellData {
                value: None,
                typed: None,
                formula: None,
                style: None,
                format: None,
                note: None,
                locked: None,
                has_comment: None,
                array_formula_id: None,
            });
            cell.value = Some(display);
            cell.formula = formula;
            cell.typed = Some(typed);
            written += 1;
        }
    }

    let recalc_outcome = {
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
        }
        let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
        recalc_after_edit(
            &mut sheet.worksheets,
            &mut graphs,
            req.worksheet_index,
            &roots,
            max_recalc_cells(),
            workbook.as_mut(),
        )
    };
    let recalc_ms = recalc_started.elapsed().as_secs_f64() * 1000.0;
    sheet.updated_at = Utc::now();

    let message = Some(format!("{written} cells updated"));
    let response = match recalc_outcome {
        CascadeOutcome::Sheet(outcome) => {
            CellUpdateResponse::new(req.sheet_id.clone(), message, &outcome).with_seq(seq)
        }
        CascadeOutcome::Workbook(outcome) => {
            let edited_sheet = sheet
                .worksheets
                .get(req.worksheet_index)
                .map(|worksheet| worksheet.name.clone())
                .unwrap_or_default();
            CellUpdateResponse::new_workbook(
                req.sheet_id.clone(),
                message,
                &sheet.worksheets,
                &edited_sheet,
                &outcome,
            )
            .with_seq(seq)
        }
    };
    drop(sheet);

    let metrics = Arc::clone(&state.metrics_collector);
    tokio::spawn(async move {
        record_office_recalc_optional(Some(metrics.as_ref()), recalc_ms, "sheet").await;
    });

    session
        .persist_now(&state)
        .await
        .map_err(|error| internal(&error))?;
    for (index, (row, col, input, formula_text, force_text)) in planned.iter().enumerate() {
        let is_formula = formula_text.is_some() || (!*force_text && input.starts_with('='));
        let formula = if is_formula {
            Some(
                formula_text
                    .clone()
                    .unwrap_or_else(|| input.clone()),
            )
        } else {
            None
        };
        let display = if *force_text {
            input.clone()
        } else if is_formula {
            proposed
                .get(index)
                .map(|value| value.display())
                .unwrap_or_else(|| input.clone())
        } else {
            input.clone()
        };
        broadcast_sheet_change(
            &req.sheet_id,
            &user_id,
            &user_name,
            *row,
            *col,
            input,
            Some(&display),
            formula.as_deref(),
            req.worksheet_index,
            seq,
        )
        .await;
    }
    Ok(Json(response))
}

#[cfg(test)]
#[path = "cells_batch_tests.rs"]
mod tests;
