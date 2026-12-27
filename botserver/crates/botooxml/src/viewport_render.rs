use std::collections::BTreeMap;

use super::{
    CellCoord, ColBand, FormulaCache, RowBand, ViewportCell, ViewportError, ViewportRequest,
    WorksheetViewportModel,
};
use crate::display_list::{Point, Rect};

#[derive(Debug, Clone, PartialEq)]
pub struct ViewportRender {
    pub request: ViewportRequest,
    pub rows: Vec<RowBand>,
    pub cols: Vec<ColBand>,
    pub cells: Vec<ViewportCell>,
    pub frozen_height_css_px: f64,
    pub frozen_width_css_px: f64,
    pub allocated_cells: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditHit {
    pub coord: CellCoord,
    pub frozen_row: bool,
    pub frozen_col: bool,
    pub merged_anchor: Option<CellCoord>,
    pub writable: bool,
    pub bounds_css_px: Rect,
}

impl EditHit {
    pub fn hit_bounds(&self) -> Rect {
        self.bounds_css_px
    }
}

impl ViewportRender {
    pub fn hit_test(&self, model: &WorksheetViewportModel, point: Point) -> Result<EditHit, ViewportError> {
        if !point.x_css_px.is_finite() || !point.y_css_px.is_finite() {
            return Err(ViewportError::NonFinite("hit point"));
        }
        let row_band = self.rows.iter().find(|band| {
            point.y_css_px >= band.top_css_px && point.y_css_px < band.top_css_px + band.height_css_px
        });
        let col_band = self.cols.iter().find(|band| {
            point.x_css_px >= band.left_css_px && point.x_css_px < band.left_css_px + band.width_css_px
        });
        let (row_band, col_band) = match (row_band, col_band) {
            (Some(row), Some(col)) => (row, col),
            _ => return Err(ViewportError::OutsideGrid),
        };
        let coord = CellCoord {
            row: row_band.row,
            col: col_band.col,
        };
        if model.row_axis.is_hidden(coord.row) || model.col_axis.is_hidden(coord.col) {
            return Err(ViewportError::HiddenCoordinate { row: coord.row, col: coord.col });
        }
        let anchor = model.merged_anchor_for(coord);
        Ok(EditHit {
            coord,
            frozen_row: row_band.frozen,
            frozen_col: col_band.frozen,
            merged_anchor: anchor,
            writable: anchor.is_none(),
            bounds_css_px: Rect::new(
                col_band.left_css_px,
                row_band.top_css_px,
                col_band.width_css_px,
                row_band.height_css_px,
            ),
        })
    }

    pub fn cell_at(&self, row: u32, col: u32) -> Option<&ViewportCell> {
        self.cells
            .iter()
            .find(|cell| cell.coord.row == row && cell.coord.col == col)
    }
}

pub fn render_viewport(
    model: &WorksheetViewportModel,
    request: &ViewportRequest,
) -> Result<ViewportRender, ViewportError> {
    model.validate()?;
    request.validate()?;
    let zoom = request.zoom;
    let frozen_height = model.row_axis.offset_before(model.frozen_rows) * zoom;
    let frozen_width = model.col_axis.offset_before(model.frozen_cols) * zoom;
    let rows = collect_rows(model, request, frozen_height)?;
    let cols = collect_cols(model, request, frozen_width)?;
    let mut cells = Vec::new();
    let row_bands: BTreeMap<u32, &RowBand> = rows.iter().map(|band| (band.row, band)).collect();
    let col_bands: BTreeMap<u32, &ColBand> = cols.iter().map(|band| (band.col, band)).collect();
    if let (Some(min_row), Some(max_row)) = (rows.first().map(|b| b.row), rows.last().map(|b| b.row)) {
        if let (Some(min_col), Some(max_col)) = (cols.first().map(|b| b.col), cols.last().map(|b| b.col)) {
            for ((row, col), source) in model.cells.range((min_row, min_col)..=(max_row, max_col)) {
                let row_band = match row_bands.get(row) {
                    Some(band) => band,
                    None => continue,
                };
                let col_band = match col_bands.get(col) {
                    Some(band) => band,
                    None => continue,
                };
                let coord = CellCoord { row: *row, col: *col };
                if model.merged_anchor_for(coord).is_some() {
                    continue;
                }
                let merged = model
                    .merged_ranges
                    .iter()
                    .find(|range| range.is_anchor(coord))
                    .map(|range| (range.row_span, range.col_span));
                let bounds = if let Some((row_span, col_span)) = merged {
                    merged_bounds(model, request, coord, row_span, col_span, frozen_height, frozen_width)
                } else {
                    Rect::new(
                        col_band.left_css_px,
                        row_band.top_css_px,
                        col_band.width_css_px,
                        row_band.height_css_px,
                    )
                };
                let (formula_fresh, verified_value) = match &source.formula_cache {
                    FormulaCache::Fresh(value) => (true, Some(value.clone())),
                    FormulaCache::Stale(_) | FormulaCache::None => (false, None),
                };
                cells.push(ViewportCell {
                    coord,
                    display_value: source.formatted_value.clone(),
                    formula_fresh,
                    verified_value,
                    bounds_css_px: bounds,
                    merged_span: merged,
                    frozen_row: row_band.frozen,
                    frozen_col: col_band.frozen,
                });
            }
        }
    }
    drop(row_bands);
    drop(col_bands);
    let allocated_cells = cells.len() + rows.len() + cols.len();
    Ok(ViewportRender {
        request: request.clone(),
        rows,
        cols,
        cells,
        frozen_height_css_px: frozen_height,
        frozen_width_css_px: frozen_width,
        allocated_cells,
    })
}

fn collect_rows(
    model: &WorksheetViewportModel,
    request: &ViewportRequest,
    frozen_height: f64,
) -> Result<Vec<RowBand>, ViewportError> {
    let zoom = request.zoom;
    let axis = &model.row_axis;
    let mut bands = Vec::new();
    for row in 0..model.frozen_rows {
        if axis.is_hidden(row) {
            continue;
        }
        let top = axis.offset_before(row) * zoom;
        bands.push(RowBand {
            row,
            top_css_px: top,
            height_css_px: axis.size(row) * zoom,
            frozen: true,
        });
    }
    let base = axis.offset_before(model.frozen_rows);
    let target = base + request.scroll_y_css_px / zoom;
    let mut start = axis
        .index_at_offset(target)
        .max(model.frozen_rows)
        .min(axis.count.saturating_sub(1));
    start = axis.first_visible_from(start).max(model.frozen_rows).min(axis.count.saturating_sub(1));
    for _ in 0..request.margin_rows {
        if let Some(previous) = axis.prev_visible(start, model.frozen_rows) {
            start = previous;
        }
    }
    let mut cursor = start;
    let mut visible_count = 0usize;
    while cursor < axis.count && bands.len() < request.max_rows as usize {
        if !axis.is_hidden(cursor) {
            let top = frozen_height + (axis.offset_before(cursor) - base) * zoom - request.scroll_y_css_px;
            let height = axis.size(cursor) * zoom;
            bands.push(RowBand {
                row: cursor,
                top_css_px: top,
                height_css_px: height,
                frozen: false,
            });
            if top + height > frozen_height {
                visible_count += 1;
            }
            if top >= request.height_css_px && visible_count > request.margin_rows as usize {
                let mut trailing = 0u32;
                let mut next = cursor + 1;
                while next < axis.count && trailing < request.margin_rows && bands.len() < request.max_rows as usize {
                    if !axis.is_hidden(next) {
                        let next_top = frozen_height + (axis.offset_before(next) - base) * zoom - request.scroll_y_css_px;
                        let next_height = axis.size(next) * zoom;
                        bands.push(RowBand {
                            row: next,
                            top_css_px: next_top,
                            height_css_px: next_height,
                            frozen: false,
                        });
                        trailing += 1;
                    }
                    next += 1;
                }
                break;
            }
        }
        cursor += 1;
    }
    Ok(bands)
}

fn collect_cols(
    model: &WorksheetViewportModel,
    request: &ViewportRequest,
    frozen_width: f64,
) -> Result<Vec<ColBand>, ViewportError> {
    let zoom = request.zoom;
    let axis = &model.col_axis;
    let mut bands = Vec::new();
    for col in 0..model.frozen_cols {
        if axis.is_hidden(col) {
            continue;
        }
        let left = axis.offset_before(col) * zoom;
        bands.push(ColBand {
            col,
            left_css_px: left,
            width_css_px: axis.size(col) * zoom,
            frozen: true,
        });
    }
    let base = axis.offset_before(model.frozen_cols);
    let target = base + request.scroll_x_css_px / zoom;
    let mut start = axis
        .index_at_offset(target)
        .max(model.frozen_cols)
        .min(axis.count.saturating_sub(1));
    start = axis.first_visible_from(start).max(model.frozen_cols).min(axis.count.saturating_sub(1));
    for _ in 0..request.margin_cols {
        if let Some(previous) = axis.prev_visible(start, model.frozen_cols) {
            start = previous;
        }
    }
    let mut cursor = start;
    let mut visible_count = 0usize;
    while cursor < axis.count && bands.len() < request.max_cols as usize {
        if !axis.is_hidden(cursor) {
            let left = frozen_width + (axis.offset_before(cursor) - base) * zoom - request.scroll_x_css_px;
            let width = axis.size(cursor) * zoom;
            bands.push(ColBand {
                col: cursor,
                left_css_px: left,
                width_css_px: width,
                frozen: false,
            });
            if left + width > frozen_width {
                visible_count += 1;
            }
            if left >= request.width_css_px && visible_count > request.margin_cols as usize {
                let mut trailing = 0u32;
                let mut next = cursor + 1;
                while next < axis.count && trailing < request.margin_cols && bands.len() < request.max_cols as usize {
                    if !axis.is_hidden(next) {
                        let next_left = frozen_width + (axis.offset_before(next) - base) * zoom - request.scroll_x_css_px;
                        let next_width = axis.size(next) * zoom;
                        bands.push(ColBand {
                            col: next,
                            left_css_px: next_left,
                            width_css_px: next_width,
                            frozen: false,
                        });
                        trailing += 1;
                    }
                    next += 1;
                }
                break;
            }
        }
        cursor += 1;
    }
    Ok(bands)
}

fn merged_bounds(
    model: &WorksheetViewportModel,
    request: &ViewportRequest,
    anchor: CellCoord,
    row_span: u32,
    col_span: u32,
    frozen_height: f64,
    frozen_width: f64,
) -> Rect {
    let zoom = request.zoom;
    let row_top = if anchor.row < model.frozen_rows {
        model.row_axis.offset_before(anchor.row) * zoom
    } else {
        let base = model.row_axis.offset_before(model.frozen_rows);
        frozen_height + (model.row_axis.offset_before(anchor.row) - base) * zoom - request.scroll_y_css_px
    };
    let col_left = if anchor.col < model.frozen_cols {
        model.col_axis.offset_before(anchor.col) * zoom
    } else {
        let base = model.col_axis.offset_before(model.frozen_cols);
        frozen_width + (model.col_axis.offset_before(anchor.col) - base) * zoom - request.scroll_x_css_px
    };
    let height = (model.row_axis.offset_before(anchor.row + row_span) - model.row_axis.offset_before(anchor.row)) * zoom;
    let width = (model.col_axis.offset_before(anchor.col + col_span) - model.col_axis.offset_before(anchor.col)) * zoom;
    Rect::new(col_left, row_top, width, height)
}
