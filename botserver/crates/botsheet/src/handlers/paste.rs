//! Clipboard-table paste write path (#787, #4834, #4836).
//!
//! Kept separate from `grid_ops` so the validation gate, proposed-state
//! payload plan and single atomic write pass stay reviewable under one module.
//! Paste Special copies values, formulas and formats independently: values
//! mode drops formulas and keeps destination formatting, formulas mode keeps
//! formulas/values and destination formatting, formats mode changes only
//! presentation and leaves values/formulas untouched.

use crate::auth::{resolve_user_id, SheetUser};
use crate::handlers::cascade::{batch_response, preflight_recalc_with_graph};
use crate::handlers::paste_html::{
    mode_includes_formats, number_format_for, parse_html_source_origin, parse_html_table, style_for,
};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PasteContents {
    None,
    ValuesOnly,
    FormulasOrValues,
}

#[derive(Clone, Copy)]
struct PasteOptions {
    contents: PasteContents,
    formats: bool,
}

impl PasteOptions {
    fn parse(mode: &str) -> Result<Self, String> {
        let lower = mode.trim().to_ascii_lowercase();
        if lower.is_empty() || lower == "all" {
            return Ok(Self {
                contents: PasteContents::FormulasOrValues,
                formats: true,
            });
        }
        let mut values = false;
        let mut formulas = false;
        let mut formats = false;
        for token in lower
            .split(|c: char| matches!(c, '+' | ',' | '&' | '|' | ' ' | '\t'))
            .map(str::trim)
            .filter(|token| !token.is_empty())
        {
            match token {
                "all" => {
                    return Ok(Self {
                        contents: PasteContents::FormulasOrValues,
                        formats: true,
                    })
                }
                "values" | "value" | "values_only" | "values-only" => values = true,
                "formulas" | "formula" | "formulas_only" | "formulas-only" => formulas = true,
                "formats" | "format" | "formats_only" | "formats-only" | "formatting" => {
                    formats = true
                }
                other => return Err(format!("Unsupported paste mode: {other}")),
            }
        }
        if !values && !formulas && !formats {
            return Err("Unsupported paste mode".to_string());
        }
        let contents = if formulas {
            PasteContents::FormulasOrValues
        } else if values {
            PasteContents::ValuesOnly
        } else {
            PasteContents::None
        };
        Ok(Self { contents, formats })
    }

    fn writes_contents(self) -> bool {
        !matches!(self.contents, PasteContents::None)
    }
}

#[derive(Clone)]
struct PastePayload {
    display: Option<String>,
    formula: Option<String>,
    typed: Option<botsheet_core::engine::CellValue>,
}

struct PlannedCell {
    row: u32,
    col: u32,
    text: String,
    formula: Option<String>,
    style: Option<crate::types::CellStyle>,
    number_format: Option<String>,
}

pub async fn handle_paste(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PasteRequest>,
) -> Result<Json<CellUpdateResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let options = PasteOptions::parse(&req.mode).map_err(|message| bad_request(&message))?;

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
    let source_origin = parse_html_source_origin(&req.html);
    let (formula_dr, formula_dc) = source_origin
        .map(|(row, col)| {
            (
                i64::from(req.start_row) - i64::from(row),
                i64::from(req.start_col) - i64::from(col),
            )
        })
        .unwrap_or((0, 0));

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

    let mode = req.mode.trim().to_ascii_lowercase();
    let formats_only = !options.writes_contents();
    let copy_formats = options.formats && mode_includes_formats(&req.mode);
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
            let formula = if options.contents == PasteContents::FormulasOrValues {
                cell.formula
                    .clone()
                    .or_else(|| {
                        if cell.value.starts_with('=') {
                            Some(cell.value.clone())
                        } else {
                            None
                        }
                    })
                    .map(|formula| {
                        botsheet_core::paste_formula::translate_formula(
                            &formula,
                            formula_dr,
                            formula_dc,
                        )
                    })
            } else {
                None
            };
            let style = if copy_formats {
                style_for(cell.style.as_deref(), &req.mode)
            } else {
                None
            };
            let number_format = if copy_formats {
                cell.format
                    .clone()
                    .or_else(|| cell.style.as_deref().and_then(number_format_for))
            } else {
                None
            };
            planned.push(PlannedCell {
                row: target_row,
                col: target_col,
                text: cell.value.clone(),
                formula,
                style,
                number_format,
            });
        }
    }

    // #3197 — paste is a bulk write: the worksheet protection the server
    // models and the workbook policy both apply before a cell is touched.
    if !paste_roots.is_empty() {
        let min_row = paste_roots.iter().map(|(row, _)| *row).min().unwrap_or(0);
        let max_row = paste_roots.iter().map(|(row, _)| *row).max().unwrap_or(0);
        let min_col = paste_roots.iter().map(|(_, col)| *col).min().unwrap_or(0);
        let max_col = paste_roots.iter().map(|(_, col)| *col).max().unwrap_or(0);
        crate::handlers::policy::guard_block(
            &sheet,
            &user_id,
            req.worksheet_index,
            min_row,
            min_col,
            max_row - min_row + 1,
            max_col - min_col + 1,
            formats_only,
        )?;
    }

    // #4834 — resolve every proposed value against the proposed workbook
    // state, then enforce cell validation for the whole paste before any
    // graph, sequence, cell or session mutation. One invalid cell refuses the
    // entire paste and changes zero cells. Formats-only never touches values,
    // so value validation is skipped for it.
    let inputs: Vec<(u32, u32, String, bool)> = if formats_only {
        Vec::new()
    } else {
        planned
            .iter()
            .map(|cell| {
                let (text, force_text) = match options.contents {
                    // Values are parsed as typed numbers/dates again, except a
                    // literal text that only looks like a formula: typing
                    // `=1+1` stays text instead of being evaluated.
                    PasteContents::ValuesOnly => {
                        let literal = cell.text.starts_with('=');
                        (cell.text.clone(), literal)
                    }
                    PasteContents::FormulasOrValues => match &cell.formula {
                        Some(formula) => (formula.clone(), false),
                        None => (cell.text.clone(), false),
                    },
                    PasteContents::None => (String::new(), false),
                };
                (cell.row, cell.col, text, force_text)
            })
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
            });
            continue;
        }
        let typed = proposed
            .get(index)
            .cloned()
            .unwrap_or(botsheet_core::engine::CellValue::Empty);
        match (options.contents, &cell.formula) {
            (PasteContents::FormulasOrValues, Some(formula)) => {
                payloads.push(PastePayload {
                    display: Some(typed.display()),
                    formula: Some(formula.clone()),
                    typed: Some(typed),
                });
            }
            _ => {
                payloads.push(PastePayload {
                    display: Some(cell.text.clone()),
                    formula: None,
                    typed: Some(typed),
                });
            }
        }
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
            if formats_only {
                // Formats-only replaces presentation and keeps the existing
                // value, formula, typed result, note and protection intact.
                entry.style = cell.style.clone();
                entry.format = cell.number_format.clone();
            } else {
                entry.value = payload.display;
                entry.formula = payload.formula;
                entry.typed = payload.typed;
                if copy_formats {
                    entry.style = cell.style.clone();
                    entry.format = cell.number_format.clone();
                }
            }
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
