//! Named units and checked conversions for Office layout geometry.
//!
//! Office formats use twips (1/20 pt), points (1/72 in), EMUs (1/914400 in)
//! and CSS pixels (1/96 in). Every conversion in this module is checked:
//! non-finite values, values outside the explicit bound and integer overflow
//! are refused instead of silently saturating or rounding.

use std::fmt;

/// Named unit for a [`Length`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Twip,
    Point,
    Emu,
    CssPx,
}

impl Unit {
    pub const fn name(self) -> &'static str {
        match self {
            Unit::Twip => "twip",
            Unit::Point => "pt",
            Unit::Emu => "emu",
            Unit::CssPx => "css_px",
        }
    }
}

/// Refusal reason for a unit conversion or scale operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitError {
    NonFinite(&'static str),
    Overflow,
    NegativeLength(&'static str),
    InvalidScale,
    NonPositiveScale,
    MissingScale,
    DisplayRoundingNotAuthored,
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitError::NonFinite(label) => write!(f, "{label} must be finite"),
            UnitError::Overflow => write!(f, "length or scale conversion overflow"),
            UnitError::NegativeLength(label) => write!(f, "{label} must not be negative"),
            UnitError::InvalidScale => write!(f, "scale is outside the accepted range"),
            UnitError::NonPositiveScale => write!(f, "scale must be greater than zero"),
            UnitError::MissingScale => write!(f, "scale metadata is required"),
            UnitError::DisplayRoundingNotAuthored => {
                write!(f, "display rounding and hit expansion cannot feed authored dimensions")
            }
        }
    }
}

pub const TWIPS_PER_POINT: i64 = 20;
pub const EMU_PER_POINT: i64 = 12_700;
pub const EMU_PER_TWIP: i64 = 635;
pub const EMU_PER_CSS_PX: i64 = 9_525;
pub const CSS_PX_PER_POINT: f64 = 4.0 / 3.0;
pub const TWIPS_PER_CSS_PX: i64 = 15;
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

fn float_to_i64(value: f64, label: &'static str) -> Result<i64, UnitError> {
    let checked = check_finite(value, label)?;
    if checked >= 9_223_372_036_854_776_000.0 || checked <= -9_223_372_036_854_776_000.0 {
        return Err(UnitError::Overflow);
    }
    Ok(checked.round() as i64)
}

fn rounded_div(numerator: i128, denominator: i128) -> Result<i64, UnitError> {
    if denominator == 0 {
        return Err(UnitError::Overflow);
    }
    let half = denominator / 2;
    let rounded = if numerator >= 0 {
        (numerator + half) / denominator
    } else {
        -((-numerator + half) / denominator)
    };
    if rounded > i128::from(i64::MAX) || rounded < i128::from(i64::MIN) {
        return Err(UnitError::Overflow);
    }
    Ok(rounded as i64)
}

pub fn twips_to_emu(twips: i64) -> Result<i64, UnitError> {
    twips.checked_mul(EMU_PER_TWIP).ok_or(UnitError::Overflow)
}

pub fn emu_to_twips(emu: i64) -> Result<i64, UnitError> {
    rounded_div(i128::from(emu), i128::from(EMU_PER_TWIP))
}

pub fn points_to_emu(points: f64) -> Result<i64, UnitError> {
    let scaled = check_finite(points, "points")? * EMU_PER_POINT as f64;
    float_to_i64(scaled, "points to emu")
}

pub fn emu_to_points(emu: i64) -> Result<f64, UnitError> {
    check_finite(emu as f64 / EMU_PER_POINT as f64, "emu to points")
}

pub fn css_px_to_emu(px: f64) -> Result<i64, UnitError> {
    let scaled = check_finite(px, "css px")? * EMU_PER_CSS_PX as f64;
    float_to_i64(scaled, "css px to emu")
}

pub fn emu_to_css_px(emu: i64) -> Result<f64, UnitError> {
    check_finite(emu as f64 / EMU_PER_CSS_PX as f64, "emu to css px")
}

pub fn twips_to_css_px(twips: i64) -> Result<f64, UnitError> {
    let emu = twips_to_emu(twips)?;
    emu_to_css_px(emu)
}

pub fn css_px_to_twips(px: f64) -> Result<i64, UnitError> {
    let emu = css_px_to_emu(px)?;
    emu_to_twips(emu)
}

pub fn twips_to_points(twips: i64) -> Result<f64, UnitError> {
    check_finite(twips as f64 / TWIPS_PER_POINT as f64, "twips to points")
}

pub fn points_to_twips(points: f64) -> Result<i64, UnitError> {
    let scaled = check_finite(points, "points")? * TWIPS_PER_POINT as f64;
    float_to_i64(scaled, "points to twips")
}

pub fn points_to_css_px(points: f64) -> Result<f64, UnitError> {
    let checked = check_finite(points, "points")?;
    if checked < 0.0 {
        return Err(UnitError::NegativeLength("points"));
    }
    check_finite(checked * CSS_PX_PER_POINT, "points to css px")
}

pub fn css_px_to_points(px: f64) -> Result<f64, UnitError> {
    let checked = check_finite(px, "css px")?;
    if checked < 0.0 {
        return Err(UnitError::NegativeLength("css px"));
    }
    check_finite(checked * 0.75, "css px to points")
}

/// A value tagged with its named unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    value: f64,
    unit: Unit,
}

impl Length {
    pub fn new(value: f64, unit: Unit) -> Result<Self, UnitError> {
        let checked = check_finite(value, "length")?;
        Ok(Self {
            value: checked,
            unit,
        })
    }

    pub fn from_twips(twips: i64) -> Result<Self, UnitError> {
        Self::new(twips as f64, Unit::Twip)
    }

    pub fn from_points(points: f64) -> Result<Self, UnitError> {
        Self::new(points, Unit::Point)
    }

    pub fn from_emu(emu: i64) -> Result<Self, UnitError> {
        Self::new(emu as f64, Unit::Emu)
    }

    pub fn from_css_px(px: f64) -> Result<Self, UnitError> {
        Self::new(px, Unit::CssPx)
    }

    pub fn value(self) -> f64 {
        self.value
    }

    pub fn unit(self) -> Unit {
        self.unit
    }

    pub fn to_points(self) -> Result<f64, UnitError> {
        match self.unit {
            Unit::Twip => check_finite(self.value / TWIPS_PER_POINT as f64, "twips to points"),
            Unit::Point => check_finite(self.value, "points"),
            Unit::Emu => check_finite(self.value / EMU_PER_POINT as f64, "emu to points"),
            Unit::CssPx => css_px_to_points(self.value),
        }
    }

    pub fn to_css_px(self) -> Result<f64, UnitError> {
        match self.unit {
            Unit::Twip => {
                let emu = twips_to_emu(float_to_i64(self.value, "twips")?)?;
                emu_to_css_px(emu)
            }
            Unit::Point => points_to_css_px(self.value),
            Unit::Emu => emu_to_css_px(float_to_i64(self.value, "emus")?),
            Unit::CssPx => check_finite(self.value, "css px"),
        }
    }

    pub fn to_emu(self) -> Result<i64, UnitError> {
        match self.unit {
            Unit::Twip => twips_to_emu(float_to_i64(self.value, "twips")?),
            Unit::Point => points_to_emu(self.value),
            Unit::Emu => float_to_i64(self.value, "emus"),
            Unit::CssPx => css_px_to_emu(self.value),
        }
    }

    pub fn to_twips(self) -> Result<i64, UnitError> {
        match self.unit {
            Unit::Twip => float_to_i64(self.value, "twips"),
            Unit::Point => points_to_twips(self.value),
            Unit::Emu => emu_to_twips(float_to_i64(self.value, "emus")?),
            Unit::CssPx => css_px_to_twips(self.value),
        }
    }

    pub fn convert_to(self, target: Unit) -> Result<Self, UnitError> {
        if self.unit == target {
            return Ok(self);
        }
        let value = match target {
            Unit::Twip => self.to_twips()? as f64,
            Unit::Point => self.to_points()?,
            Unit::Emu => self.to_emu()? as f64,
            Unit::CssPx => self.to_css_px()?,
        };
        Self::new(value, target)
    }
}

/// Validated display scale metadata. The scale only transforms authored values
/// into display space; it is never used to write authored file dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleMetadata {
    scale: f64,
}

impl ScaleMetadata {
    pub const MIN_SCALE: f64 = 0.01;
    pub const MAX_SCALE: f64 = 100.0;

    pub const fn unity() -> Self {
        Self { scale: 1.0 }
    }

    pub fn new(scale: f64) -> Result<Self, UnitError> {
        if !scale.is_finite() {
            return Err(UnitError::NonFinite("scale"));
        }
        if scale <= 0.0 {
            return Err(UnitError::NonPositiveScale);
        }
        if !(Self::MIN_SCALE..=Self::MAX_SCALE).contains(&scale) {
            return Err(UnitError::InvalidScale);
        }
        Ok(Self { scale })
    }

    pub fn get(self) -> f64 {
        self.scale
    }

    /// Projects an authored length into display points for painting only.
    pub fn display_length(self, authored: Length) -> Result<Length, UnitError> {
        let points = authored.to_points()?;
        let display = check_finite(points * self.scale, "display length")?;
        Length::from_points(display)
    }
}

pub fn require_scale(scale: Option<ScaleMetadata>) -> Result<ScaleMetadata, UnitError> {
    scale.ok_or(UnitError::MissingScale)
}

/// Refuses to turn rounded display coordinates back into authored dimensions.
///
/// This is intentionally fallible for every input: display rounding and
/// hit-target expansion are painting concerns only. The authored value must
/// come from the source model, never from the display projection.
pub fn display_to_authored_css_px(
    display_css_px: f64,
    scale: Option<ScaleMetadata>,
) -> Result<f64, UnitError> {
    let _ = check_finite(display_css_px, "display css px")?;
    let _ = require_scale(scale)?;
    Err(UnitError::DisplayRoundingNotAuthored)
}

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;
