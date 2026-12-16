//! Pivot commit orchestration and persistence (#4216).
//!
//! Preview never reaches this module. Insert/update/refresh mutate a working
//! workbook, persist it, and restore the original in-memory copy on save
//! failure.

use super::aggregate::AggregatedPivot;
use super::build::build_pivot_worksheet;
use super::commit_support::{
    failure, find_pivot_destination, find_worksheet_by_destination, parse_destination,
    pivot_error_save, shifted_cells, source_is_still_bound, unique_sheet_name,
};
use super::commit_write::{placed_location, write_existing_pivot, ExistingPivotWrite};
use super::definition::data_bounds;
use super::resolve::{PivotFailure, PivotPlan};
use crate::state::{save_sheet_to_drive, SheetState};
use crate::types::{PivotRequest, PivotTable, Spreadsheet};
use botsheet_core::sessions::SheetSession;
use axum::http::StatusCode;
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;

pub(super) struct CommitOutcome {
    pub(super) worksheet_index: usize,
    pub(super) worksheet_name: String,
    pub(super) location: String,
    pub(super) pivot_id: String,
    pub(super) pivot_name: String,
    pub(super) pivot: PivotTable,
    pub(super) sheet: Spreadsheet,
    pub(super) deleted: bool,
}

pub(super) async fn persist_commit(
    state: &Arc<SheetState>,
    user_id: &str,
    session: &Arc<SheetSession>,
    original: Spreadsheet,
    snapshot: Spreadsheet,
) -> Result<(), PivotFailure> {
    match save_sheet_to_drive(state, user_id, &snapshot).await {
        Ok(outcome) => {
            crate::handlers::save_report::log_write_back(&snapshot.id, &outcome);
            Ok(())
        }
        Err(error) => {
            let mut guard = session.sheet.write().await;
            *guard = original;
            Err(pivot_error_save(error))
        }
    }
}

pub(super) fn outcome_from_sheet(
    req_pivot_id: &str,
    sheet: Spreadsheet,
    worksheet_index: usize,
    worksheet_name: String,
    location: String,
    pivot: PivotTable,
    deleted: bool,
) -> CommitOutcome {
    let pivot_id = if !req_pivot_id.trim().is_empty() {
        req_pivot_id.trim().to_string()
    } else {
        format!("pivot:{worksheet_index}:{}", pivot.name)
    };
    let pivot_name = pivot.name.clone();
    CommitOutcome {
        worksheet_index,
        worksheet_name,
        location,
        pivot_id,
        pivot_name,
        pivot,
        sheet,
        deleted,
    }
}

pub(super) async fn commit_pivot(
    state: &Arc<SheetState>,
    user_id: &str,
    session: &Arc<SheetSession>,
    mode: &str,
    req: &PivotRequest,
    plan: PivotPlan,
    aggregated: AggregatedPivot,
) -> Result<CommitOutcome, PivotFailure> {
    let destination = parse_destination(req);
    let preserve_formatting = req.preserve_formatting.unwrap_or(true);
    let mut sheet_w = session.sheet.write().await;
    if !source_is_still_bound(&sheet_w, &plan) {
        return Err((
            StatusCode::CONFLICT,
            axum::Json(json!({
                "error": "pivot_source_changed",
                "code": "pivot_source_changed",
            })),
        ));
    }
    let original = sheet_w.clone();
    let built = build_pivot_worksheet(&aggregated, &plan.value_specs, &plan.row_label);
    let built_bounds = data_bounds(&built).unwrap_or((0, 0, 0, 0));
    let start = botsheet_core::formulas::refs::parse_cell_ref(
        if destination.start_cell.trim().is_empty() {
            "A1"
        } else {
            destination.start_cell.trim()
        },
    )
    .ok_or_else(|| {
        failure(
            StatusCode::BAD_REQUEST,
            "pivot_bad_location",
            format!("Invalid start cell '{}'", destination.start_cell),
        )
    })?;
    let (start_row, start_col) = start;
    let location = placed_location(start_row, start_col, built_bounds.2, built_bounds.3);
    let cells = shifted_cells(&built, start_row, start_col);
    let requested_name = req.name.as_deref().unwrap_or("").trim().to_string();

    let local: Result<(usize, String, String, PivotTable), PivotFailure> = (|| {
        match mode {
            "update" | "refresh" => {
                let target = find_pivot_destination(&sheet_w, req, &destination).ok_or_else(
                    || {
                        failure(
                            StatusCode::NOT_FOUND,
                            "pivot_destination_missing",
                            "The saved pivot worksheet is no longer available".to_string(),
                        )
                    },
                )?;
                let fallback_cache_id = sheet_w
                    .worksheets
                    .iter()
                    .flat_map(|worksheet| worksheet.pivots.iter().flatten())
                    .count() as u32
                    + 1;
                let (destination_name, pivot) = write_existing_pivot(ExistingPivotWrite {
                    sheet: &mut sheet_w,
                    target,
                    plan: &plan,
                    location: &location,
                    cells,
                    requested_name: &requested_name,
                    preserve_formatting,
                    overwrite: destination.overwrite,
                    pivot_id: &req.pivot_id,
                    replace_existing: true,
                    rename_sheet: mode == "update",
                    fallback_cache_id,
                })?;
                Ok((target, destination_name, location, pivot))
            }
            "insert" => {
                if !req.pivot_id.trim().is_empty() {
                    if let Some(existing) = find_pivot_destination(&sheet_w, req, &destination) {
                        let has_pivot = sheet_w.worksheets[existing]
                            .pivots
                            .as_ref()
                            .map(|pivots| !pivots.is_empty())
                            .unwrap_or(false);
                        if has_pivot {
                            let fallback_cache_id = sheet_w
                                .worksheets
                                .iter()
                                .flat_map(|worksheet| worksheet.pivots.iter().flatten())
                                .count() as u32
                                + 1;
                            let (destination_name, pivot) =
                                write_existing_pivot(ExistingPivotWrite {
                                    sheet: &mut sheet_w,
                                    target: existing,
                                    plan: &plan,
                                    location: &location,
                                    cells,
                                    requested_name: &requested_name,
                                    preserve_formatting,
                                    overwrite: destination.overwrite,
                                    pivot_id: &req.pivot_id,
                                    replace_existing: true,
                                    rename_sheet: false,
                                    fallback_cache_id,
                                })?;
                            return Ok((existing, destination_name, location, pivot));
                        }
                    }
                }
                if destination.kind.as_deref() == Some("existing") {
                    let target = find_worksheet_by_destination(&sheet_w, &destination)
                        .ok_or_else(|| {
                            failure(
                                StatusCode::NOT_FOUND,
                                "pivot_destination_missing",
                                "The destination worksheet is no longer available".to_string(),
                            )
                        })?;
                    let fallback_cache_id = sheet_w
                        .worksheets
                        .iter()
                        .flat_map(|worksheet| worksheet.pivots.iter().flatten())
                        .count() as u32
                        + 1;
                    let (destination_name, pivot) = write_existing_pivot(ExistingPivotWrite {
                        sheet: &mut sheet_w,
                        target,
                        plan: &plan,
                        location: &location,
                        cells,
                        requested_name: &requested_name,
                        preserve_formatting,
                        overwrite: destination.overwrite,
                        pivot_id: &req.pivot_id,
                        replace_existing: false,
                        rename_sheet: false,
                        fallback_cache_id,
                    })?;
                    return Ok((target, destination_name, location, pivot));
                }
                let sheet_name = unique_sheet_name(&sheet_w, &requested_name)?;
                let target = sheet_w.worksheets.len();
                let cache_id = sheet_w
                    .worksheets
                    .iter()
                    .flat_map(|worksheet| worksheet.pivots.iter().flatten())
                    .count() as u32
                    + 1;
                let pivot_name = if requested_name.is_empty() {
                    sheet_name.clone()
                } else {
                    requested_name
                };
                let pivot = build_saved_pivot_for_new(
                    &pivot_name,
                    cache_id,
                    target,
                    &sheet_name,
                    &location,
                    &plan,
                );
                let mut worksheet = built;
                worksheet.name = sheet_name.clone();
                worksheet.data.clear();
                for (key, cell) in cells {
                    worksheet.data.insert(key, cell);
                }
                worksheet.pivots = Some(vec![pivot.clone()]);
                sheet_w.worksheets.push(worksheet);
                Ok((target, sheet_name, location, pivot))
            }
            _ => Err(failure(
                StatusCode::BAD_REQUEST,
                "pivot_invalid_mode",
                format!("Unsupported pivot mode '{mode}'"),
            )),
        }
    })();
    let (worksheet_index, worksheet_name, location, pivot) = match local {
        Ok(value) => value,
        Err(error) => {
            *sheet_w = original;
            return Err(error);
        }
    };
    sheet_w.updated_at = Utc::now();
    let snapshot = sheet_w.clone();
    drop(sheet_w);
    persist_commit(state, user_id, session, original, snapshot.clone()).await?;
    Ok(outcome_from_sheet(
        &req.pivot_id,
        snapshot,
        worksheet_index,
        worksheet_name,
        location,
        pivot,
        false,
    ))
}

fn build_saved_pivot_for_new(
    name: &str,
    cache_id: u32,
    target: usize,
    sheet_name: &str,
    location: &str,
    plan: &PivotPlan,
) -> PivotTable {
    super::definition::build_saved_pivot(
        name,
        cache_id,
        target,
        sheet_name,
        location,
        plan,
        &plan.value_specs,
    )
}

#[cfg(test)]
#[path = "pivot_commit_tests.rs"]
mod tests;
