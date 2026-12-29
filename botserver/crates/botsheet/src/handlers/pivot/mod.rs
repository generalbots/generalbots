mod aggregate;
mod build;
mod commit;
mod commit_delete;
mod commit_support;
mod commit_write;
mod compute;
mod definition;
mod filter;
mod helpers;
mod resolve;

use crate::auth::{resolve_user_id, SheetUser};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botsheet_core::state::SheetState;
use botsheet_core::types::{PivotRequest, Spreadsheet, Worksheet};
use serde_json::{json, Map, Value};
use std::sync::Arc;

use aggregate::AggregatedPivot;
use compute::compute_plan;
use resolve::{resolve_plan, PivotFailure, PivotPlan};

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
) -> Result<(usize, &'a Worksheet), PivotFailure> {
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

fn result_json(plan: &PivotPlan, aggregated: &AggregatedPivot) -> Value {
    let mut cells: Map<String, Value> = Map::new();
    for ((row_key, col_key), values) in &aggregated.cells {
        for (index, value) in values.iter().enumerate() {
            cells.insert(
                format!("{row_key}\u{0000}{col_key}\u{0000}{index}"),
                measure_value(*value),
            );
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
    let value_metadata: Vec<Value> = plan
        .value_specs
        .iter()
        .enumerate()
        .map(|(index, spec)| {
            json!({
                "field": spec.field,
                "agg": spec.aggregation,
                "format": plan.value_formats.get(index).map(String::as_str).unwrap_or("general"),
            })
        })
        .collect();
    let filters: Vec<Value> = plan
        .filters
        .iter()
        .map(|filter| {
            json!({
                "field": filter.field,
                "operator": filter.operator,
                "values": filter.values,
            })
        })
        .collect();
    json!({
        "rowKeys": &aggregated.row_keys,
        "colKeys": &aggregated.col_keys,
        "rowLabel": &plan.row_label,
        "rowFields": plan.row_cols.iter().map(|field| field.name.clone()).collect::<Vec<_>>(),
        "colFields": plan.col_cols.iter().map(|field| field.name.clone()).collect::<Vec<_>>(),
        "values": value_metadata,
        "filters": filters,
        "cells": cells,
        "rowTotals": row_totals,
        "colTotals": col_totals,
        "grandTotal": totals_value(&aggregated.grand_totals),
    })
}

fn preview_json(result: Value, plan: &PivotPlan) -> Value {
    json!({
        "result": result,
        "preview": true,
        "persisted": false,
        "committed": false,
        "save_outcome": "preview",
        "worksheet_index": plan.worksheet_index,
        "worksheet_name": plan.worksheet_name,
        "native_persistence": true,
        "pivot_persistence": "native",
    })
}

fn committed_json(outcome: commit::CommitOutcome, result: Value) -> Value {
    let destination_type = if outcome.deleted { "removed" } else { "existing" };
    json!({
        "result": result,
        "pivot_id": &outcome.pivot_id,
        "pivot_name": &outcome.pivot_name,
        "worksheet_index": outcome.worksheet_index,
        "worksheet_name": &outcome.worksheet_name,
        "location": &outcome.location,
        "destination": {
            "type": destination_type,
            "worksheet_index": outcome.worksheet_index,
            "worksheet_name": &outcome.worksheet_name,
            "index": outcome.worksheet_index,
            "name": &outcome.worksheet_name,
            "location": &outcome.location,
            "start_cell": outcome.location.split(':').next().unwrap_or("A1"),
        },
        "committed_sheet": {
            "index": outcome.worksheet_index,
            "name": &outcome.worksheet_name,
            "location": &outcome.location,
        },
        "pivot": {
            "id": &outcome.pivot_id,
            "name": &outcome.pivot_name,
            "worksheet_index": outcome.worksheet_index,
            "worksheet_name": &outcome.worksheet_name,
            "location": &outcome.location,
            "source": &outcome.pivot.source,
            "fields": &outcome.pivot.fields,
        },
        "save_outcome": if outcome.deleted { "deleted" } else { "saved" },
        "persisted": true,
        "committed": true,
        "deleted": outcome.deleted,
        "native_persistence": true,
        "persistence": "native",
        "pivot_persistence": "native",
        "sheet": &outcome.sheet,
    })
}

pub async fn handle_pivot(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(mut req): Json<PivotRequest>,
) -> Result<Json<Value>, PivotFailure> {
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

    let raw_mode = if !req.mode.trim().is_empty() {
        req.mode.trim()
    } else {
        req.action.as_deref().unwrap_or("").trim()
    };
    let mut mode = raw_mode.to_ascii_lowercase();
    let is_preview = mode == "preview"
        || (req.preview && !req.commit && mode.is_empty());

    if mode == "delete" {
        let outcome = commit_delete::delete_pivot(&state, &user_id, &session, &req).await?;
        state.sessions.record(
            &session,
            &state,
            &user_id,
            "pivot_deleted",
            json!({
                "sheet_id": req.sheet_id,
                "worksheet_index": outcome.worksheet_index,
                "worksheet": outcome.worksheet_name,
            }),
        );
        return Ok(Json(committed_json(outcome, json!({}))));
    }

    if matches!(mode.as_str(), "update" | "refresh") {
        commit_support::hydrate_saved_pivot_request(&sheet, &mut req);
    }
    let (worksheet_index, worksheet) =
        resolve_worksheet(&sheet, req.worksheet_index, req.worksheet_name.as_deref())?;
    let plan = resolve_plan(&req, worksheet_index, &worksheet.name, worksheet)?;
    let aggregated = compute_plan(&plan, worksheet);
    let result = result_json(&plan, &aggregated);

    if is_preview {
        return Ok(Json(preview_json(result, &plan)));
    }
    if mode.is_empty() {
        mode = "insert".to_string();
    }
    if !matches!(mode.as_str(), "insert" | "update" | "refresh") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": format!("Unsupported pivot mode '{mode}'"),
                "code": "pivot_invalid_mode",
            })),
        ));
    }

    let outcome = commit::commit_pivot(
        &state,
        &user_id,
        &session,
        &mode,
        &req,
        plan,
        aggregated,
    )
    .await?;
    let event = match mode.as_str() {
        "update" => "pivot_updated",
        "refresh" => "pivot_refreshed",
        _ => "pivot_created",
    };
    state.sessions.record(
        &session,
        &state,
        &user_id,
        event,
        json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": outcome.worksheet_index,
            "worksheet": outcome.worksheet_name,
            "pivot_id": outcome.pivot_id,
        }),
    );
    Ok(Json(committed_json(outcome, result)))
}

#[cfg(test)]
mod pivot_range_tests;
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

    #[test]
    fn preview_does_not_persist_or_commit() {
        let result = json!({ "grandTotal": 90.0 });
        let plans = PivotPlan {
            worksheet_index: 0,
            worksheet_name: "Sheet1".to_string(),
            source_range: "A1:D4".to_string(),
            bounds: (0, 0, 3, 3),
            row_cols: Vec::new(),
            col_cols: Vec::new(),
            value_specs: Vec::new(),
            aggregations: Vec::new(),
            value_formats: Vec::new(),
            filters: Vec::new(),
            row_label: "Region".to_string(),
            options: super::resolve::PivotOptions::default(),
        };
        let body = preview_json(result, &plans);
        assert_eq!(body["preview"], json!(true));
        assert_eq!(body["persisted"], json!(false));
        assert_eq!(body["committed"], json!(false));
        assert_eq!(body["result"]["grandTotal"], json!(90.0));
    }
}
