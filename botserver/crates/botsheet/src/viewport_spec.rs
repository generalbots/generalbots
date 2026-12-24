//! Request/query validation and serializable DTOs for the sheet viewport bridge.

use botooxml::display_list::Point;
use botooxml::viewport::{
    ViewportError, ViewportRequest, MAX_VISIBLE_COLS, MAX_VISIBLE_ROWS,
};
use serde::{Deserialize, Serialize};

const DEFAULT_VIEWPORT_WIDTH: f64 = 800.0;
const DEFAULT_VIEWPORT_HEIGHT: f64 = 600.0;
const DEFAULT_FONT_FAMILY: &str = "Helvetica";
const DEFAULT_FONT_SIZE_CSS_PX: f64 = 11.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetViewportError {
    Viewport(ViewportError),
    InvalidRequest(&'static str),
}

impl std::fmt::Display for SheetViewportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Viewport(error) => write!(f, "{error}"),
            Self::InvalidRequest(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for SheetViewportError {}

impl From<ViewportError> for SheetViewportError {
    fn from(error: ViewportError) -> Self {
        Self::Viewport(error)
    }
}

/// Query parameters accepted by the window endpoint for additive geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetViewportQuery {
    pub viewport_width: Option<f64>,
    pub viewport_height: Option<f64>,
    pub zoom: Option<f64>,
    pub scroll_x: Option<f64>,
    pub scroll_y: Option<f64>,
    pub font_family: Option<String>,
    pub font_size: Option<f64>,
    pub margin_rows: Option<u32>,
    pub margin_cols: Option<u32>,
    pub max_rows: Option<u32>,
    pub max_cols: Option<u32>,
    pub sheet_rows: Option<u32>,
    pub sheet_cols: Option<u32>,
    pub hit_x: Option<f64>,
    pub hit_y: Option<f64>,
}

impl SheetViewportQuery {
    pub fn is_requested(&self) -> bool {
        self.viewport_width.is_some()
            || self.viewport_height.is_some()
            || self.zoom.is_some()
            || self.scroll_x.is_some()
            || self.scroll_y.is_some()
            || self.font_family.is_some()
            || self.font_size.is_some()
            || self.margin_rows.is_some()
            || self.margin_cols.is_some()
            || self.max_rows.is_some()
            || self.max_cols.is_some()
            || self.sheet_rows.is_some()
            || self.sheet_cols.is_some()
            || self.hit_x.is_some()
            || self.hit_y.is_some()
    }

    pub fn into_request(self) -> Result<Option<SheetViewportRequest>, SheetViewportError> {
        if !self.is_requested() {
            return Ok(None);
        }
        let hit_point = match (self.hit_x, self.hit_y) {
            (Some(x_css_px), Some(y_css_px)) => Some(Point {
                x_css_px,
                y_css_px,
            }),
            (None, None) => None,
            _ => {
                return Err(SheetViewportError::InvalidRequest(
                    "hit_x and hit_y must both be provided",
                ))
            }
        };
        let request = SheetViewportRequest {
            width_css_px: self.viewport_width.unwrap_or(DEFAULT_VIEWPORT_WIDTH),
            height_css_px: self.viewport_height.unwrap_or(DEFAULT_VIEWPORT_HEIGHT),
            scroll_x_css_px: self.scroll_x.unwrap_or(0.0),
            scroll_y_css_px: self.scroll_y.unwrap_or(0.0),
            zoom: self.zoom.unwrap_or(1.0),
            margin_rows: self.margin_rows.unwrap_or(1),
            margin_cols: self.margin_cols.unwrap_or(1),
            max_rows: self.max_rows.unwrap_or(MAX_VISIBLE_ROWS),
            max_cols: self.max_cols.unwrap_or(MAX_VISIBLE_COLS),
            font_family: self
                .font_family
                .unwrap_or_else(|| DEFAULT_FONT_FAMILY.to_string()),
            font_size_css_px: self.font_size.unwrap_or(DEFAULT_FONT_SIZE_CSS_PX),
            sheet_rows: self.sheet_rows,
            sheet_cols: self.sheet_cols,
            hit_point,
        };
        request.validate()?;
        Ok(Some(request))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetViewportRequest {
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub scroll_x_css_px: f64,
    pub scroll_y_css_px: f64,
    pub zoom: f64,
    pub margin_rows: u32,
    pub margin_cols: u32,
    pub max_rows: u32,
    pub max_cols: u32,
    pub font_family: String,
    pub font_size_css_px: f64,
    pub sheet_rows: Option<u32>,
    pub sheet_cols: Option<u32>,
    pub hit_point: Option<Point>,
}

impl SheetViewportRequest {
    pub fn validate(&self) -> Result<(), SheetViewportError> {
        self.viewport_request().validate()?;
        if let Some(point) = self.hit_point {
            if !point.x_css_px.is_finite() || !point.y_css_px.is_finite() {
                return Err(ViewportError::NonFinite("hit point").into());
            }
        }
        Ok(())
    }

    pub(super) fn viewport_request(&self) -> ViewportRequest {
        let mut request = ViewportRequest::new(
            self.width_css_px,
            self.height_css_px,
            self.scroll_x_css_px,
            self.scroll_y_css_px,
            self.zoom,
        );
        request.margin_rows = self.margin_rows;
        request.margin_cols = self.margin_cols;
        request.max_rows = self.max_rows;
        request.max_cols = self.max_cols;
        request
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetViewportGeometry {
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub scroll_x_css_px: f64,
    pub scroll_y_css_px: f64,
    pub zoom: f64,
    pub font_family: String,
    pub font_size_css_px: f64,
    pub frozen_rows: u32,
    pub frozen_cols: u32,
    pub frozen_height_css_px: f64,
    pub frozen_width_css_px: f64,
    pub rows: Vec<SheetRowBand>,
    pub cols: Vec<SheetColBand>,
    pub cells: Vec<SheetViewportCell>,
    pub allocated_cells: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<SheetViewportHit>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRowBand {
    pub row: u32,
    pub top_css_px: f64,
    pub height_css_px: f64,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetColBand {
    pub col: u32,
    pub left_css_px: f64,
    pub width_css_px: f64,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRect {
    pub x_css_px: f64,
    pub y_css_px: f64,
    pub width_css_px: f64,
    pub height_css_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetCellSpan {
    pub rows: u32,
    pub cols: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetCellRef {
    pub row: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetViewportCell {
    pub row: u32,
    pub col: u32,
    pub display_value: String,
    pub formula_fresh: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_value: Option<String>,
    pub bounds_css_px: SheetRect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_span: Option<SheetCellSpan>,
    pub frozen_row: bool,
    pub frozen_col: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetViewportHit {
    pub row: u32,
    pub col: u32,
    pub frozen_row: bool,
    pub frozen_col: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_anchor: Option<SheetCellRef>,
    pub writable: bool,
}
