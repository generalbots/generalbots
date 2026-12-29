//! Server-side validation for chart create/update requests (#4204).
//!
//! Refuses malformed, reversed, single-cell, oversized or unknown-sheet ranges
//! and unsupported chart families before the handler clones or mutates the
//! workbook, so a rejected request leaves the stored chart list untouched.

use crate::storage::chart_read::{split_sheet_prefix, ResolvedChartData};
use crate::types::{ChartOptions, ChartRequest, UpdateChartRequest, Worksheet};
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

use super::charts_persist::HandlerError;

const MAX_CHART_RANGE_CELLS: u64 = 1_000_000;

pub(super) fn default_create_options() -> ChartOptions {
    ChartOptions {
        show_legend: true,
        show_grid: true,
        ..ChartOptions::default()
    }
}

pub(super) fn supported_chart_type(chart_type: &str) -> bool {
    matches!(
        chart_type.trim().to_ascii_lowercase().as_str(),
        "bar"
            | "column"
            | "line"
            | "line_chart"
            | "area"
            | "area_chart"
            | "scatter"
            | "scatter_chart"
            | "radar"
            | "radar_chart"
            | "pie"
            | "pie_chart"
            | "donut"
            | "doughnut"
            | "donut_chart"
            | "doughnut_chart"
            | "waterfall"
            | "histogram"
            | "pareto"
            | "box"
            | "heatmap"
            | "treemap"
            | "sunburst"
            | "combo"
            | "stacked-bar"
            | "stacked-column"
            | "clustered-bar"
            | "clustered-column"
    )
}

fn invalid(code: &str, message: impl Into<String>) -> HandlerError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": message.into(), "code": code })),
    )
}

fn validate_chart_type(chart_type: &str) -> Result<(), HandlerError> {
    if supported_chart_type(chart_type) {
        return Ok(());
    }
    let trimmed = chart_type.trim();
    if trimmed.is_empty() {
        return Err(invalid(
            "chart_invalid_type",
            "chart_type is required and must name a supported chart type",
        ));
    }
    Err(invalid(
        "chart_invalid_type",
        format!("Unsupported chart type '{trimmed}'; choose a supported chart family"),
    ))
}

fn split_areas(range: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let bytes = range.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes && i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                i += 2;
                continue;
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            out.push(&range[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    out.push(&range[start..]);
    out
}

fn validate_range(
    range: &str,
    field: &str,
    require_multiple_cells: bool,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Result<(), HandlerError> {
    let trimmed = range.trim();
    if trimmed.is_empty() {
        return Err(invalid("chart_invalid_range", format!("{field} is required")));
    }
    if worksheets.get(default_ws).is_none() {
        return Err(invalid("chart_invalid_range", "Invalid worksheet index"));
    }
    let mut total_cells = 0u64;
    for raw_area in split_areas(trimmed) {
        let area = raw_area.trim();
        if area.is_empty() {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is not a valid range"),
            ));
        }
        let Some((sheet, cell_part)) = split_sheet_prefix(area) else {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is not a valid range"),
            ));
        };
        if let Some(sheet) = sheet {
            let name = sheet.trim();
            if name.is_empty()
                || !worksheets
                    .iter()
                    .any(|worksheet| worksheet.name.eq_ignore_ascii_case(name))
            {
                return Err(invalid(
                    "chart_invalid_range",
                    format!("{field} references an unknown worksheet"),
                ));
            }
        }
        let cell_part = cell_part.trim();
        if cell_part.is_empty() {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is not a valid range"),
            ));
        }
        let parts: Vec<&str> = cell_part.split(':').collect();
        if parts.is_empty() || parts.len() > 2 {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is not a valid range"),
            ));
        }
        let Some(start) = botsheet_core::formulas::refs::parse_cell_ref(parts[0]) else {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is not a valid range"),
            ));
        };
        let end = if parts.len() == 2 {
            match botsheet_core::formulas::refs::parse_cell_ref(parts[1]) {
                Some(end) => end,
                None => {
                    return Err(invalid(
                        "chart_invalid_range",
                        format!("{field} is not a valid range"),
                    ));
                }
            }
        } else {
            start
        };
        if end.0 < start.0 || end.1 < start.1 {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} must be ordered from top-left to bottom-right"),
            ));
        }
        let rows = u64::from(end.0 - start.0) + 1;
        let cols = u64::from(end.1 - start.1) + 1;
        let cells = rows.saturating_mul(cols);
        if require_multiple_cells && cells < 2 {
            return Err(invalid(
                "chart_empty_range",
                format!("{field} must cover at least two cells"),
            ));
        }
        total_cells = total_cells.saturating_add(cells);
        if total_cells > MAX_CHART_RANGE_CELLS {
            return Err(invalid(
                "chart_invalid_range",
                format!("{field} is too large to chart"),
            ));
        }
    }
    Ok(())
}

fn validate_label_range(
    range: Option<&str>,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Result<(), HandlerError> {
    if let Some(range) = range.map(str::trim).filter(|range| !range.is_empty()) {
        validate_range(range, "label_range", false, default_ws, worksheets)?;
    }
    Ok(())
}

fn validate_series_config(
    value: Option<&Value>,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Result<(), HandlerError> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Ok(());
    };
    for item in items {
        let Some(range) = item
            .get("values")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|range| !range.is_empty())
        else {
            continue;
        };
        validate_range(range, "series_config range", false, default_ws, worksheets)?;
    }
    Ok(())
}

pub(super) fn validate_create_request(
    req: &ChartRequest,
    worksheets: &[Worksheet],
) -> Result<(), HandlerError> {
    validate_chart_type(&req.chart_type)?;
    let default_ws = req.worksheet_index;
    validate_range(&req.data_range, "data_range", true, default_ws, worksheets)?;
    validate_label_range(req.label_range.as_deref(), default_ws, worksheets)?;
    validate_series_config(req.series_config.as_ref(), default_ws, worksheets)?;
    Ok(())
}

pub(super) fn validate_update_request(
    req: &UpdateChartRequest,
    worksheets: &[Worksheet],
) -> Result<(), HandlerError> {
    if let Some(chart_type) = req.chart_type.as_deref() {
        validate_chart_type(chart_type)?;
    }
    let default_ws = req.worksheet_index;
    if let Some(range) = req.data_range.as_deref() {
        validate_range(range, "data_range", true, default_ws, worksheets)?;
    }
    validate_label_range(req.label_range.as_deref(), default_ws, worksheets)?;
    validate_series_config(req.series_config.as_ref(), default_ws, worksheets)?;
    Ok(())
}

pub(super) fn validate_resolved_chart(resolved: &ResolvedChartData) -> Result<(), HandlerError> {
    if resolved.series.iter().any(|series| !series.values.is_empty()) {
        return Ok(());
    }
    Err(invalid(
        "chart_empty_range",
        "The selected range has no numeric data to chart",
    ))
}
