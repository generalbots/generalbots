mod aggregate;
mod build;
mod helpers;

use crate::auth::{resolve_user_id, SheetUser};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botsheet_core::state::SheetState;
use botsheet_core::types::{PivotRequest, PivotResult, Spreadsheet, Worksheet};
use serde_json::{json, Map, Value};
use std::sync::Arc;

use aggregate::{Aggregation, ObservedValue, PivotAggregator};
use build::build_pivot_worksheet;
use helpers::{
    cell_to_observation, cell_to_string, collect_field_index, parse_range,
};

/// One requested value measure: its source column, display field and
/// normalized aggregation token (#4213).
#[derive(Debug, Clone)]
pub(super) struct ValueSpec {
    pub(super) column: u32,
    pub(super) field: String,
    pub(super) aggregation: String,
}

/// Resolve the worksheet that owns the pivot's `source_range`.
///
/// A selector is mandatory once a workbook has more than one tab: silently
/// falling back to tab 0 is what made a pivot started on "Actual" read "Plan"
/// (#3788). The captured name guards a tab that moved or was renamed between
/// opening the dialog and pressing Run.
fn resolve_worksheet<'a>(
    sheet: &'a Spreadsheet,
    requested_index: Option<usize>,
    requested_name: Option<&str>,
) -> Result<(usize, &'a Worksheet), (StatusCode, Json<Value>)> {
    let worksheet_count = sheet.worksheets.len();
    if worksheet_count == 0 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Sheet has no worksheets" })),
        ));
    }
    let index = match requested_index {
        Some(index) => index,
        None if worksheet_count == 1 => 0,
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": "worksheet_index is required when the workbook has more than one worksheet",
                    "code": "pivot_source_required",
                    "worksheets": worksheet_count,
                })),
            ));
        }
    };
    let worksheet = match sheet.worksheets.get(index) {
        Some(worksheet) => worksheet,
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": format!(
                        "worksheet_index {index} is out of range; the workbook has {worksheet_count} worksheets"
                    ),
                    "code": "pivot_source_out_of_range",
                    "worksheets": worksheet_count,
                })),
            ));
        }
    };
    if let Some(expected) = requested_name.map(str::trim).filter(|name| !name.is_empty()) {
        if worksheet.name.as_str() != expected {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "pivot_source_changed",
                    "code": "pivot_source_changed",
                    "worksheet": worksheet.name.as_str(),
                })),
            ));
        }
    }
    Ok((index, worksheet))
}

/// Serialize one measure's finalized total. `None` (an empty numeric group)
/// stays `null`, distinct from a measured zero.
fn measure_value(value: Option<f64>) -> Value {
    match value {
        Some(value) => json!(value),
        None => Value::Null,
    }
}

fn measure_values(values: &[Option<f64>]) -> Value {
    Value::Array(values.iter().copied().map(measure_value).collect())
}

/// Single-measure totals keep the historical scalar shape; multiple measures
/// become arrays in request order so unlike units are never added together.
fn totals_value(values: &[Option<f64>]) -> Value {
    if values.len() == 1 {
        measure_value(values[0])
    } else {
        measure_values(values)
    }
}

pub async fn handle_pivot(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PivotRequest>,
) -> Result<Json<PivotResult>, (StatusCode, Json<Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    if req.sheet_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing sheet_id/file_id for pivot" })),
        ));
    }
    let session = state
        .sessions
        .get_or_load(&state, &user_id, req.sheet_id.trim())
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({ "error": e }))))?;
    let sheet = session.sheet.read().await.clone();

    let (worksheet_index, worksheet) =
        resolve_worksheet(&sheet, req.worksheet_index, req.worksheet_name.as_deref())?;

    let (r1, c1, r2, c2) = match req
        .source_range
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(parse_range)
    {
        Some(b) => b,
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Invalid or missing source_range (e.g. A1:D100)" })),
            ));
        }
    };

    if r2.saturating_sub(r1) < 1 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                json!({ "error": "source_range must include at least a header row and one data row" }),
            ),
        ));
    }

    let field_index = collect_field_index(r1, c1, c2, &worksheet.data);
    let resolve = |name: &str| -> Result<u32, (StatusCode, Json<Value>)> {
        field_index.get(name).copied().ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("Unknown field: {name}") })),
            )
        })
    };

    let row_cols: Vec<u32> = req
        .rows
        .iter()
        .map(|f| resolve(f))
        .collect::<Result<Vec<_>, _>>()?;
    let col_cols: Vec<u32> = req
        .cols
        .iter()
        .map(|f| resolve(f))
        .collect::<Result<Vec<_>, _>>()?;
    let value_specs: Vec<ValueSpec> = req
        .values
        .iter()
        .map(|p| {
            Ok(ValueSpec {
                column: resolve(&p.field)?,
                field: p.field.clone(),
                aggregation: p.agg.to_uppercase(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if value_specs.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                json!({ "error": "Pivot requires at least one value field (e.g. values:[{\"field\":\"Amount\",\"agg\":\"SUM\"}])" }),
            ),
        ));
    }

    let mut aggregations = Vec::with_capacity(value_specs.len());
    for spec in &value_specs {
        match Aggregation::parse(&spec.aggregation) {
            Some(aggregation) => aggregations.push(aggregation),
            None => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": format!(
                            "Unsupported aggregation '{}' for field '{}'; use SUM, COUNT, COUNT_NUMBERS, AVG, MIN or MAX",
                            spec.aggregation, spec.field
                        ),
                        "code": "pivot_unsupported_aggregation",
                        "field": spec.field,
                        "agg": spec.aggregation,
                    })),
                ));
            }
        }
    }

    let row_label = if req.rows.is_empty() {
        value_specs
            .first()
            .map(|spec| spec.field.clone())
            .unwrap_or_else(|| "Row".to_string())
    } else {
        req.rows.join(" / ")
    };

    let mut aggregator = PivotAggregator::new(value_specs.len());

    for r in (r1 + 1)..=r2 {
        let row_key = if row_cols.is_empty() {
            None
        } else {
            let parts: Vec<String> = row_cols
                .iter()
                .map(|c| cell_to_string(worksheet.data.get(&format!("{r},{c}"))))
                .collect();
            Some(parts.join("\x00"))
        };
        let col_key = if col_cols.is_empty() {
            None
        } else {
            let parts: Vec<String> = col_cols
                .iter()
                .map(|c| cell_to_string(worksheet.data.get(&format!("{r},{c}"))))
                .collect();
            Some(parts.join("\x00"))
        };

        let observed: Vec<ObservedValue> = value_specs
            .iter()
            .map(|spec| {
                cell_to_observation(worksheet.data.get(&format!("{r},{}", spec.column)))
            })
            .collect();
        aggregator.observe(row_key, col_key, &observed);
    }

    let aggregated = aggregator.finish(&aggregations);

    let mut cells: Map<String, Value> = Map::new();
    for ((row_key, col_key), values) in &aggregated.cells {
        for (index, value) in values.iter().enumerate() {
            let key = format!("{row_key}\x00{col_key}\x00{index}");
            cells.insert(key, measure_value(*value));
        }
    }

    let mut row_totals: Map<String, Value> = Map::new();
    for row_key in &aggregated.row_keys {
        if let Some(values) = aggregated.row_totals.get(row_key) {
            row_totals.insert(row_key.clone(), totals_value(values));
        }
    }
    let mut col_totals: Map<String, Value> = Map::new();
    for col_key in &aggregated.col_keys {
        if let Some(values) = aggregated.col_totals.get(col_key) {
            col_totals.insert(col_key.clone(), totals_value(values));
        }
    }

    let value_metadata: Vec<Value> = value_specs
        .iter()
        .map(|spec| json!({ "field": spec.field, "agg": spec.aggregation }))
        .collect();
    let result = json!({
        "rowKeys": &aggregated.row_keys,
        "colKeys": &aggregated.col_keys,
        "rowLabel": &row_label,
        "rowFields": &req.rows,
        "colFields": &req.cols,
        "values": value_metadata,
        "cells": cells,
        "rowTotals": row_totals,
        "colTotals": col_totals,
        "grandTotal": totals_value(&aggregated.grand_totals),
    });

    // Materialize the pivot as a second worksheet so it appears as its own tab
    // in the UI (UAT SHEET-05: "pivot table is created on a second tab").
    let pivot_ws = build_pivot_worksheet(&aggregated, &value_specs, &row_label);
    {
        let mut sheet_w = session.sheet.write().await;
        // #3788 — the tab can be renamed, removed or reordered between the
        // read that fed these totals and this commit. Re-resolve the bound
        // worksheet before appending: a changed source is never persisted.
        let still_bound = sheet_w
            .worksheets
            .get(worksheet_index)
            .map(|current| current.name.as_str() == worksheet.name.as_str())
            .unwrap_or(false);
        if !still_bound {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "pivot_source_changed",
                    "code": "pivot_source_changed",
                })),
            ));
        }
        let mut name = "Pivot".to_string();
        if sheet_w.worksheets.iter().any(|w| w.name == name) {
            name = format!("Pivot {}", sheet_w.worksheets.len() + 1);
        }
        let mut ws = pivot_ws;
        ws.name = name;
        sheet_w.worksheets.push(ws);
        sheet_w.updated_at = chrono::Utc::now();
        let snapshot = sheet_w.clone();
        drop(sheet_w);
        match crate::state::save_sheet_to_drive(&state, &user_id, &snapshot).await {
            Ok(outcome) => {
                crate::handlers::save_report::log_write_back(&snapshot.id, &outcome);
            }
            Err(e) => {
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(
                        json!({ "error": format!("pivot saved result but failed to persist worksheet: {e}") }),
                    ),
                ));
            }
        }
    }
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "pivot_created",
        json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": worksheet_index,
            "worksheet": worksheet.name.as_str(),
        }),
    );

    Ok(Json(PivotResult { result }))
}

#[cfg(test)]
mod save_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use botsheet_core::types::{Spreadsheet, Worksheet};
    use serde_json::json;
    use std::collections::HashMap;

    fn book(names: &[&str]) -> Spreadsheet {
        let now = chrono::Utc::now();
        Spreadsheet {
            id: "book".to_string(),
            name: "Book".to_string(),
            owner_id: "owner".to_string(),
            worksheets: names
                .iter()
                .map(|name| Worksheet {
                    name: (*name).to_string(),
                    ..Worksheet::default()
                })
                .collect(),
            created_at: now,
            updated_at: now,
            named_ranges: None,
            external_links: None,
            source_bucket: None,
            source_path: None,
            source_bytes: None,
            acl: HashMap::new(),
        }
    }

    #[test]
    fn pivot_reads_the_selected_worksheet() {
        let sheet = book(&["Plan", "Actual"]);
        let (index, worksheet) =
            resolve_worksheet(&sheet, Some(1), Some("Actual")).expect("worksheet resolves");
        assert_eq!(index, 1);
        assert_eq!(worksheet.name, "Actual");
    }

    #[test]
    fn pivot_accepts_a_legacy_single_sheet_request() {
        let sheet = book(&["Plan"]);
        let (index, worksheet) = resolve_worksheet(&sheet, None, None).expect("legacy request");
        assert_eq!(index, 0);
        assert_eq!(worksheet.name, "Plan");
    }

    #[test]
    fn pivot_rejects_an_ambiguous_legacy_request() {
        let sheet = book(&["Plan", "Actual"]);
        let (_, Json(body)) = resolve_worksheet(&sheet, None, None).expect_err("ambiguous");
        assert_eq!(body["code"], "pivot_source_required");
    }

    #[test]
    fn pivot_rejects_an_out_of_range_selector() {
        let sheet = book(&["Plan", "Actual"]);
        let (_, Json(body)) = resolve_worksheet(&sheet, Some(9), None).expect_err("out of range");
        assert_eq!(body["code"], "pivot_source_out_of_range");
    }

    #[test]
    fn pivot_rejects_a_renamed_or_moved_source() {
        let sheet = book(&["Plan", "Actual revised"]);
        let (_, Json(body)) =
            resolve_worksheet(&sheet, Some(1), Some("Actual")).expect_err("stale source");
        assert_eq!(body["code"], "pivot_source_changed");
    }

    #[test]
    fn totals_keep_one_measure_scalar_and_many_measures_separate() {
        assert_eq!(totals_value(&[Some(110.0)]), json!(110.0));
        assert_eq!(totals_value(&[None]), Value::Null);
        assert_eq!(totals_value(&[Some(40.0), Some(162.5)]), json!([40.0, 162.5]));
        assert_eq!(measure_values(&[Some(10.0), None]), json!([10.0, null]));
    }
}
