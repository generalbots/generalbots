use crate::auth::{resolve_user_id, SheetUser};
use crate::handlers::cascade::{batch_response, preflight_recalc_with_graph};
use crate::handlers::paste_html::{parse_html_table, style_for};
use crate::state::SheetState;
use crate::types::{CellData, PasteRequest, SaveResponse, TableRequest};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botcore::shared::analytics::record_office_recalc_optional;
use botsheet_core::{dependency_graph::DepGraph, limits::max_recalc_cells};
use chrono::Utc;
use std::sync::Arc;

fn sheet_error(e: String) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": e })),
    )
}

fn bad_request(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": msg })),
    )
}

/// Pastes clipboard content into a sheet (#787). The primary flavor is the
/// HTML table Excel/Sheets put on the clipboard; `mode` controls Paste
/// Special semantics: "values" writes values only, "formats" applies styles,
/// "all" (default) writes values plus style hints. The answer reports the
/// recalculation, so a capped paste names its stale cells (#3231).
pub async fn handle_paste(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PasteRequest>,
) -> Result<Json<crate::types::CellUpdateResponse>, (StatusCode, Json<serde_json::Value>)> {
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
        .map_err(sheet_error)?;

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

    let mut written = 0usize;
    let mut pasted_keys: Vec<(u32, u32)> = Vec::new();
    let mode = req.mode.to_ascii_lowercase();
    // Pre-compute payloads for every pasted cell while the worksheet set is
    // immutably readable, so cross-sheet references resolve against all
    // worksheets instead of only the pasted one (#783).
    #[derive(Clone)]
    struct PastePayload {
        display: Option<String>,
        formula: Option<String>,
        typed: Option<botsheet_core::engine::CellValue>,
        style: Option<crate::types::CellStyle>,
    }

    let mut payloads: Vec<PastePayload> = Vec::new();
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
            let payload = if mode != "formats" && cell.value.starts_with('=') {
                let result = botsheet_core::engine::evaluate_typed_in(
                    &cell.value,
                    &sheet.worksheets,
                    req.worksheet_index,
                );
                PastePayload {
                    display: Some(result.display()),
                    formula: Some(cell.value.clone()),
                    typed: Some(result),
                    style,
                }
            } else if mode != "formats" {
                PastePayload {
                    display: Some(cell.value.clone()),
                    formula: None,
                    typed: Some(botsheet_core::engine::CellValue::parse(&cell.value)),
                    style,
                }
            } else {
                PastePayload {
                    display: None,
                    formula: None,
                    typed: None,
                    style,
                }
            };
            payloads.push(payload);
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
            mode == "formats",
        )?;
    }
    // #2435: price the paste's cascade before any cell is written, so a
    // rejected recalculation cannot leave written-but-stale formulas behind.
    // The session's cached graph prices the batch; it is not rebuilt here
    // (#3704).
    let recalc_started = std::time::Instant::now();
    let mut graphs = match session.dep_graphs.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if graphs.len() != sheet.worksheets.len() {
        *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
    }
    let index = req.worksheet_index;
    // Hold the cached workbook topology across the write so the pasted
    // formulas become edges for the next edit instead of leaving a stale
    // cache behind (#3704).
    let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
    preflight_recalc_with_graph(&sheet.worksheets[index], &graphs[index], &paste_roots)?;
    {
        let worksheet = &mut sheet.worksheets[index];
        let mut payload_index = 0usize;
        for (row_offset, cells) in grid.iter().enumerate() {
            let target_row = req.start_row + row_offset as u32;
            if target_row >= crate::handlers::cell_ops::MAX_ROWS {
                break;
            }
            for col_offset in 0..cells.len() {
                let target_col = req.start_col + col_offset as u32;
                if target_col >= crate::handlers::cell_ops::MAX_COLS {
                    break;
                }
                let payload = payloads[payload_index].clone();
                let key = format!("{target_row},{target_col}");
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
                pasted_keys.push((target_row, target_col));
                payload_index += 1;
            }
        }
    }

    let recalc_outcome = {
        // Refresh the cached dependency graphs for every written cell and
        // recalculate dependents in one topological pass (#784). The workbook
        // graph prices later edits across worksheets, so it must see the same
        // batch even though this pass stays worksheet-local (#3704).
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
    // No await may happen while the cached graph guards or the worksheet write
    // guard are alive: the std::sync guards are not Send (#3704). Telemetry for
    // paste is recorded without awaiting here.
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

/// Creates a table over the given range (#790). Tables live in
/// `Worksheet.tables` and are persisted with the sheet; the id doubles as the
/// table's human-readable name for now.
pub async fn handle_table_create(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let name = req
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| bad_request("Table name is required"))?;

    if req.start_row > req.end_row || req.start_col > req.end_col {
        return Err(bad_request("Invalid table range"));
    }

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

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

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let tables = worksheet.tables.get_or_insert_with(Vec::new);
    if tables.iter().any(|t| t.id == name) {
        return Err(bad_request("Table with this name already exists"));
    }
    tables.push(crate::types::TableConfig {
        id: name.clone(),
        name,
        start_row: req.start_row,
        start_col: req.start_col,
        end_row: req.end_row,
        end_col: req.end_col,
        has_header_row: true,
        columns: None,
    });

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "table_create",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "name": req.name,
            "range": format!("{}:{}", req.start_row, req.end_row),
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Table created".to_string()),
    }))
}

/// Lists all tables on a worksheet (#790).
pub async fn handle_table_list(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

    let sheet = session.sheet.read().await;
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index"));
    }
    let worksheet = &sheet.worksheets[req.worksheet_index];
    let tables = worksheet.tables.as_deref().unwrap_or(&[]);
    Ok(Json(serde_json::json!({
        "tables": tables.iter().map(|t| {
            serde_json::json!({
                "id": t.id,
                "name": t.name,
                "start_row": t.start_row,
                "start_col": t.start_col,
                "end_row": t.end_row,
                "end_col": t.end_col,
                "has_header_row": t.has_header_row,
            })
        }).collect::<Vec<_>>(),
    })))
}

pub async fn handle_table_delete(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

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

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let Some(tables) = &mut worksheet.tables else {
        return Err(bad_request("Table not found"));
    };
    let before = tables.len();
    tables.retain(|t| t.id != req.name.as_deref().unwrap_or(""));
    if tables.len() == before {
        return Err(bad_request("Table not found"));
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "table_delete",
        serde_json::json!({ "sheet_id": req.sheet_id, "table_id": req.name }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Table deleted".to_string()),
    }))
}
