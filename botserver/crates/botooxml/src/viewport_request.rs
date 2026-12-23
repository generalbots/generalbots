use super::{
    check_positive_finite, ViewportError, MAX_MARGIN_CELLS, MAX_VISIBLE_COLS, MAX_VISIBLE_ROWS,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ViewportRequest {
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub scroll_x_css_px: f64,
    pub scroll_y_css_px: f64,
    pub zoom: f64,
    pub margin_rows: u32,
    pub margin_cols: u32,
    pub max_rows: u32,
    pub max_cols: u32,
}

impl ViewportRequest {
    pub fn new(width_css_px: f64, height_css_px: f64, scroll_x: f64, scroll_y: f64, zoom: f64) -> Self {
        Self {
            width_css_px,
            height_css_px,
            scroll_x_css_px: scroll_x,
            scroll_y_css_px: scroll_y,
            zoom,
            margin_rows: 1,
            margin_cols: 1,
            max_rows: MAX_VISIBLE_ROWS,
            max_cols: MAX_VISIBLE_COLS,
        }
    }

    pub fn validate(&self) -> Result<(), ViewportError> {
        check_positive_finite(self.width_css_px, "viewport width")?;
        check_positive_finite(self.height_css_px, "viewport height")?;
        for (label, value) in [
            ("scroll x", self.scroll_x_css_px),
            ("scroll y", self.scroll_y_css_px),
        ] {
            if !value.is_finite() {
                return Err(ViewportError::NonFinite(label));
            }
            if value < 0.0 {
                return Err(ViewportError::InvalidDimensions(label));
            }
        }
        if !self.zoom.is_finite() || !(0.1..=8.0).contains(&self.zoom) {
            return Err(ViewportError::InvalidZoom);
        }
        if self.margin_rows > MAX_MARGIN_CELLS {
            return Err(ViewportError::MarginTooLarge(self.margin_rows));
        }
        if self.margin_cols > MAX_MARGIN_CELLS {
            return Err(ViewportError::MarginTooLarge(self.margin_cols));
        }
        if self.max_rows == 0 || self.max_rows > MAX_VISIBLE_ROWS {
            return Err(ViewportError::LimitTooLarge("max rows"));
        }
        if self.max_cols == 0 || self.max_cols > MAX_VISIBLE_COLS {
            return Err(ViewportError::LimitTooLarge("max cols"));
        }
        Ok(())
    }
}
