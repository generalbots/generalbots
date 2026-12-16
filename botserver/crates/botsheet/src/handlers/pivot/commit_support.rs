//! Shared helpers for pivot commit operations (#4216).

use super::resolve::{PivotFailure, PivotPlan};
use crate::types::{CellData, PivotRequest, Spreadsheet, Worksheet};
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
pub(super) struct DestinationSpec {
    pub(super) kind: Option<String>,
    pub(super) worksheet_index: Option<usize>,
    pub(super) worksheet_name: Option<String>,
    pub(super) start_cell: String,
    pub(super) overwrite: bool,
}

pub(super) fn failure(status: StatusCode, code: &str, message: String) -> PivotFailure {
    (status, Json(json!({ "error": message, "code": code })))
}

pub(super) fn parse_destination(req: &PivotRequest) -> DestinationSpec {
    let mut spec = DestinationSpec {
        start_cell: req
            .start_cell
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "A1".to_string()),
        overwrite: req.overwrite,
        ..DestinationSpec::default()
    };
    let value = req.destination.as_ref().or(req.target.as_ref());
    if let Some(Value::Object(map)) = value {
        spec.kind = map
            .get("type")
            .or_else(|| map.get("kind"))
            .and_then(Value::as_str)
            .map(|value| value.trim().to_ascii_lowercase());
        spec.worksheet_index = map
            .get("worksheet_index")
            .or_else(|| map.get("worksheetIndex"))
            .or_else(|| map.get("index"))
            .and_then(Value::as_u64)
            .map(|value| value as usize);
        spec.worksheet_name = map
            .get("worksheet_name")
            .or_else(|| map.get("worksheetName"))
            .or_else(|| map.get("name"))
            .and_then(Value::as_str)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        if let Some(cell) = map
            .get("start_cell")
            .or_else(|| map.get("startCell"))
            .or_else(|| map.get("location"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            spec.start_cell = cell.to_string();
        }
        if let Some(overwrite) = map.get("overwrite").and_then(Value::as_bool) {
            spec.overwrite = overwrite;
        }
    }
    spec
}

pub(super) fn find_worksheet_by_destination(
    sheet: &Spreadsheet,
    dest: &DestinationSpec,
) -> Option<usize> {
    if let Some(name) = dest
        .worksheet_name
        .as_deref()
        .filter(|name| !name.is_empty())
    {
        if let Some(index) = sheet
            .worksheets
            .iter()
            .position(|worksheet| worksheet.name.eq_ignore_ascii_case(name))
        {
            return Some(index);
        }
    }
    if let Some(index) = dest.worksheet_index {
        if index < sheet.worksheets.len() {
            if let Some(name) = dest
                .worksheet_name
                .as_deref()
                .filter(|name| !name.is_empty())
            {
                if sheet.worksheets[index].name.eq_ignore_ascii_case(name) {
                    return Some(index);
                }
                return None;
            }
            return Some(index);
        }
    }
    None
}

pub(super) fn find_pivot_destination(
    sheet: &Spreadsheet,
    req: &PivotRequest,
    dest: &DestinationSpec,
) -> Option<usize> {
    if let Some(index) = find_worksheet_by_destination(sheet, dest) {
        return Some(index);
    }
    let pivot_id = req.pivot_id.trim();
    if pivot_id.is_empty() {
        return None;
    }
    for (index, worksheet) in sheet.worksheets.iter().enumerate() {
        if let Some(pivots) = worksheet.pivots.as_ref() {
            if pivots
                .iter()
                .any(|pivot| pivot.name == pivot_id || pivot_id.ends_with(&pivot.name))
            {
                return Some(index);
            }
        }
        if format!("pivot:{index}:{}", worksheet.name) == pivot_id
            || format!("pivot:{index}") == pivot_id
        {
            return Some(index);
        }
    }
    None
}

pub(super) fn cell_is_populated(cell: &CellData) -> bool {
    match cell.typed.as_ref() {
        Some(botsheet_core::engine::value::CellValue::Empty) => false,
        Some(_) => true,
        None => cell
            .value
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false),
    }
}

pub(super) fn preserve_cell_metadata(target: &mut CellData, old: Option<&CellData>, preserve: bool) {
    if !preserve {
        return;
    }
    let Some(old) = old else {
        return;
    };
    if target.style.is_none() {
        target.style = old.style.clone();
    }
    if target.format.is_none() {
        target.format = old.format.clone();
    }
    if target.note.is_none() {
        target.note = old.note.clone();
    }
    if target.locked.is_none() {
        target.locked = old.locked.clone();
    }
}

pub(super) fn clear_rect(worksheet: &mut Worksheet, bounds: (u32, u32, u32, u32)) {
    let (r1, c1, r2, c2) = bounds;
    worksheet.data.retain(|key, _| {
        let Some((row, col)) = key.split_once(',') else {
            return true;
        };
        let (Ok(row), Ok(col)) = (row.parse::<u32>(), col.parse::<u32>()) else {
            return true;
        };
        !(row >= r1 && row <= r2 && col >= c1 && col <= c2)
    });
}

pub(super) fn shifted_cells(
    built: &Worksheet,
    start_row: u32,
    start_col: u32,
) -> Vec<(String, CellData)> {
    let mut cells = Vec::new();
    for (key, cell) in &built.data {
        let Some((row, col)) = key.split_once(',') else {
            continue;
        };
        let (Ok(row), Ok(col)) = (row.parse::<u32>(), col.parse::<u32>()) else {
            continue;
        };
        cells.push((
            format!("{},{}", start_row + row, start_col + col),
            cell.clone(),
        ));
    }
    cells
}

pub(super) fn unique_sheet_name(sheet: &Spreadsheet, requested: &str) -> Result<String, PivotFailure> {
    let trimmed = requested.trim();
    if !trimmed.is_empty() {
        if sheet
            .worksheets
            .iter()
            .any(|worksheet| worksheet.name.eq_ignore_ascii_case(trimmed))
        {
            return Err(failure(
                StatusCode::CONFLICT,
                "pivot_destination_exists",
                format!("A worksheet named '{trimmed}' already exists"),
            ));
        }
        return Ok(trimmed.to_string());
    }
    let mut index = 1usize;
    loop {
        let candidate = if index == 1 {
            "Pivot".to_string()
        } else {
            format!("Pivot {index}")
        };
        if !sheet
            .worksheets
            .iter()
            .any(|worksheet| worksheet.name.eq_ignore_ascii_case(&candidate))
        {
            return Ok(candidate);
        }
        index += 1;
    }
}

pub(super) fn source_is_still_bound(sheet: &Spreadsheet, plan: &PivotPlan) -> bool {
    sheet
        .worksheets
        .get(plan.worksheet_index)
        .map(|worksheet| worksheet.name == plan.worksheet_name)
        .unwrap_or(false)
}

pub(super) fn cell_in_rect(key: &str, rect: Option<(u32, u32, u32, u32)>) -> bool {
    let Some((r1, c1, r2, c2)) = rect else {
        return false;
    };
    let Some((row, col)) = key.split_once(',') else {
        return false;
    };
    let (Ok(row), Ok(col)) = (row.parse::<u32>(), col.parse::<u32>()) else {
        return false;
    };
    row >= r1 && row <= r2 && col >= c1 && col <= c2
}

pub(super) fn pivot_error_save(error: String) -> PivotFailure {
    failure(
        StatusCode::INTERNAL_SERVER_ERROR,
        "pivot_save_failed",
        format!("pivot could not be persisted: {error}"),
    )
}
