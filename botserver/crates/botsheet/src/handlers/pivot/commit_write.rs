//! Writes a computed pivot matrix into an existing worksheet (#4216).

use super::commit_support::{
    cell_in_rect, cell_is_populated, clear_rect, failure, preserve_cell_metadata,
};
use super::definition::{build_saved_pivot, location_ref};
use super::helpers::parse_range;
use super::resolve::{PivotFailure, PivotPlan};
use crate::types::{CellData, PivotTable, Spreadsheet};
use axum::http::StatusCode;

pub(super) struct ExistingPivotWrite<'a> {
    pub(super) sheet: &'a mut Spreadsheet,
    pub(super) target: usize,
    pub(super) plan: &'a PivotPlan,
    pub(super) location: &'a str,
    pub(super) cells: Vec<(String, CellData)>,
    pub(super) requested_name: &'a str,
    pub(super) preserve_formatting: bool,
    pub(super) overwrite: bool,
    pub(super) pivot_id: &'a str,
    pub(super) replace_existing: bool,
    pub(super) rename_sheet: bool,
    pub(super) fallback_cache_id: u32,
}

pub(super) fn write_existing_pivot(
    write: ExistingPivotWrite<'_>,
) -> Result<(String, PivotTable), PivotFailure> {
    let ExistingPivotWrite {
        sheet,
        target,
        plan,
        location,
        cells,
        requested_name,
        preserve_formatting,
        overwrite,
        pivot_id,
        replace_existing,
        rename_sheet,
        fallback_cache_id,
    } = write;
    if target >= sheet.worksheets.len() {
        return Err(failure(
            StatusCode::NOT_FOUND,
            "pivot_destination_missing",
            "The destination worksheet is no longer available".to_string(),
        ));
    }
    let pivot_index = if replace_existing {
        let pivots = sheet.worksheets[target].pivots.as_ref();
        pivots.and_then(|list| {
            list.iter()
                .position(|pivot| {
                    !pivot_id.is_empty()
                        && (pivot.name == pivot_id || pivot_id.ends_with(&pivot.name))
                })
                .or_else(|| if list.is_empty() { None } else { Some(0) })
        })
    } else {
        None
    };
    let old_pivot = pivot_index.and_then(|index| {
        sheet.worksheets[target]
            .pivots
            .as_ref()
            .and_then(|pivots| pivots.get(index).cloned())
    });
    let old_rect = old_pivot
        .as_ref()
        .and_then(|pivot| pivot.location.as_deref())
        .and_then(parse_range);
    let overlap = cells.iter().any(|(key, _)| {
        !cell_in_rect(key, old_rect)
            && sheet.worksheets[target]
                .data
                .get(key)
                .map(cell_is_populated)
                .unwrap_or(false)
    });
    if overlap && !overwrite {
        return Err(failure(
            StatusCode::CONFLICT,
            "pivot_overwrite_required",
            "The destination contains data; enable overwrite first".to_string(),
        ));
    }
    if rename_sheet
        && !requested_name.is_empty()
        && target != plan.worksheet_index
        && !sheet.worksheets[target]
            .name
            .eq_ignore_ascii_case(requested_name)
    {
        let duplicate = sheet
            .worksheets
            .iter()
            .enumerate()
            .any(|(index, worksheet)| {
                index != target && worksheet.name.eq_ignore_ascii_case(requested_name)
            });
        if duplicate {
            return Err(failure(
                StatusCode::CONFLICT,
                "pivot_destination_exists",
                format!("A worksheet named '{requested_name}' already exists"),
            ));
        }
        sheet.worksheets[target].name = requested_name.to_string();
    }
    let old_cells = sheet.worksheets[target].data.clone();
    if let Some(rect) = old_rect {
        clear_rect(&mut sheet.worksheets[target], rect);
    }
    for (key, mut cell) in cells {
        preserve_cell_metadata(&mut cell, old_cells.get(&key), preserve_formatting);
        sheet.worksheets[target].data.insert(key, cell);
    }
    let destination_name = sheet.worksheets[target].name.clone();
    let cache_id = old_pivot
        .as_ref()
        .and_then(|pivot| pivot.source.cache_id)
        .unwrap_or(fallback_cache_id);
    let pivot_name = if !requested_name.is_empty() {
        requested_name.to_string()
    } else {
        old_pivot
            .as_ref()
            .map(|pivot| pivot.name.clone())
            .unwrap_or_else(|| format!("PivotTable{cache_id}"))
    };
    let pivot = build_saved_pivot(
        &pivot_name,
        cache_id,
        target,
        &destination_name,
        location,
        plan,
        &plan.value_specs,
    );
    let worksheet = &mut sheet.worksheets[target];
    let pivots = worksheet.pivots.get_or_insert_with(Vec::new);
    match pivot_index {
        Some(index) if index < pivots.len() => pivots[index] = pivot.clone(),
        _ => pivots.push(pivot.clone()),
    }
    Ok((destination_name, pivot))
}

/// Location range for a built matrix placed at `start_row/start_col`.
pub(super) fn placed_location(
    start_row: u32,
    start_col: u32,
    max_row: u32,
    max_col: u32,
) -> String {
    location_ref(
        start_row,
        start_col,
        start_row + max_row,
        start_col + max_col,
    )
}
