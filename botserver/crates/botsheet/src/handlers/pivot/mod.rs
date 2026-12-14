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
use std::collections::BTreeSet;
use std::sync::Arc;

use build::build_pivot_worksheet;
use helpers::{cell_to_number, cell_to_string, collect_field_index, parse_range};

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
    let value_specs: Vec<(u32, String)> = req
        .values
        .iter()
        .map(|p| Ok((resolve(&p.field)?, p.agg.to_uppercase())))
        .collect::<Result<Vec<_>, _>>()?;
    if value_specs.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                json!({ "error": "Pivot requires at least one value field (e.g. values:[{\"field\":\"Amount\",\"agg\":\"SUM\"}])" }),
            ),
        ));
    }

    let mut row_keys: BTreeSet<String> = BTreeSet::new();
    let mut col_keys: BTreeSet<String> = BTreeSet::new();
    let mut group_values: std::collections::HashMap<(String, String), Vec<Vec<f64>>> =
        std::collections::HashMap::new();

    for r in (r1 + 1)..=r2 {
        let row_key = if row_cols.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = row_cols
                .iter()
                .map(|c| cell_to_string(worksheet.data.get(&format!("{r},{c}"))))
                .collect();
            parts.join("\x00")
        };
        let col_key = if col_cols.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = col_cols
                .iter()
                .map(|c| cell_to_string(worksheet.data.get(&format!("{r},{c}"))))
                .collect();
            parts.join("\x00")
        };
        row_keys.insert(row_key.clone());
        col_keys.insert(col_key.clone());

        let bucket = group_values
            .entry((row_key, col_key))
            .or_insert_with(|| vec![Vec::new(); value_specs.len()]);
        for (i, (col, _)) in value_specs.iter().enumerate() {
            if let Some(n) = cell_to_number(worksheet.data.get(&format!("{r},{col}"))) {
                bucket[i].push(n);
            }
        }
    }

    let row_keys_v: Vec<String> = row_keys.into_iter().collect();
    let col_keys_v: Vec<String> = col_keys.into_iter().collect();

    let aggregate = |vals: &[f64], agg: &str| -> Option<f64> {
        if vals.is_empty() {
            return None;
        }
        match agg {
            "SUM" => Some(vals.iter().sum()),
            "AVG" | "AVERAGE" | "MEAN" => {
                let sum: f64 = vals.iter().sum();
                Some(sum / vals.len() as f64)
            }
            "COUNT" => Some(vals.len() as f64),
            "MIN" => vals.iter().copied().reduce(f64::min),
            "MAX" => vals.iter().copied().reduce(f64::max),
            _ => Some(vals.iter().sum()),
        }
    };

    let mut cells: Map<String, Value> = Map::new();
    for ((rk, ck), values) in &group_values {
        for (i, (_, agg)) in value_specs.iter().enumerate() {
            let agg_value = aggregate(&values[i], agg);
            let key = format!("{rk}\x00{ck}\x00{i}");
            if let Some(v) = agg_value {
                cells.insert(key, json!(v));
            } else {
                cells.insert(key, Value::Null);
            }
        }
    }

    let mut row_totals: Map<String, Value> = Map::new();
    let mut col_totals: Map<String, Value> = Map::new();
    let mut grand_total: f64 = 0.0;
    for rk in &row_keys_v {
        let mut sum: f64 = 0.0;
        let mut any = false;
        for ck in &col_keys_v {
            for i in 0..value_specs.len() {
                let key = format!("{rk}\x00{ck}\x00{i}");
                if let Some(v) = cells.get(&key).and_then(Value::as_f64) {
                    sum += v;
                    any = true;
                }
            }
        }
        if any {
            row_totals.insert(rk.clone(), json!(sum));
            grand_total += sum;
        }
    }
    for ck in &col_keys_v {
        let mut sum: f64 = 0.0;
        let mut any = false;
        for rk in &row_keys_v {
            for i in 0..value_specs.len() {
                let key = format!("{rk}\x00{ck}\x00{i}");
                if let Some(v) = cells.get(&key).and_then(Value::as_f64) {
                    sum += v;
                    any = true;
                }
            }
        }
        if any {
            col_totals.insert(ck.clone(), json!(sum));
        }
    }

    let result = json!({
        "rowKeys": row_keys_v,
        "colKeys": col_keys_v,
        "cells": cells,
        "rowTotals": row_totals,
        "colTotals": col_totals,
        "grandTotal": grand_total,
    });

    // Materialize the pivot as a second worksheet so it appears as its own tab
    // in the UI (UAT SHEET-05: "pivot table is created on a second tab").
    let pivot_ws = build_pivot_worksheet(
        &row_keys_v,
        &col_keys_v,
        &value_specs,
        &cells,
        &row_totals,
        &col_totals,
        grand_total,
    );
    {
        let mut sheet_w = session.sheet.write().await;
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
mod tests {
    use super::*;
    use botsheet_core::types::{Spreadsheet, Worksheet};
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
}
