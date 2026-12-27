//! Checked point-to-CSS-pixel conversion for Docs page geometry.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitError {
    NonFinite(&'static str),
    Overflow,
    NegativeLength(&'static str),
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitError::NonFinite(label) => write!(f, "{label} must be finite"),
            UnitError::Overflow => write!(f, "length or scale conversion overflow"),
            UnitError::NegativeLength(label) => write!(f, "{label} must not be negative"),
        }
    }
}

pub const CSS_PX_PER_POINT: f64 = 4.0 / 3.0;
pub const MAX_ABS_LENGTH: f64 = 1.0e12;

fn check_finite(value: f64, label: &'static str) -> Result<f64, UnitError> {
    if !value.is_finite() {
        return Err(UnitError::NonFinite(label));
    }
    if value.abs() > MAX_ABS_LENGTH {
        return Err(UnitError::Overflow);
    }
    Ok(value)
}

pub fn points_to_css_px(points: f64) -> Result<f64, UnitError> {
    let checked = check_finite(points, "points")?;
    if checked < 0.0 {
        return Err(UnitError::NegativeLength("points"));
    }
    check_finite(checked * CSS_PX_PER_POINT, "points to css px")
}
