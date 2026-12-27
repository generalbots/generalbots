//! Static slide scene composition in pure Rust.
//!
//! Resolution order is presentation theme → master → layout → slide. A shape
//! keeps its stable UID, authored bounds, rotation and stacking order; a
//! placeholder inherits font/formatting from the master when the layout or
//! slide only overrides its text or position. Authored bounds are recorded
//! separately from pointer hit targets. Unsupported SmartArt, effects,
//! embedded media and animations stay in the scene and are flagged as
//! diagnostics; a static frame never claims validated animation playback.

use std::fmt;

use crate::display_list::{Color, ImageCrop, Rect, Transform};
use crate::text::TextDirection;

#[path = "scene_compose.rs"]
mod compose;

#[derive(Debug, Clone, PartialEq)]
pub enum SceneError {
    InvalidSlideSize,
    NonFinite(&'static str),
    DuplicateUid(u32),
    HitBoundsDiverged(u32),
    UnsupportedNotPreserved(&'static str),
    StaticFrameCannotValidateAnimation,
    EmptyPlaceholder,
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneError::InvalidSlideSize => write!(f, "slide size must be finite and positive"),
            SceneError::NonFinite(label) => write!(f, "{label} must be finite"),
            SceneError::DuplicateUid(uid) => write!(f, "duplicate shape uid {uid}"),
            SceneError::HitBoundsDiverged(uid) => write!(f, "hit target for shape {uid} changed authored bounds"),
            SceneError::UnsupportedNotPreserved(kind) => write!(f, "unsupported feature {kind} was not preserved"),
            SceneError::StaticFrameCannotValidateAnimation => write!(f, "a static frame cannot validate animation playback"),
            SceneError::EmptyPlaceholder => write!(f, "placeholder kind must not be empty"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderRef {
    pub kind: String,
    pub idx: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextFormat {
    pub font_family: Option<String>,
    pub font_size_css_px: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Color>,
    pub direction: Option<TextDirection>,
}

impl Default for TextFormat {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size_css_px: None,
            bold: false,
            italic: false,
            color: None,
            direction: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    pub paragraphs: Vec<String>,
    pub format: TextFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedKind {
    SmartArt,
    Effect,
    EmbeddedMedia,
    Animation,
    Unknown,
}

impl UnsupportedKind {
    pub const fn name(self) -> &'static str {
        match self {
            UnsupportedKind::SmartArt => "smartart",
            UnsupportedKind::Effect => "effect",
            UnsupportedKind::EmbeddedMedia => "embedded-media",
            UnsupportedKind::Animation => "animation",
            UnsupportedKind::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedFeature {
    pub kind: UnsupportedKind,
    pub source: String,
    pub preserved: bool,
}

impl UnsupportedFeature {
    pub fn preserved(kind: UnsupportedKind, source: &str) -> Self {
        Self {
            kind,
            source: source.to_string(),
            preserved: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeRecord {
    pub uid: u32,
    pub name: String,
    pub placeholder: Option<PlaceholderRef>,
    pub authored_bounds_css_px: Rect,
    pub rotation_deg: f64,
    pub z_index: i32,
    pub fill: Option<Color>,
    pub crop: Option<ImageCrop>,
    pub text_box: Option<TextBox>,
    pub unsupported: Vec<UnsupportedFeature>,
}

impl ShapeRecord {
    pub fn new(uid: u32, name: &str, bounds_css_px: Rect) -> Self {
        Self {
            uid,
            name: name.to_string(),
            placeholder: None,
            authored_bounds_css_px: bounds_css_px,
            rotation_deg: 0.0,
            z_index: 0,
            fill: None,
            crop: None,
            text_box: None,
            unsupported: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MasterSlide {
    pub name: String,
    pub theme_font_family: String,
    pub shapes: Vec<ShapeRecord>,
    pub unsupported: Vec<UnsupportedFeature>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSlide {
    pub name: String,
    pub shapes: Vec<ShapeRecord>,
    pub unsupported: Vec<UnsupportedFeature>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    pub name: String,
    pub shapes: Vec<ShapeRecord>,
    pub unsupported: Vec<UnsupportedFeature>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeOrigin {
    Master,
    Layout,
    Slide,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneShape {
    pub uid: u32,
    pub name: String,
    pub placeholder: Option<PlaceholderRef>,
    pub authored_bounds_css_px: Rect,
    pub transform: Transform,
    pub rotation_deg: f64,
    pub z_index: i32,
    pub stacking_order: usize,
    pub fill: Option<Color>,
    pub crop: Option<ImageCrop>,
    pub text_box: Option<TextBox>,
    pub origin: ShapeOrigin,
    pub unsupported: Vec<UnsupportedFeature>,
}

impl SceneShape {
    fn from_record(record: &ShapeRecord, origin: ShapeOrigin, theme_font: &str) -> Result<Self, SceneError> {
        validate_rect(&record.authored_bounds_css_px, "shape bounds")?;
        check_finite(record.rotation_deg, "shape rotation")?;
        let mut text_box = record.text_box.clone();
        if let Some(text_box) = text_box.as_mut() {
            if let Some(size) = text_box.format.font_size_css_px {
                if !size.is_finite() || size <= 0.0 {
                    return Err(SceneError::NonFinite("font size"));
                }
            }
            if text_box.format.font_family.is_none() {
                text_box.format.font_family = Some(theme_font.to_string());
            }
        }
        Ok(Self {
            uid: record.uid,
            name: record.name.clone(),
            placeholder: record.placeholder.clone(),
            authored_bounds_css_px: record.authored_bounds_css_px,
            transform: shape_transform(&record.authored_bounds_css_px, record.rotation_deg),
            rotation_deg: record.rotation_deg,
            z_index: record.z_index,
            stacking_order: 0,
            fill: record.fill,
            crop: record.crop,
            text_box,
            origin,
            unsupported: record.unsupported.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HitTarget {
    pub uid: u32,
    pub authored_bounds_css_px: Rect,
    pub hit_bounds_css_px: Rect,
    pub expanded_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlideScene {
    pub slide_name: String,
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub theme_font_family: String,
    pub shapes: Vec<SceneShape>,
    pub hit_targets: Vec<HitTarget>,
    pub diagnostics: Vec<UnsupportedFeature>,
    pub static_frame_only: bool,
    pub animation_playback_validated: bool,
}

impl SlideScene {
    pub fn validate(&self) -> Result<(), SceneError> {
        if !self.width_css_px.is_finite()
            || !self.height_css_px.is_finite()
            || self.width_css_px <= 0.0
            || self.height_css_px <= 0.0
        {
            return Err(SceneError::InvalidSlideSize);
        }
        let mut uids = std::collections::BTreeSet::new();
        for shape in &self.shapes {
            if !uids.insert(shape.uid) {
                return Err(SceneError::DuplicateUid(shape.uid));
            }
            validate_rect(&shape.authored_bounds_css_px, "scene shape bounds")?;
            check_finite(shape.rotation_deg, "scene shape rotation")?;
        }
        for hit in &self.hit_targets {
            let shape = self.shapes.iter().find(|shape| shape.uid == hit.uid);
            match shape {
                Some(shape) if shape.authored_bounds_css_px != hit.authored_bounds_css_px => {
                    return Err(SceneError::HitBoundsDiverged(hit.uid))
                }
                None => return Err(SceneError::DuplicateUid(hit.uid)),
                _ => {}
            }
        }
        for diagnostic in &self.diagnostics {
            if !diagnostic.preserved {
                return Err(SceneError::UnsupportedNotPreserved(diagnostic.kind.name()));
            }
        }
        if self.animation_playback_validated && self.static_frame_only {
            return Err(SceneError::StaticFrameCannotValidateAnimation);
        }
        Ok(())
    }

    pub fn shape(&self, uid: u32) -> Option<&SceneShape> {
        self.shapes.iter().find(|shape| shape.uid == uid)
    }

    pub fn hit_target(&self, uid: u32) -> Option<&HitTarget> {
        self.hit_targets.iter().find(|target| target.uid == uid)
    }

    /// Explicitly refuses to mark animation playback validated from a static
    /// frame; real playback evidence is outside this static scene composer.
    pub fn validate_animation_playback(&self, playback_evidence: bool) -> Result<(), SceneError> {
        if self.static_frame_only || !playback_evidence {
            return Err(SceneError::StaticFrameCannotValidateAnimation);
        }
        Ok(())
    }
}

pub use compose::{compose_slide, shape_transform};
use compose::{check_finite, validate_rect};


#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;
