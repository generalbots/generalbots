//! Creation verbs driven from chat (#2143).
//!
//! `sheet.create` needs a spreadsheet that already holds the requested rows, and
//! `sheet.cells.set` needs a block write. Both routes live here so the curated
//! commands create a real artifact (with an id) instead of only opening the app.

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::handlers::cascade::batch_response;
use crate::handlers::cell_ops::{MAX_COLS, MAX_ROWS};
use crate::handlers::data_ops::apply_inline_conditional_rules;
use crate::state::{save_sheet_to_drive, SheetState};
use crate::types::{CellData, MergedCell, Spreadsheet, Worksheet};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::dependency_graph::DepGraph;
use botsheet_core::limits::max_recalc_cells;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// `POST /api/sheet/new` body: a title and rows as a JSON array of arrays.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateSheetRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub rows: Option<Value>,
    #[serde(default)]
    pub styles: Option<std::collections::HashMap<String, botsheet_core::types::CellStyle>>,
    #[serde(default)]
    pub formats: Option<std::collections::HashMap<String, String>>,
    /// Optional A1 range to merge in the same call (e.g. "A1:E1", #2155).
    #[serde(default)]
    pub merge: Option<String>,
    /// Conditional rules applied after creation so a cash-flow/timetable can be
    /// fully styled in one call (#2260/#2263).
    #[serde(default)]
    pub conditional: Option<Vec<Value>>,
}

/// `POST /api/sheet/cells` body: write `values` starting at the A1 `range`.
///
/// `styles`, `formats`, `merge` and `conditional` let one call produce a fully
/// styled block (e.g. merge title + bold/16pt) without extra round trips
/// (#2155 SHEET-09, #2260, #2263).
#[derive(Debug, Clone, Deserialize)]
pub struct SetCellsRequest {
    #[serde(alias = "id", alias = "file_id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    pub range: String,
    /// Values to write starting at `range`. Omitted for formatting-only edits (#2155).
    #[serde(default)]
    pub values: Option<Value>,
    #[serde(default)]
    pub styles: Option<std::collections::HashMap<String, botsheet_core::types::CellStyle>>,
    #[serde(default)]
    pub formats: Option<std::collections::HashMap<String, String>>,
    /// Optional A1 range to merge in the same call (e.g. "A1:E1").
    #[serde(default)]
    pub merge: Option<String>,
    #[serde(default)]
    pub conditional: Option<Vec<Value>>,
}

/// Sanitized 500 for a failed persistence step: the detail goes to the log.
fn internal(error: &str) -> SheetError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                error,
                "botsheet::handlers::create",
                None,
            )
        })),
    )
}

fn bad_request(message: String) -> SheetError {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message })))
}

fn not_found(message: String) -> SheetError {
    (StatusCode::NOT_FOUND, Json(json!({ "error": message })))
}

/// Tool calls from chat occasionally stringify a JSON array
/// (`"[[10,20],[30,40]]"`) instead of sending the array itself. Without this
/// normalization `row_values` rejects the call and the generated sheet has no
/// cells at all, which looks like "the numbers did not appear" (#chat-sheets).
fn parse_grid_value(value: Option<&Value>) -> Result<Option<Value>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(text) = value.as_str() else {
        return Ok(Some(value.clone()));
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Some(Value::Array(Vec::new())));
    }
    let parsed: Value = serde_json::from_str(trimmed).map_err(|error| {
        format!("expected a JSON array (or a JSON-encoded array string): {error}")
    })?;
    Ok(Some(parsed))
}

/// Rows arrive as a JSON array of arrays; a flat array is treated as one row.
fn row_values(rows: &Value) -> Result<Vec<Vec<String>>, String> {
    let outer = rows
        .as_array()
        .ok_or_else(|| "rows must be a JSON array".to_string())?;
    if outer.iter().all(|row| !row.is_array()) {
        return Ok(vec![outer.iter().map(cell_text).collect()]);
    }
    let mut out = Vec::with_capacity(outer.len());
    for row in outer {
        let cells = row
            .as_array()
            .ok_or_else(|| "rows must contain arrays".to_string())?;
        out.push(cells.iter().map(cell_text).collect());
    }
    Ok(out)
}

/// A JSON scalar as the text the grid stores. Null becomes an empty cell.
fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Builds the stored cell for one text value, evaluating `=FORMULA` in place.
pub(crate) fn cell_from_text(text: &str, worksheets: &[Worksheet], index: usize) -> CellData {
    if text.starts_with('=') {
        let result = botsheet_core::engine::evaluate_typed_in(text, worksheets, index);
        return CellData {
            value: Some(result.display()),
            typed: Some(result),
            formula: Some(text.to_string()),
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        };
    }
    let typed = botsheet_core::engine::CellValue::parse(text);
    CellData {
        value: Some(text.to_string()),
        typed: Some(typed),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

/// Carries the presentation of an already formatted cell onto a new value.
///
/// Presentation lives on the cell, not on the value, so writing `Cinza` into a
/// yellow `A1` must keep the fill, number format and note the user set before
/// (#2150 UAT-06: five colours vanished as soon as the labels were written).
fn keep_presentation(cell: &mut CellData, existing: Option<&CellData>) {
    if let Some(existing) = existing {
        cell.style = existing.style.clone();
        cell.format = existing.format.clone();
        cell.note = existing.note.clone();
        cell.locked = existing.locked;
        cell.has_comment = existing.has_comment;
    }
}

/// Applies A1-keyed styles and number formats to a worksheet that was just
/// written. Unknown references are skipped: a stale key must never create a
/// cell that holds no value.
fn apply_block_presentation(
    worksheet: &mut Worksheet,
    styles: &Option<std::collections::HashMap<String, botsheet_core::types::CellStyle>>,
    formats: &Option<std::collections::HashMap<String, String>>,
) {
    if let Some(styles) = styles.as_ref() {
        for (reference, style) in styles {
            let Some((row, col)) = botsheet_core::formulas::parse_cell_ref(reference) else {
                continue;
            };
            let key = format!("{row},{col}");
            if let Some(cell) = worksheet.data.get_mut(&key) {
                cell.style = Some(style.clone());
            }
        }
    }
    if let Some(formats) = formats.as_ref() {
        for (reference, code) in formats {
            let Some((row, col)) = botsheet_core::formulas::parse_cell_ref(reference) else {
                continue;
            };
            let key = format!("{row},{col}");
            if let Some(cell) = worksheet.data.get_mut(&key) {
                cell.format = if code.trim().is_empty() {
                    None
                } else {
                    Some(code.clone())
                };
            }
        }
    }
}

// conditional rules are applied via handlers::data_ops::apply_inline_conditional_rules.

/// Builds a spreadsheet from a title and rows without touching Drive, so the
/// shape of the created artifact is testable on its own.
pub fn build_spreadsheet(
    owner_id: &str,
    title: Option<&str>,
    rows: Option<&Value>,
) -> Result<Spreadsheet, String> {
    let mut sheet = crate::storage::create_new_spreadsheet(owner_id);
    if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
        sheet.name = title.to_string();
    }
    let Some(rows) = rows else {
        return Ok(sheet);
    };
    let grid = row_values(rows)?;
    if grid.len() > MAX_ROWS as usize {
        return Err("rows exceed the spreadsheet grid".to_string());
    }
    for (row_index, row) in grid.iter().enumerate() {
        if row.len() > MAX_COLS as usize {
            return Err("a row exceeds the spreadsheet grid".to_string());
        }
        for (col_index, text) in row.iter().enumerate() {
            if text.is_empty() {
                continue;
            }
            let cell = cell_from_text(text, &sheet.worksheets, 0);
            sheet.worksheets[0]
                .data
                .insert(format!("{row_index},{col_index}"), cell);
        }
    }
    sheet.updated_at = Utc::now();
    Ok(sheet)
}

/// `POST /api/sheet/new` — create a spreadsheet from `{title, rows}`.
pub async fn handle_create_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<CreateSheetRequest>,
) -> Result<Json<Spreadsheet>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let rows = parse_grid_value(req.rows.as_ref()).map_err(bad_request)?;
    let mut sheet =
        build_spreadsheet(&user_id, req.title.as_deref(), rows.as_ref()).map_err(bad_request)?;
    let sheet_id = sheet.id.clone();
    if let Some(ws) = sheet.worksheets.get_mut(0) {
        apply_block_presentation(ws, &req.styles, &req.formats);
        apply_inline_conditional_rules(ws, &sheet_id, 0, &req.conditional);
        if let Some(merge_ref) = req
            .merge
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(((sr, sc), (er, ec))) =
                botsheet_core::formulas::refs::parse_range_or_single(merge_ref)
            {
                let merged = MergedCell {
                    start_row: sr,
                    start_col: sc,
                    end_row: er,
                    end_col: ec,
                };
                let list = ws.merged_cells.get_or_insert_with(Vec::new);
                if !list.iter().any(|m| {
                    m.start_row == sr && m.start_col == sc && m.end_row == er && m.end_col == ec
                }) {
                    list.push(merged);
                }
            }
        }
    }
    sheet.updated_at = Utc::now();
    save_sheet_to_drive(&state, &user_id, &sheet)
        .await
        .map_err(|e| internal(&e))?;
    Ok(Json(sheet))
}

/// `POST /api/sheet/cells` — write a block of values from an A1 range. The
/// answer reports the recalculation (#3231) so a block over the cap names the
/// cells it left stale, like a single cell update.
pub async fn handle_set_cells(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<SetCellsRequest>,
) -> Result<Json<crate::types::CellUpdateResponse>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let ((start_row, start_col), _) =
        botsheet_core::formulas::refs::parse_range_or_single(&req.range)
            .ok_or_else(|| bad_request(format!("invalid A1 range '{}'", req.range)))?;
    let values = parse_grid_value(req.values.as_ref()).map_err(bad_request)?;
    let grid = match values.as_ref() {
        Some(v) => row_values(v).map_err(bad_request)?,
        None => Vec::new(),
    };

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(not_found)?;

    let (written, recalc_outcome) = {
        let mut sheet = session.sheet.write().await;
        if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
            return Err((StatusCode::FORBIDDEN, Json(json!({ "error": e }))));
        }
        if req.worksheet_index >= sheet.worksheets.len() {
            return Err(bad_request("Invalid worksheet index".to_string()));
        }

        let mut written = 0usize;
        let mut written_keys: Vec<(u32, u32)> = Vec::with_capacity(grid.len());
        for (row_offset, row) in grid.iter().enumerate() {
            for (col_offset, text) in row.iter().enumerate() {
                let row_index = start_row.saturating_add(row_offset as u32);
                let col_index = start_col.saturating_add(col_offset as u32);
                if row_index >= MAX_ROWS || col_index >= MAX_COLS {
                    return Err(bad_request("Cell out of grid bounds".to_string()));
                }
                let mut cell = cell_from_text(text, &sheet.worksheets, req.worksheet_index);
                let key = format!("{row_index},{col_index}");
                let existing = sheet.worksheets[req.worksheet_index]
                    .data
                    .get(&key)
                    .cloned();
                keep_presentation(&mut cell, existing.as_ref());
                sheet.worksheets[req.worksheet_index].data.insert(key, cell);
                written_keys.push((row_index, col_index));
                written += 1;
            }
        }

        // Presentation for the whole block in the same call (#2260/#2263):
        // A1 keyed styles and number formats applied after the values land, so
        // `keep_presentation` cannot wipe them.
        apply_block_presentation(
            &mut sheet.worksheets[req.worksheet_index],
            &req.styles,
            &req.formats,
        );
        apply_inline_conditional_rules(
            &mut sheet.worksheets[req.worksheet_index],
            &req.sheet_id,
            req.worksheet_index,
            &req.conditional,
        );

        if let Some(merge_ref) = req
            .merge
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let ((sr, sc), (er, ec)) =
                botsheet_core::formulas::refs::parse_range_or_single(merge_ref)
                    .ok_or_else(|| bad_request(format!("invalid merge range '{merge_ref}'")))?;
            let ws = &mut sheet.worksheets[req.worksheet_index];
            let merged = MergedCell {
                start_row: sr,
                start_col: sc,
                end_row: er,
                end_col: ec,
            };
            let list = ws.merged_cells.get_or_insert_with(Vec::new);
            if !list.iter().any(|m| {
                m.start_row == sr && m.start_col == sc && m.end_row == er && m.end_col == ec
            }) {
                list.push(merged);
            }
        }

        let recalc_outcome = {
            // A block write invalidates every formula that reads the block:
            // without this pass `SUM(C2:C4)` keeps the total it had before the
            // edit (#2150 SHEET-04 step 3).
            let mut graphs = match session.dep_graphs.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if graphs.len() != sheet.worksheets.len() {
                *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
            }
            let index = req.worksheet_index;
            graphs[index].on_edit(&sheet.worksheets[index], &written_keys);
            graphs[index].recalc_cascade_typed_many(
                &mut sheet.worksheets[index],
                &written_keys,
                max_recalc_cells(),
            )
        };

        sheet.updated_at = Utc::now();
        (written, recalc_outcome)
    };

    state.sessions.record(
        &session,
        &state,
        &user_id,
        "cells_set",
        json!({
            "sheet_id": req.sheet_id.clone(),
            "worksheet_index": req.worksheet_index,
            "range": req.range,
            "cells": written,
        }),
    );
    session
        .persist_now(&state)
        .await
        .map_err(|e| internal(&e))?;

    let message = format!("{written} cells updated");
    Ok(Json(batch_response(req.sheet_id, message, &recalc_outcome)))
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
