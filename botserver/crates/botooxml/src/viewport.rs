//! Bounded pure Rust worksheet viewport geometry, values and edit hit testing.
//!
//! A viewport renders only visible rows and columns plus a small bounded
//! margin. Row heights and column widths derive from pinned font metrics,
//! stored overrides and zoom. Frozen headers and body cells share one
//! identity-preserving layout. Hidden rows are skipped and merged followers
//! are refused as write targets instead of being silently redirected.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::display_list::{Point, Rect};
use crate::text::{FontRegistry, ShapingError};

#[path = "viewport_axis.rs"]
mod axis;
#[path = "viewport_request.rs"]
mod request;
#[path = "viewport_render.rs"]
mod render;

pub const MAX_EXCEL_ROWS: u32 = 1_048_576;
pub const MAX_EXCEL_COLS: u32 = 16_384;
pub const MAX_MARGIN_CELLS: u32 = 4;
pub const MAX_VISIBLE_ROWS: u32 = 200;
pub const MAX_VISIBLE_COLS: u32 = 128;
pub const MAX_FROZEN_CELLS: u32 = 64;
pub const MAX_AXIS_OVERRIDES: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewportError {
    InvalidDimensions(&'static str),
    NonFinite(&'static str),
    InvalidZoom,
    MarginTooLarge(u32),
    LimitTooLarge(&'static str),
    TooManyOverrides,
    UnknownCoordinate { row: u32, col: u32 },
    HiddenCoordinate { row: u32, col: u32 },
    MergedFollowerRefused { requested: CellCoord, anchor: CellCoord },
    MergedRangeOutOfBounds,
    OutsideGrid,
    InvalidFont,
    InvalidMerge,
}

impl fmt::Display for ViewportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ViewportError::InvalidDimensions(label) => write!(f, "{label} must be positive"),
            ViewportError::NonFinite(label) => write!(f, "{label} must be finite"),
            ViewportError::InvalidZoom => write!(f, "zoom must be finite and within 0.1..=8.0"),
            ViewportError::MarginTooLarge(margin) => write!(f, "viewport margin {margin} exceeds the bounded margin"),
            ViewportError::LimitTooLarge(label) => write!(f, "{label} exceeds the per-viewport allocation limit"),
            ViewportError::TooManyOverrides => write!(f, "axis override count exceeds the bound"),
            ViewportError::UnknownCoordinate { row, col } => write!(f, "coordinate ({row},{col}) is outside the sheet"),
            ViewportError::HiddenCoordinate { row, col } => write!(f, "coordinate ({row},{col}) is hidden"),
            ViewportError::MergedFollowerRefused { requested, anchor } => {
                write!(f, "merged follower ({},{}) is not writable; anchor is ({},{})", requested.row, requested.col, anchor.row, anchor.col)
            }
            ViewportError::MergedRangeOutOfBounds => write!(f, "merged range is outside the sheet"),
            ViewportError::OutsideGrid => write!(f, "point is outside the rendered grid"),
            ViewportError::InvalidFont => write!(f, "font size or metrics are invalid"),
            ViewportError::InvalidMerge => write!(f, "merged range must have positive span"),
        }
    }
}

impl From<ShapingError> for ViewportError {
    fn from(_: ShapingError) -> Self {
        ViewportError::InvalidFont
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CellCoord {
    pub row: u32,
    pub col: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergedRange {
    pub anchor: CellCoord,
    pub row_span: u32,
    pub col_span: u32,
}

impl MergedRange {
    pub fn contains(&self, coord: CellCoord) -> bool {
        coord.row >= self.anchor.row
            && coord.row < self.anchor.row.saturating_add(self.row_span)
            && coord.col >= self.anchor.col
            && coord.col < self.anchor.col.saturating_add(self.col_span)
    }

    pub fn is_anchor(&self, coord: CellCoord) -> bool {
        coord == self.anchor
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormulaCache {
    None,
    Fresh(String),
    Stale(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceCell {
    pub formatted_value: String,
    pub formula_cache: FormulaCache,
}

impl SourceCell {
    pub fn value(formatted_value: &str) -> Self {
        Self {
            formatted_value: formatted_value.to_string(),
            formula_cache: FormulaCache::None,
        }
    }
}

pub use axis::AxisSpec;
pub use render::{render_viewport, EditHit, ViewportRender};

#[derive(Debug, Clone, PartialEq)]
pub struct WorksheetViewportModel {
    pub row_axis: AxisSpec,
    pub col_axis: AxisSpec,
    pub frozen_rows: u32,
    pub frozen_cols: u32,
    pub merged_ranges: Vec<MergedRange>,
    pub cells: BTreeMap<(u32, u32), SourceCell>,
}

impl WorksheetViewportModel {
    pub fn new(
        font_family: &str,
        font_size_css_px: f64,
        row_count: u32,
        col_count: u32,
    ) -> Result<Self, ViewportError> {
        if row_count == 0 || row_count > MAX_EXCEL_ROWS || col_count == 0 || col_count > MAX_EXCEL_COLS {
            return Err(ViewportError::InvalidDimensions("sheet bounds"));
        }
        let registry = FontRegistry::pinned_defaults();
        let resolved = registry.resolve(font_family);
        let metrics = resolved.face.metrics(font_size_css_px, false)?;
        let row_height = metrics.line_height_css_px * 1.25;
        let col_width = resolved.face.advance_em('0', false, false) * font_size_css_px * 8.43;
        Ok(Self {
            row_axis: AxisSpec {
                count: row_count,
                default_size_css_px: row_height,
                overrides_css_px: BTreeMap::new(),
                hidden: BTreeSet::new(),
            },
            col_axis: AxisSpec {
                count: col_count,
                default_size_css_px: col_width,
                overrides_css_px: BTreeMap::new(),
                hidden: BTreeSet::new(),
            },
            frozen_rows: 0,
            frozen_cols: 0,
            merged_ranges: Vec::new(),
            cells: BTreeMap::new(),
        })
    }

    pub fn validate(&self) -> Result<(), ViewportError> {
        self.row_axis.validate()?;
        self.col_axis.validate()?;
        if self.frozen_rows > MAX_FROZEN_CELLS || self.frozen_cols > MAX_FROZEN_CELLS {
            return Err(ViewportError::LimitTooLarge("frozen cells"));
        }
        if self.frozen_rows > self.row_axis.count || self.frozen_cols > self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate {
                row: self.frozen_rows,
                col: self.frozen_cols,
            });
        }
        for range in &self.merged_ranges {
            if range.row_span == 0 || range.col_span == 0 {
                return Err(ViewportError::InvalidMerge);
            }
            let end_row = range.anchor.row.checked_add(range.row_span).ok_or(ViewportError::MergedRangeOutOfBounds)?;
            let end_col = range.anchor.col.checked_add(range.col_span).ok_or(ViewportError::MergedRangeOutOfBounds)?;
            if end_row > self.row_axis.count || end_col > self.col_axis.count {
                return Err(ViewportError::MergedRangeOutOfBounds);
            }
        }
        for (row, col) in self.cells.keys() {
            if *row >= self.row_axis.count || *col >= self.col_axis.count {
                return Err(ViewportError::UnknownCoordinate { row: *row, col: *col });
            }
        }
        Ok(())
    }

    pub fn set_row_height(&mut self, row: u32, height_css_px: f64) -> Result<(), ViewportError> {
        if row >= self.row_axis.count {
            return Err(ViewportError::UnknownCoordinate { row, col: 0 });
        }
        check_positive_finite(height_css_px, "row height")?;
        self.row_axis.overrides_css_px.insert(row, height_css_px);
        Ok(())
    }

    pub fn set_col_width(&mut self, col: u32, width_css_px: f64) -> Result<(), ViewportError> {
        if col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: 0, col });
        }
        check_positive_finite(width_css_px, "column width")?;
        self.col_axis.overrides_css_px.insert(col, width_css_px);
        Ok(())
    }

    pub fn hide_row(&mut self, row: u32) -> Result<(), ViewportError> {
        if row >= self.row_axis.count {
            return Err(ViewportError::UnknownCoordinate { row, col: 0 });
        }
        self.row_axis.hidden.insert(row);
        Ok(())
    }

    pub fn hide_col(&mut self, col: u32) -> Result<(), ViewportError> {
        if col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: 0, col });
        }
        self.col_axis.hidden.insert(col);
        Ok(())
    }

    pub fn set_frozen(&mut self, rows: u32, cols: u32) -> Result<(), ViewportError> {
        if rows > self.row_axis.count || cols > self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: rows, col: cols });
        }
        self.frozen_rows = rows;
        self.frozen_cols = cols;
        Ok(())
    }

    pub fn add_merged(&mut self, anchor: CellCoord, row_span: u32, col_span: u32) -> Result<(), ViewportError> {
        let range = MergedRange {
            anchor,
            row_span,
            col_span,
        };
        self.merged_ranges.push(range);
        if let Err(error) = self.validate() {
            self.merged_ranges.pop();
            return Err(error);
        }
        Ok(())
    }

    pub fn set_cell(&mut self, coord: CellCoord, cell: SourceCell) -> Result<(), ViewportError> {
        if coord.row >= self.row_axis.count || coord.col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: coord.row, col: coord.col });
        }
        self.cells.insert((coord.row, coord.col), cell);
        Ok(())
    }

    pub fn merged_anchor_for(&self, coord: CellCoord) -> Option<CellCoord> {
        self.merged_ranges
            .iter()
            .find(|range| range.contains(coord) && !range.is_anchor(coord))
            .map(|range| range.anchor)
    }

    /// Refuses writes to hidden cells and merged followers.
    pub fn writable_coordinate(&self, coord: CellCoord) -> Result<CellCoord, ViewportError> {
        if coord.row >= self.row_axis.count || coord.col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: coord.row, col: coord.col });
        }
        if self.row_axis.is_hidden(coord.row) || self.col_axis.is_hidden(coord.col) {
            return Err(ViewportError::HiddenCoordinate { row: coord.row, col: coord.col });
        }
        if let Some(anchor) = self.merged_anchor_for(coord) {
            return Err(ViewportError::MergedFollowerRefused {
                requested: coord,
                anchor,
            });
        }
        Ok(coord)
    }
}

pub use request::ViewportRequest;

#[derive(Debug, Clone, PartialEq)]
pub struct RowBand {
    pub row: u32,
    pub top_css_px: f64,
    pub height_css_px: f64,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColBand {
    pub col: u32,
    pub left_css_px: f64,
    pub width_css_px: f64,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewportCell {
    pub coord: CellCoord,
    pub display_value: String,
    pub formula_fresh: bool,
    pub verified_value: Option<String>,
    pub bounds_css_px: Rect,
    pub merged_span: Option<(u32, u32)>,
    pub frozen_row: bool,
    pub frozen_col: bool,
}

impl ViewportCell {
    /// A stale formula cache is never exposed as verified fresh.
    pub fn verified_display_value(&self) -> Option<&str> {
        if self.formula_fresh {
            self.verified_value.as_deref()
        } else {
            None
        }
    }
}

 ViewportError> {
        if rows > self.row_axis.count || cols > self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: rows, col: cols });
        }
        self.frozen_rows = rows;
        self.frozen_cols = cols;
        Ok(())
    }

    pub fn add_merged(&mut self, anchor: CellCoord, row_span: u32, col_span: u32) -> Result<(), ViewportError> {
        let range = MergedRange {
            anchor,
            row_span,
            col_span,
        };
        self.merged_ranges.push(range);
        if let Err(error) = self.validate() {
            self.merged_ranges.pop();
            return Err(error);
        }
        Ok(())
    }

    pub fn set_cell(&mut self, coord: CellCoord, cell: SourceCell) -> Result<(), ViewportError> {
        if coord.row >= self.row_axis.count || coord.col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: coord.row, col: coord.col });
        }
        self.cells.insert((coord.row, coord.col), cell);
        Ok(())
    }

    pub fn merged_anchor_for(&self, coord: CellCoord) -> Option<CellCoord> {
        self.merged_ranges
            .iter()
            .find(|range| range.contains(coord) && !range.is_anchor(coord))
            .map(|range| range.anchor)
    }

    /// Refuses writes to hidden cells and merged followers.
    pub fn writable_coordinate(&self, coord: CellCoord) -> Result<CellCoord, ViewportError> {
        if coord.row >= self.row_axis.count || coord.col >= self.col_axis.count {
            return Err(ViewportError::UnknownCoordinate { row: coord.row, col: coord.col });
        }
        if self.row_axis.is_hidden(coord.row) || self.col_axis.is_hidden(coord.col) {
            return Err(ViewportError::HiddenCoordinate { row: coord.row, col: coord.col });
        }
        if let Some(anchor) = self.merged_anchor_for(coord) {
            return Err(ViewportError::MergedFollowerRefused {
                requested: coord,
                anchor,
            });
        }
        Ok(coord)
    }
}

pub(super) fn check_positive_finite(value: f64, label: &'static str) -> Result<(), ViewportError> {
    if !value.is_finite() {
        return Err(ViewportError::NonFinite(label));
    }
    if value <= 0.0 || value > 1.0e9 {
        return Err(ViewportError::InvalidDimensions(label));
    }
    Ok(())
}


#[cfg(test)]
#[path = "viewport_tests.rs"]
mod tests;
