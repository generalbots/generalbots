//! `POST /api/sheet/new` (#2143): create a spreadsheet from `{title, rows}`.
//!
//! Split from [`super::create`] so the block-write path (and its policy gates)
//! stays readable in its own file.

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::handlers::create::{
    apply_block_presentation, bad_request, build_spreadsheet, internal, parse_grid_value,
};
use crate::handlers::data_ops::apply_inline_conditional_rules;
use crate::state::{save_sheet_to_drive, SheetState};
use crate::types::{MergedCell, Spreadsheet};
use axum::extract::{Extension, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::Value;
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
    let outcome = save_sheet_to_drive(&state, &user_id, &sheet)
        .await
        .map_err(|e| internal(&e))?;
    crate::handlers::save_report::log_write_back(&sheet.id, &outcome);
    Ok(Json(sheet))
}
