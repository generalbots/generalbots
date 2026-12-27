//! CSS-pixel bounds for paginated lines and tables.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x_css_px: f64,
    pub y_css_px: f64,
    pub width_css_px: f64,
    pub height_css_px: f64,
}

impl Rect {
    pub const fn new(x_css_px: f64, y_css_px: f64, width_css_px: f64, height_css_px: f64) -> Self {
        Self {
            x_css_px,
            y_css_px,
            width_css_px,
            height_css_px,
        }
    }

    pub fn right(self) -> f64 {
        self.x_css_px + self.width_css_px
    }

    pub fn bottom(self) -> f64 {
        self.y_css_px + self.height_css_px
    }
}
