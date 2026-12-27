//! Chart create/delete mutations.
//!
//! Workbook ids (including `current`/`loading`) resolve through the shared
//! `resolve_sheet_id` session loader in `charts_persist`.

use super::charts_model::{
    apply_definition_edit, apply_definition_position, apply_label_update, datasets_from_resolved,
    definition_from_resolved, resolve_label_update, resolved_from_series_config,
};
use super::charts_persist::{load_chart_session, persist_chart_mutation, HandlerError};
use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::storage::chart_read::resolve_chart_data;
use crate::types::{
    ChartConfig, ChartPosition, ChartRequest, DeleteChartRequest, MoveChartRequest,
    SaveResponse, UpdateChartRequest,
};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

pub async fn handle_create_chart(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(mut req): Json<ChartRequest>,
) -> Result<Json<SaveResponse>, HandlerError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let (session, resolved_sheet_id) =
        load_chart_session(&state, &user_id, &req.sheet_id).await?;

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

    let original = sheet.clone();
    let mut options = req.options.take().unwrap_or_default();
    let series_config = req.series_config.take();
    if let Some(value) = &series_config {
        options
            .extra
            .insert("seriesConfig".to_string(), value.clone());
    }
    if let Some(value) = req.analysis.take() {
        options.extra.insert("analysis".to_string(), value);
    }
    // Resolve the table before mutably borrowing the worksheet so named
    // series, categories and source-sheet references are all stored (#4214).
    let base_resolved = resolve_chart_data(
        &req.data_range,
        req.label_range.as_deref(),
        req.worksheet_index,
        &sheet.worksheets,
    );
    let custom_resolved = series_config.as_ref().and_then(|value| {
        resolved_from_series_config(
            value,
            &base_resolved,
            req.label_range.as_deref(),
            req.worksheet_index,
            &sheet.worksheets,
        )
    });
    let resolved = custom_resolved.unwrap_or(base_resolved);
    let datasets = datasets_from_resolved(&resolved, &[]);
    let title = req.title.unwrap_or_else(|| "Chart".to_string());
    let position = req.position.unwrap_or_else(|| {
        let (row, col) = req
            .anchor
            .as_deref()
            .and_then(botsheet_core::formulas::refs::parse_cell_ref)
            .unwrap_or((0, 5));
        ChartPosition {
            row,
            col,
            width: 400,
            height: 300,
        }
    });
    let part_index = sheet
        .worksheets
        .iter()
        .flat_map(|worksheet| worksheet.charts.iter().flatten())
        .count()
        + 1;
    let definition = definition_from_resolved(
        &req.chart_type,
        &title,
        &position,
        &resolved,
        part_index,
    );
    let chart = ChartConfig {
        id: Uuid::new_v4().to_string(),
        chart_type: req.chart_type,
        title,
        data_range: req.data_range,
        label_range: resolved
            .series
            .first()
            .and_then(|series| series.categories_ref.clone())
            .or_else(|| req.label_range.clone())
            .unwrap_or_default(),
        position,
        options,
        datasets,
        labels: resolved.labels,
        definition: Some(definition),
    };

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let charts = worksheet.charts.get_or_insert_with(Vec::new);
    charts.push(chart);

    sheet.updated_at = Utc::now();
    let snapshot = sheet.clone();
    drop(sheet);
    persist_chart_mutation(&state, &user_id, &session, original, snapshot).await?;
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": resolved_sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: resolved_sheet_id,
        success: true,
        message: Some("Chart created".to_string()),
    }))
}

/// #2026 — persist a chart's position after a drag or resize.
pub async fn handle_move_chart(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<MoveChartRequest>,
) -> Result<Json<SaveResponse>, HandlerError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let (session, resolved_sheet_id) =
        load_chart_session(&state, &user_id, &req.sheet_id).await?;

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

    let original = sheet.clone();
    let position = req.position.clone();
    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let mut found = false;
    if let Some(ref mut charts) = worksheet.charts {
        for chart in charts.iter_mut() {
            if chart.id == req.chart_id {
                chart.position = position.clone();
                if let Some(definition) = chart.definition.as_mut() {
                    apply_definition_position(definition, &position);
                }
                found = true;
                break;
            }
        }
    }
    if !found {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Chart not found" })),
        ));
    }

    sheet.updated_at = Utc::now();
    let snapshot = sheet.clone();
    drop(sheet);
    persist_chart_mutation(&state, &user_id, &session, original, snapshot).await?;
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": resolved_sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: resolved_sheet_id,
        success: true,
        message: Some("Chart moved".to_string()),
    }))
}

/// SHEET-01 step 4 — edit a chart in place: type, title and source range.
/// Re-resolves the datasets only when the range actually changes, and keeps
/// imported series metadata, source-sheet references and Excel bindings (part,
/// drawing, anchor, passthrough) on every edit (#4214).
pub async fn handle_update_chart(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(mut req): Json<UpdateChartRequest>,
) -> Result<Json<SaveResponse>, HandlerError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let (session, resolved_sheet_id) =
        load_chart_session(&state, &user_id, &req.sheet_id).await?;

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

    let incoming_options = req.options.take();
    let incoming_series_config = req.series_config.take();
    let incoming_analysis = req.analysis.take();
    let original = sheet.clone();
    let existing = sheet.worksheets[req.worksheet_index]
        .charts
        .as_ref()
        .and_then(|charts| charts.iter().find(|chart| chart.id == req.chart_id));
    let Some(existing) = existing else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Chart not found" })),
        ));
    };
    let current_data_range = existing.data_range.clone();
    let current_label_range = existing.label_range.clone();

    let data_changed = req
        .data_range
        .as_deref()
        .map(str::trim)
        .is_some_and(|range| range != current_data_range.trim());
    let label_changed = req
        .label_range
        .as_deref()
        .map(str::trim)
        .is_some_and(|range| range != current_label_range.trim());
    let has_definition_series = existing
        .definition
        .as_ref()
        .is_some_and(|definition| !definition.series.is_empty());
    let label_only_definition = label_changed && !data_changed && has_definition_series;
    let label_update = if label_only_definition {
        resolve_label_update(req.label_range.as_deref(), req.worksheet_index, &sheet.worksheets)
    } else {
        None
    };

    // Resolve any new series before taking the mutable worksheet borrow.
    let resolved = if (data_changed || label_changed) && !label_only_definition {
        let range = req
            .data_range
            .as_deref()
            .unwrap_or(&current_data_range)
            .trim()
            .to_string();
        let label_range = if label_changed {
            req.label_range.as_deref()
        } else if data_changed {
            (!current_label_range.trim().is_empty())
                .then_some(current_label_range.as_str())
        } else {
            req.label_range.as_deref()
        };
        Some(resolve_chart_data(
            &range,
            label_range,
            req.worksheet_index,
            &sheet.worksheets,
        ))
    } else {
        None
    };

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let chart = worksheet
        .charts
        .as_mut()
        .and_then(|charts| charts.iter_mut().find(|chart| chart.id == req.chart_id));
    let Some(chart) = chart else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Chart not found" })),
        ));
    };

    let req_chart_type = req.chart_type.clone();
    let req_title = req.title.clone();
    if let Some(chart_type) = req.chart_type {
        chart.chart_type = chart_type;
    }
    if let Some(title) = req.title {
        chart.title = title;
    }
    if let Some(data_range) = req.data_range {
        chart.data_range = data_range;
    }
    if label_update.is_none() {
        if let Some(label_range) = req.label_range.take() {
            chart.label_range = label_range;
        }
    }
    if let Some((labels, categories_ref)) = &label_update {
        apply_label_update(chart, labels, categories_ref.as_deref());
    }
    if let Some(resolved) = &resolved {
        let datasets = datasets_from_resolved(resolved, &chart.datasets);
        if !datasets.is_empty() {
            chart.datasets = datasets;
        }
        chart.labels = resolved.labels.clone();
        if let Some(categories_ref) = resolved
            .series
            .first()
            .and_then(|series| series.categories_ref.clone())
        {
            chart.label_range = categories_ref;
        }
    }
    if let Some(incoming) = incoming_options {
        for (key, value) in incoming.extra {
            chart.options.extra.insert(key, value);
        }
    }
    if let Some(value) = incoming_series_config {
        chart
            .options
            .extra
            .insert("seriesConfig".to_string(), value);
    }
    if let Some(value) = incoming_analysis {
        chart.options.extra.insert("analysis".to_string(), value);
    }
    if let Some(definition) = chart.definition.as_mut() {
        apply_definition_edit(
            definition,
            req_chart_type.as_deref(),
            req_title.as_deref(),
            resolved.as_ref(),
        );
    }

    sheet.updated_at = Utc::now();
    let snapshot = sheet.clone();
    drop(sheet);
    persist_chart_mutation(&state, &user_id, &session, original, snapshot).await?;
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": resolved_sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: resolved_sheet_id,
        success: true,
        message: Some("Chart updated".to_string()),
    }))
}

pub async fn handle_delete_chart(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<DeleteChartRequest>,
) -> Result<Json<SaveResponse>, HandlerError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let (session, resolved_sheet_id) =
        load_chart_session(&state, &user_id, &req.sheet_id).await?;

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

    let original = sheet.clone();
    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let mut found = false;
    if let Some(ref mut charts) = worksheet.charts {
        let before = charts.len();
        charts.retain(|chart| chart.id != req.chart_id);
        found = charts.len() != before;
    }
    if !found {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Chart not found" })),
        ));
    }

    sheet.updated_at = Utc::now();
    let snapshot = sheet.clone();
    drop(sheet);
    persist_chart_mutation(&state, &user_id, &session, original, snapshot).await?;
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": resolved_sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: resolved_sheet_id,
        success: true,
        message: Some("Chart deleted".to_string()),
    }))
}
