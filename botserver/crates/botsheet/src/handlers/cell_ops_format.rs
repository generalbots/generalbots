//! Formatting and formula-evaluation handlers split from `cell_ops` (#4834).

use crate::auth::{resolve_user_id, SheetUser};
use crate::formulas::{evaluate_formula, evaluate_formula_in};
use crate::state::SheetState;
use crate::types::{CellData, CellStyle, FormatRequest, FormulaRequest, FormulaResult, SaveResponse, Worksheet};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

// Toolbar requests are sparse patches. Updating a selection must preserve
// each cell's own formatting, including styles imported from a workbook.
pub(crate) fn apply_style_patch(current: &mut CellStyle, patch: &CellStyle) {
    if let Some(value) = &patch.font_family {
        current.font_family = Some(value.clone());
    }
    if let Some(value) = &patch.font_size {
        current.font_size = Some(*value);
    }
    if let Some(value) = &patch.font_weight {
        current.font_weight = Some(value.clone());
    }
    if let Some(value) = &patch.font_style {
        current.font_style = Some(value.clone());
    }
    if let Some(value) = &patch.text_decoration {
        current.text_decoration = Some(value.clone());
    }
    if let Some(value) = &patch.color {
        current.color = Some(value.clone());
    }
    if let Some(value) = &patch.background {
        current.background = Some(value.clone());
    }
    if let Some(value) = &patch.text_align {
        current.text_align = Some(value.clone());
    }
    if let Some(value) = &patch.vertical_align {
        current.vertical_align = Some(value.clone());
    }
    if let Some(value) = &patch.border {
        current.border = Some(value.clone());
    }
}

pub async fn handle_format_cells(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<FormatRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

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
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let (start_row, start_col, end_row, end_col) = botsheet_core::types::bounds_from_request(
        req.range.as_deref(),
        req.start_row,
        req.start_col,
        req.end_row,
        req.end_col,
    );
    // #3197 — formatting a protected range needs the `format` allowance; the
    // check runs before the first cell is mutated.
    if let Some(error) =
        crate::handlers::policy::deny_block(&sheet.id, start_row, start_col, end_row, end_col, true)
    {
        return Err(error);
    }
    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    // The custom-number-format form sends only `format`, with an empty style;
    // overwriting the style with that default would wipe existing fills.
    let has_style = serde_json::to_value(&req.style)
        .ok()
        .and_then(|value| value.as_object().map(|object| !object.is_empty()))
        .unwrap_or(true);

    for row in start_row..=end_row {
        for col in start_col..=end_col {
            let key = format!("{},{}", row, col);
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
            if has_style {
                apply_style_patch(cell.style.get_or_insert_with(CellStyle::default), &req.style);
            }
            if let Some(format) = &req.format {
                cell.format = Some(format.clone());
            }
        }
    }

    sheet.updated_at = Utc::now();

    state.sessions.record(
        &session,
        &state,
        &user_id,
        "format",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "start_row": start_row,
            "start_col": start_col,
            "end_row": end_row,
            "end_col": end_col,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Format applied".to_string()),
    }))
}

pub async fn handle_evaluate_formula(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<FormulaRequest>,
) -> Result<Json<FormulaResult>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let sheet = match state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
    {
        Ok(s) => {
            let sheet = s.sheet.read().await;
            sheet.clone()
        }
        Err(_) => {
            return Ok(Json(evaluate_formula(
                &req.formula,
                &Worksheet {
                    name: "temp".to_string(),
                    data: HashMap::new(),
                    column_widths: None,
                    row_heights: None,
                    frozen_rows: None,
                    frozen_cols: None,
                    merged_cells: None,
                    filters: None,
                    hidden_rows: None,
                    validations: None,
                    conditional_formats: None,
                    charts: None,
                    comments: None,
                    protection: None,
                    array_formulas: None,
                    tables: None,
                    hidden_columns: None,
                    sheet_state: None,
                    hyperlinks: None,
                    print_setup: None,
                    autofilter: None,
                    row_page_breaks: None,
                    column_page_breaks: None,
                    images: None,
                    print_areas: None,
                    rich_text: None,
                    pivots: None,
                },
            )));
        }
    };

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let result = evaluate_formula_in(&req.formula, &sheet.worksheets, req.worksheet_index);
    Ok(Json(result))
}

