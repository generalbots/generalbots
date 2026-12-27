use crate::auth::{resolve_user_id, resolve_user_name, SheetUser};
use crate::collaboration::{broadcast_sheet_change, commit_cell_write, CellKey, WriteOutcome};
use crate::formulas::{evaluate_formula, evaluate_formula_in};
use crate::handlers::cascade::{
    preflight_recalc_with_graph, preflight_recalc_workbook, recalc_after_edit, CascadeOutcome,
};
use crate::handlers::cell_conflict::stale_write;
use crate::state::SheetState;
use crate::storage::import::create_new_spreadsheet;
use crate::types::{
    CellData, CellStyle, CellUpdateRequest, CellUpdateResponse, FormatRequest, FormulaRequest, FormulaResult,
    SaveResponse, Worksheet,
};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botcore::shared::analytics::record_office_recalc_optional;
use botsheet_core::dependency_graph::DepGraph;
use botsheet_core::limits::max_recalc_cells;
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

/// Bounds enforced across the grid (#786): the desktop grid is
/// 1,048,576 rows × 16,384 columns.
pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

fn in_bounds(row: u32, col: u32) -> bool {
    row < MAX_ROWS && col < MAX_COLS
}

/// Excel-style protection: a protected worksheet locks every cell by default;
/// `locked_cells` narrows that to an explicit list. There is no per-cell
/// unlock control in the UI yet, so a protected sheet rejects edits until the
/// user unprotects it (otherwise the Protect button would be decorative).
pub(crate) fn cell_edit_blocked(
    protection: Option<&botsheet_core::types::SheetProtection>,
    row: u32,
    col: u32,
) -> bool {
    let Some(protection) = protection else {
        return false;
    };
    if !protection.protected {
        return false;
    }
    if protection.locked_cells.is_empty() {
        return true;
    }
    let key = format!("{row},{col}");
    protection.locked_cells.iter().any(|cell| cell == &key)
}

/// #4139 — one interpretation of the raw input for every write path: an
/// explicit formula field wins over `value`, a leading apostrophe forces
/// literal text (and is not stored), otherwise the `=` prefix is a formula.
/// The returned tuple is `(raw input for the register, formula, force text)`.
fn normalize_cell_input(req: &CellUpdateRequest) -> (String, Option<String>, bool) {
    use botsheet_core::engine::cell_input::normalize_newlines;
    let value = normalize_newlines(&req.value);
    if req.text == Some(true) {
        return (value, None, true);
    }
    if let Some(raw) = req
        .formula
        .as_deref()
        .map(str::trim)
        .filter(|formula| !formula.is_empty())
    {
        let formula = if raw.starts_with('=') {
            normalize_newlines(raw)
        } else {
            format!("={}", normalize_newlines(raw))
        };
        return (formula.clone(), Some(formula), false);
    }
    if let Some(literal) = value.strip_prefix('\'') {
        return (literal.to_string(), None, true);
    }
    let formula = if value.starts_with('=') {
        Some(value.clone())
    } else {
        None
    };
    (value, formula, false)
}

pub async fn handle_update_cell(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<CellUpdateRequest>,
) -> Result<Json<CellUpdateResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    if !in_bounds(req.row, req.col) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Cell out of grid bounds" })),
        ));
    }

    let session = match state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
    {
        Ok(s) => s,
        // #3731 — a failed read is not a new workbook. Creating a blank draft
        // here wrote it over the stored document and then applied the edit to
        // it, so a transient storage failure turned the workbook empty. Refuse
        // the write and let the caller retry.
        Err(error) if !crate::handlers::sheet_is_missing(&error) => {
            return Err(crate::handlers::sheet_storage_unavailable(&error));
        }
        Err(_) => {
            // First edit on a brand-new sheet id: materialize a fresh document
            // in Drive so the session store can load it.
            log::info!(
                "Sheet {} not found on drive, creating fresh sheet for cell update",
                req.sheet_id
            );
            let mut fresh = create_new_spreadsheet(&user_id);
            fresh.id = req.sheet_id.clone();
            match crate::state::save_sheet_to_drive(&state, &user_id, &fresh).await {
                Ok(outcome) => {
                    crate::handlers::save_report::log_write_back(&fresh.id, &outcome);
                }
                Err(e) => {
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(
                            serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::cell_ops", None)}),
                        ),
                    ));
                }
            }
            match state
                .sessions
                .get_or_load(&state, &user_id, &req.sheet_id)
                .await
            {
                Ok(s) => s,
                Err(e) => {
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(
                            serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::cell_ops", None)}),
                        ),
                    ));
                }
            }
        }
    };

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

    if cell_edit_blocked(
        sheet.worksheets[req.worksheet_index].protection.as_ref(),
        req.row,
        req.col,
    ) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Worksheet is protected; unprotect it before editing cells",
                "code": botsheet_core::types::policy_codes::WORKSHEET_PROTECTED,
            })),
        ));
    }
    // #3197 — the enterprise policy is enforced here, not in the browser: a
    // range the owner protected rejects the write even from another client.
    if let Some(error) = crate::handlers::policy::deny_write(&sheet.id, req.row, req.col, false) {
        return Err(error);
    }
    // #3303 — a range-access rule that hides the caller's share role refuses the
    // write too; the role comes from the workbook grants, not from the request.
    if let Some(error) =
        crate::handlers::policy::deny_role_write(&sheet, &user_id, req.row, req.col)
    {
        return Err(error);
    }

    // #2435: refuse the cascade before mutating, avoiding stale written values.
    let index = req.worksheet_index;
    let recalc_started = std::time::Instant::now();
    // Multi-worksheet workbooks cascade across worksheets (#3203). The
    // topology is cached on the session and refreshed only for the edited
    // cell (#3704), so a keystroke does not re-parse every formula. A
    // single-worksheet workbook keeps the per-sheet fast path.
    if sheet.worksheets.len() > 1 {
        let workbook = session.lock_workbook_graph(&sheet.worksheets);
        preflight_recalc_workbook(
            &sheet.worksheets,
            workbook.as_ref(),
            index,
            &[(req.row, req.col)],
        )?;
    } else {
        // One worksheet uses its cached graph, so even the budget check does
        // not walk every cell before a keystroke (#3704).
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
        }
        preflight_recalc_with_graph(
            &sheet.worksheets[index],
            &graphs[index],
            &[(req.row, req.col)],
        )?;
    }

    let (input, formula_text, force_text) = normalize_cell_input(&req);
    // #3208 — decide the write against the authoritative version before the
    // cell is touched. A stale cursor returns the version the client missed and
    // leaves the sheet (and the register) as they were.
    let stamp = match commit_cell_write(
        &state,
        &session,
        &req.sheet_id,
        &user_id,
        CellKey::new(req.worksheet_index, req.row, req.col),
        Some(input.clone()),
        req.since,
        crate::collaboration::CommitSource::UserEdit,
    )
    .await
    {
        WriteOutcome::Applied(stamp) => stamp,
        WriteOutcome::Stale(stale) => return Err(stale_write(&stale)),
    };

    let key = format!("{},{}", req.row, req.col);
    let (value, formula, typed) = if let Some(formula_text) = formula_text {
        let result = botsheet_core::engine::evaluate_typed_in(
            &formula_text,
            &sheet.worksheets,
            req.worksheet_index,
        );
        (Some(result.display()), Some(formula_text), Some(result))
    } else if force_text {
        let typed = botsheet_core::engine::CellValue::Text(input.clone());
        (Some(input.clone()), None, Some(typed))
    } else {
        let typed = botsheet_core::engine::CellValue::parse(&input);
        (Some(input.clone()), None, Some(typed))
    };

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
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

    cell.value = value;
    cell.formula = formula;
    cell.typed = typed;

    let recalc_outcome = {
        // Refresh the cached per-sheet topology for the edited cell (#784),
        // then recalculate its dependents — across every worksheet when the
        // workbook has more than one (#3203). The outcome reports cells the
        // cap or a cycle left stale (#3202).
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
        recalc_after_edit(
            &mut sheet.worksheets,
            &mut graphs,
            index,
            &[(req.row, req.col)],
            max_recalc_cells(),
            workbook.as_mut(),
        )
    };
    let recalc_ms = recalc_started.elapsed().as_secs_f64() * 1000.0;
    sheet.updated_at = Utc::now();

    let message = Some("Cell updated".to_string());
    let response = match recalc_outcome {
        CascadeOutcome::Sheet(outcome) => {
            CellUpdateResponse::new(req.sheet_id.clone(), message, &outcome).with_seq(stamp.seq)
        }
        CascadeOutcome::Workbook(outcome) => {
            let edited_sheet = sheet
                .worksheets
                .get(index)
                .map(|worksheet| worksheet.name.clone())
                .unwrap_or_default();
            CellUpdateResponse::new_workbook(
                req.sheet_id.clone(),
                message,
                &sheet.worksheets,
                &edited_sheet,
                &outcome,
            )
            .with_seq(stamp.seq)
        }
    };
    // #3705 — do not hold the workbook write lock while awaiting telemetry
    // or the collaboration broadcast: another editor's request and the peers'
    // fan-out no longer queue behind this request's bookkeeping. Telemetry is
    // detached like the paste path already does.
    drop(sheet);
    let metrics = Arc::clone(&state.metrics_collector);
    tokio::spawn(async move {
        record_office_recalc_optional(Some(metrics.as_ref()), recalc_ms, "sheet").await;
    });

    broadcast_sheet_change(
        &req.sheet_id,
        &user_id,
        &resolve_user_name(user.as_deref())?,
        req.row,
        req.col,
        &input,
        req.worksheet_index,
        stamp.seq,
    )
    .await;

    Ok(Json(response))
}

// Toolbar requests are sparse patches. Updating a selection must preserve
// each cell's own formatting, including styles imported from a workbook.
fn apply_style_patch(current: &mut CellStyle, patch: &CellStyle) {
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

#[cfg(test)]
#[path = "cell_ops_tests.rs"]
mod cell_ops_tests;
