//! Clipboard-table paste write path (#787, #4834).
//!
//! Kept separate from `grid_ops` so the validation gate, proposed-state
//! payload plan and single atomic write pass stay reviewable under one module.
//! An invalid paste refuses the whole batch before any cell, graph or session
//! state is touched.

use crate::auth::{resolve_user_id, SheetUser};
use crate::handlers::cascade::{batch_response, preflight_recalc_with_graph};
use crate::handlers::paste_html::{parse_html_table, style_for};
use crate::handlers::write_validation;
use crate::state::SheetState;
use crate::types::{CellData, CellUpdateResponse, PasteRequest};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botcore::shared::analytics::record_office_recalc_optional;
use botsheet_core::{dependency_graph::DepGraph, limits::max_recalc_cells};
use chrono::Utc;
use std::sync::Arc;

fn bad_request(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": msg })),
    )
}

#[derive(Clone)]
struct PastePayload {
    display: Option<String>,
    formula: Option<String>,
    typed: Option<botsheet_core::engine::CellValue>,
    style: Option<crate::types::CellStyle>,
}

struct PlannedCell {
    row: u32,
    col: u32,
    text: String,
    is_formula: bool,
    style: Option<crate::types::CellStyle>,
}

pub async fn handle_paste(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PasteRequest>,
) -> Result<Json<CellUpdateResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    if req.html.trim().is_empty() {
        return Err(bad_request("Clipboard content is empty"));
    }
    if req.start_row >= crate::handlers::cell_ops::MAX_ROWS
        || req.start_col >= crate::handlers::cell_ops::MAX_COLS
    {
        return Err(bad_request("Target out of grid bounds"));
    }

    let grid = parse_html_table(&req.html);
    if grid.is_empty() {
        return Err(bad_request("No table cells found in clipboard content"));
    }

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index"));
    }

    let mode = req.mode.to_ascii_lowercase();
    let formats_only = mode == "formats";
    let mut planned: Vec<PlannedCell> = Vec::new();
    let mut paste_roots: Vec<(u32, u32)> = Vec::new();
    for (row_offset, cells) in grid.iter().enumerate() {
        let target_row = req.start_row + row_offset as u32;
        if target_row >= crate::handlers::cell_ops::MAX_ROWS {
            break;
        }
        for (col_offset, cell) in cells.iter().enumerate() {
            let target_col = req.start_col + col_offset as u32;
            if target_col >= crate::handlers::cell_ops::MAX_COLS {
                break;
            }
            paste_roots.push((target_row, target_col));
            let style = style_for(cell.style.as_deref(), &mode);
            planned.push(PlannedCell {
                row: target_row,
                col: target_col,
                text: if formats_only {
                    String::new()
                } else {
                    cell.value.clone()
                },
                is_formula: !formats_only && cell.value.starts_with('='),
                style,
            });
        }
    }

    // #3197 — paste is a bulk write: the worksheet protection the server
    // models and the workbook policy both apply before a cell is touched.
    if let (Some(first), Some(last)) = (paste_roots.first(), paste_roots.last()) {
        let rows = (first.0.min(last.0)..=first.0.max(last.0)).count() as u32;
        let cols = (first.1.min(last.1)..=first.1.max(last.1)).count() as u32;
        crate::handlers::policy::guard_block(
            &sheet,
            &user_id,
            req.worksheet_index,
            first.0.min(last.0),
            first.1.min(last.1),
            rows,
            cols,
            formats_only,
        )?;
    }

    // #4834 — resolve every proposed value against the proposed workbook
    // state, then enforce cell validation for the whole paste before any
    // graph, sequence, cell or session mutation. One invalid cell refuses the
    // entire paste and changes zero cells.
    let inputs: Vec<(u32, u32, String, bool)> = if formats_only {
        Vec::new()
    } else {
        planned
            .iter()
            .map(|cell| (cell.row, cell.col, cell.text.clone(), false))
            .collect()
    };
    let proposed = write_validation::propose_batch_values(
        &sheet.worksheets,
        req.worksheet_index,
        &inputs,
    );
    if !formats_only {
        let candidates: Vec<(u32, u32, botsheet_core::engine::CellValue)> = inputs
            .iter()
            .zip(proposed.iter().cloned())
            .map(|((row, col, _, _), value)| (*row, *col, value))
            .collect();
        write_validation::check_cells(&sheet, req.worksheet_index, &candidates)
            .map_err(|refusal| write_validation::refusal_http(&refusal, &req.sheet_id))?;
    }

    let mut payloads: Vec<PastePayload> = Vec::with_capacity(planned.len());
    for (index, cell) in planned.iter().enumerate() {
        if formats_only {
            payloads.push(PastePayload {
                display: None,
                formula: None,
                typed: None,
                style: cell.style.clone(),
            });
            continue;
        }
        let typed = proposed
            .get(index)
            .cloned()
            .unwrap_or(botsheet_core::engine::CellValue::Empty);
        payloads.push(PastePayload {
            display: Some(if cell.is_formula {
                typed.display()
            } else {
                cell.text.clone()
            }),
            formula: if cell.is_formula {
                Some(cell.text.clone())
            } else {
                None
            },
            typed: Some(typed),
            style: cell.style.clone(),
        });
    }

    // #2435: price the paste's cascade before any cell is written, so a
    // rejected recalculation cannot leave written-but-stale formulas behind.
    let recalc_started = std::time::Instant::now();
    let mut graphs = match session.dep_graphs.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if graphs.len() != sheet.worksheets.len() {
        *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
    }
    let index = req.worksheet_index;
    let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
    preflight_recalc_with_graph(&sheet.worksheets[index], &graphs[index], &paste_roots)?;

    let mut written = 0usize;
    let mut pasted_keys: Vec<(u32, u32)> = Vec::with_capacity(planned.len());
    {
        let worksheet = &mut sheet.worksheets[index];
        for (cell, payload) in planned.iter().zip(payloads.into_iter()) {
            let key = format!("{},{}", cell.row, cell.col);
            let entry = worksheet.data.entry(key).or_insert_with(|| CellData {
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
            entry.value = payload.display;
            entry.formula = payload.formula;
            entry.typed = payload.typed;
            entry.style = payload.style;
            written += 1;
            pasted_keys.push((cell.row, cell.col));
        }
    }

    let recalc_outcome = {
        graphs[index].on_edit(&sheet.worksheets[index], &pasted_keys);
        if let Some(graph) = workbook.as_mut() {
            graph.on_edit(&sheet.worksheets, index, &pasted_keys);
        }
        graphs[index].recalc_cascade_typed_many(
            &mut sheet.worksheets[index],
            &pasted_keys,
            max_recalc_cells(),
        )
    };
    drop(workbook);
    drop(graphs);
    let recalc_ms = recalc_started.elapsed().as_secs_f64() * 1000.0;
    let metrics = Arc::clone(&state.metrics_collector);
    tokio::spawn(async move {
        record_office_recalc_optional(Some(metrics.as_ref()), recalc_ms, "sheet").await;
    });
    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "paste",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "start_row": req.start_row,
            "start_col": req.start_col,
            "cells": written,
            "mode": mode,
        }),
    );

    let message = format!("Pasted {written} cells");
    Ok(Json(batch_response(req.sheet_id, message, &recalc_outcome)))
}
