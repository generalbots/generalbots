//! Bridges `botsheet` worksheets into the bounded `botooxml` viewport renderer.
//!
//! The adapter converts sparse cell data, merged ranges, frozen panes, stored
//! row/column overrides, hidden lines, zoom, scroll origin and pinned font
//! metrics into [`botooxml::viewport::WorksheetViewportModel`]. Only cells in
//! the rendered bands are materialized, so a far-off cell on a sparse sheet
//! never expands the model or response. Cached formula results are exposed as
//! unverified (`FormulaCache::Stale`) because the sheet model carries no
//! freshness bit; the cached display text stays visible, but never becomes a
//! verified value.

use std::collections::BTreeSet;

use botooxml::display_list::Point;
use botooxml::viewport::{
    render_viewport, CellCoord, ColBand, EditHit, FormulaCache, RowBand, SourceCell,
    ViewportCell, ViewportError, ViewportRender, WorksheetViewportModel, MAX_EXCEL_COLS,
    MAX_EXCEL_ROWS,
};
use botsheet_core::engine::formats::{self, NumberLocale};

use crate::types::{CellData, Worksheet};

#[path = "viewport_spec.rs"]
mod spec;
pub use spec::*;

/// Excel stores column widths as character counts relative to this many
/// default-font `0` advances.
const EXCEL_DEFAULT_COLUMN_CHARS: f64 = 8.43;
/// Worksheet row heights are stored in points; CSS pixels use 96 dpi.
const POINTS_TO_CSS_PX: f64 = 96.0 / 72.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AdaptedWorksheetViewport {
    pub model: WorksheetViewportModel,
    pub render: ViewportRender,
}

impl AdaptedWorksheetViewport {
    pub fn hit_test(&self, point: Point) -> Result<EditHit, ViewportError> {
        self.render.hit_test(&self.model, point)
    }

    pub fn geometry(
        &self,
        request: &SheetViewportRequest,
        hit: Option<EditHit>,
    ) -> SheetViewportGeometry {
        let geometry = &self.render;
        SheetViewportGeometry {
            width_css_px: request.width_css_px,
            height_css_px: request.height_css_px,
            scroll_x_css_px: request.scroll_x_css_px,
            scroll_y_css_px: request.scroll_y_css_px,
            zoom: request.zoom,
            font_family: request.font_family.clone(),
            font_size_css_px: request.font_size_css_px,
            frozen_rows: self.model.frozen_rows,
            frozen_cols: self.model.frozen_cols,
            frozen_height_css_px: geometry.frozen_height_css_px,
            frozen_width_css_px: geometry.frozen_width_css_px,
            rows: geometry.rows.iter().map(row_band_dto).collect(),
            cols: geometry.cols.iter().map(col_band_dto).collect(),
            cells: geometry.cells.iter().map(cell_dto).collect(),
            allocated_cells: geometry.allocated_cells,
            hit: hit.map(hit_dto),
        }
    }
}

/// Renders the bounded viewport for `worksheet` and returns both the model and
/// the validated render (including hit testing).
pub fn render_worksheet_viewport(
    worksheet: &Worksheet,
    request: &SheetViewportRequest,
    locale: NumberLocale,
) -> Result<AdaptedWorksheetViewport, SheetViewportError> {
    request.validate()?;
    let row_count = request.sheet_rows.unwrap_or(MAX_EXCEL_ROWS);
    let col_count = request.sheet_cols.unwrap_or(MAX_EXCEL_COLS);
    let mut model = WorksheetViewportModel::new(
        &request.font_family,
        request.font_size_css_px,
        row_count,
        col_count,
    )?;

    let frozen_rows = worksheet.frozen_rows.unwrap_or(0);
    let frozen_cols = worksheet.frozen_cols.unwrap_or(0);
    model.set_frozen(frozen_rows, frozen_cols)?;

    let default_col_width = model.col_axis.default_size_css_px;
    if let Some(widths) = &worksheet.column_widths {
        for (&col, &chars) in widths {
            if chars == 0 {
                continue;
            }
            let width_px =
                f64::from(chars) * (default_col_width / EXCEL_DEFAULT_COLUMN_CHARS);
            model.set_col_width(col, width_px)?;
        }
    }
    if let Some(heights) = &worksheet.row_heights {
        for (&row, &points) in heights {
            if points == 0 {
                continue;
            }
            model.set_row_height(row, f64::from(points) * POINTS_TO_CSS_PX)?;
        }
    }
    if let Some(hidden_rows) = &worksheet.hidden_rows {
        for &row in hidden_rows {
            model.hide_row(row)?;
        }
    }
    if let Some(hidden_cols) = &worksheet.hidden_columns {
        for &col in hidden_cols {
            model.hide_col(col)?;
        }
    }
    if let Some(merged) = &worksheet.merged_cells {
        for cell in merged {
            let row_span = cell
                .end_row
                .checked_sub(cell.start_row)
                .and_then(|delta| delta.checked_add(1))
                .ok_or(SheetViewportError::InvalidRequest("merged cell range"))?;
            let col_span = cell
                .end_col
                .checked_sub(cell.start_col)
                .and_then(|delta| delta.checked_add(1))
                .ok_or(SheetViewportError::InvalidRequest("merged cell range"))?;
            model.add_merged(
                CellCoord {
                    row: cell.start_row,
                    col: cell.start_col,
                },
                row_span,
                col_span,
            )?;
        }
    }

    let viewport_request = request.viewport_request();
    // Bands depend only on the axes, panes and request, so probe them first and
    // materialize only cells that can actually be rendered.
    let probe = render_viewport(&model, &viewport_request)?;
    let visible_rows: BTreeSet<u32> = probe.rows.iter().map(|band| band.row).collect();
    let visible_cols: BTreeSet<u32> = probe.cols.iter().map(|band| band.col).collect();
    for (key, cell) in &worksheet.data {
        let Some((row, col)) = parse_cell_key(key) else {
            continue;
        };
        if !visible_rows.contains(&row) || !visible_cols.contains(&col) {
            continue;
        }
        model.set_cell(CellCoord { row, col }, source_cell(cell, locale))?;
    }
    let render = render_viewport(&model, &viewport_request)?;
    Ok(AdaptedWorksheetViewport { model, render })
}

/// Validated geometry plus an optional edit hit for `request.hit_point`.
pub fn worksheet_viewport_geometry(
    worksheet: &Worksheet,
    request: &SheetViewportRequest,
    locale: NumberLocale,
) -> Result<SheetViewportGeometry, SheetViewportError> {
    let adapted = render_worksheet_viewport(worksheet, request, locale)?;
    let hit = match request.hit_point {
        Some(point) => Some(adapted.hit_test(point)?),
        None => None,
    };
    Ok(adapted.geometry(request, hit))
}

/// Server-side hit test against the same bounded render the endpoint exposes.
pub fn hit_test_worksheet_viewport(
    worksheet: &Worksheet,
    request: &SheetViewportRequest,
    locale: NumberLocale,
    point: Point,
) -> Result<SheetViewportHit, SheetViewportError> {
    let adapted = render_worksheet_viewport(worksheet, request, locale)?;
    Ok(hit_dto(adapted.hit_test(point)?))
}

fn parse_cell_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.trim().parse().ok()?, col.trim().parse().ok()?))
}

fn display_value(cell: &CellData, locale: NumberLocale) -> String {
    if let (Some(typed), Some(format_code)) = (cell.typed.as_ref(), cell.format.as_deref()) {
        formats::display_cell_locale(typed, Some(format_code), locale)
    } else if let Some(value) = cell.value.as_deref() {
        value.to_string()
    } else if let Some(typed) = cell.typed.as_ref() {
        typed.display()
    } else {
        String::new()
    }
}

fn source_cell(cell: &CellData, locale: NumberLocale) -> SourceCell {
    let display = display_value(cell, locale);
    let formula_cache = if cell.formula.is_some() && !display.is_empty() {
        // Botsheet's model has no verified-cache marker: a formula's stored
        // display text is a cache and must never be reported as fresh.
        FormulaCache::Stale(display.clone())
    } else {
        FormulaCache::None
    };
    SourceCell {
        formatted_value: display,
        formula_cache,
    }
}

fn row_band_dto(band: &RowBand) -> SheetRowBand {
    SheetRowBand {
        row: band.row,
        top_css_px: band.top_css_px,
        height_css_px: band.height_css_px,
        frozen: band.frozen,
    }
}

fn col_band_dto(band: &ColBand) -> SheetColBand {
    SheetColBand {
        col: band.col,
        left_css_px: band.left_css_px,
        width_css_px: band.width_css_px,
        frozen: band.frozen,
    }
}

fn cell_dto(cell: &ViewportCell) -> SheetViewportCell {
    SheetViewportCell {
        row: cell.coord.row,
        col: cell.coord.col,
        display_value: cell.display_value.clone(),
        formula_fresh: cell.formula_fresh,
        verified_value: cell.verified_display_value().map(str::to_string),
        bounds_css_px: SheetRect {
            x_css_px: cell.bounds_css_px.x_css_px,
            y_css_px: cell.bounds_css_px.y_css_px,
            width_css_px: cell.bounds_css_px.width_css_px,
            height_css_px: cell.bounds_css_px.height_css_px,
        },
        merged_span: cell.merged_span.map(|(rows, cols)| SheetCellSpan { rows, cols }),
        frozen_row: cell.frozen_row,
        frozen_col: cell.frozen_col,
    }
}

fn hit_dto(hit: EditHit) -> SheetViewportHit {
    SheetViewportHit {
        row: hit.coord.row,
        col: hit.coord.col,
        frozen_row: hit.frozen_row,
        frozen_col: hit.frozen_col,
        merged_anchor: hit.merged_anchor.map(|anchor| SheetCellRef {
            row: anchor.row,
            col: anchor.col,
        }),
        writable: hit.writable,
    }
}

#[cfg(test)]
#[path = "viewport_adapter_tests.rs"]
mod tests;
