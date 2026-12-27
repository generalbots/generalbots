//! Versioned portable display list shared by native and WASM renderers.
//!
//! Coordinates in this module are always named CSS pixels (`*_css_px`).
//! Authored document bytes never appear here: rendering produces an output
//! ([`RenderOutput`]) that is separate from source edits. The validator refuses
//! NaN, overflow, unsupported schema versions, missing scale metadata, broken
//! references and hit rectangles whose authored bounds diverged from the node.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::text::TextDirection;
use crate::units::{require_scale, ScaleMetadata, UnitError};

use self::validate::check_finite;

pub const DISPLAY_LIST_VERSION: u32 = 1;
pub const MAX_COORD_CSS_PX: f64 = 1.0e9;
pub type NodeId = u64;

/// Refusal reason for display-list validation.
#[derive(Debug, Clone, PartialEq)]
pub enum DisplayListError {
    UnsupportedVersion(u32),
    NonFinite(&'static str),
    Overflow(&'static str),
    Negative(&'static str),
    MissingScale(&'static str),
    InvalidScale(&'static str),
    DuplicateNodeId(NodeId),
    DuplicatePageId(u32),
    UnknownReference(&'static str, NodeId),
    UnknownPage(u32),
    EmptyGeometry(&'static str),
    InvalidGlyphCluster(u32),
    InvalidImageCrop,
    InvalidAccessibility(&'static str),
    HitsAuthoredBoundsDiverged(NodeId),
    EmptyDiagnostic,
}

impl fmt::Display for DisplayListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DisplayListError::UnsupportedVersion(v) => write!(f, "unsupported display list version {v}"),
            DisplayListError::NonFinite(label) => write!(f, "{label} must be finite"),
            DisplayListError::Overflow(label) => write!(f, "{label} overflowed the coordinate bound"),
            DisplayListError::Negative(label) => write!(f, "{label} must not be negative"),
            DisplayListError::MissingScale(label) => write!(f, "{label} is missing scale metadata"),
            DisplayListError::InvalidScale(label) => write!(f, "{label} has invalid scale metadata"),
            DisplayListError::DuplicateNodeId(id) => write!(f, "duplicate node id {id}"),
            DisplayListError::DuplicatePageId(id) => write!(f, "duplicate page id {id}"),
            DisplayListError::UnknownReference(kind, id) => write!(f, "{kind} references unknown node {id}"),
            DisplayListError::UnknownPage(id) => write!(f, "unknown page id {id}"),
            DisplayListError::EmptyGeometry(label) => write!(f, "{label} must have positive size"),
            DisplayListError::InvalidGlyphCluster(cluster) => write!(f, "glyph cluster offset {cluster} is outside the text run"),
            DisplayListError::InvalidImageCrop => write!(f, "image crop must be finite and inside 0..=1"),
            DisplayListError::InvalidAccessibility(label) => write!(f, "accessibility record {label} is invalid"),
            DisplayListError::HitsAuthoredBoundsDiverged(id) => write!(f, "hit target for node {id} changed authored bounds"),
            DisplayListError::EmptyDiagnostic => write!(f, "render diagnostic message is empty"),
        }
    }
}

impl From<UnitError> for DisplayListError {
    fn from(error: UnitError) -> Self {
        match error {
            UnitError::MissingScale => DisplayListError::MissingScale("display list"),
            UnitError::NonFinite(label) => DisplayListError::NonFinite(label),
            UnitError::Overflow => DisplayListError::Overflow("display list length"),
            UnitError::InvalidScale | UnitError::NonPositiveScale => DisplayListError::InvalidScale("display list"),
            UnitError::NegativeLength(label) => DisplayListError::Negative(label),
            UnitError::DisplayRoundingNotAuthored => {
                DisplayListError::Overflow("display rounding cannot become authored geometry")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x_css_px: f64,
    pub y_css_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width_css_px: f64,
    pub height_css_px: f64,
}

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

    pub fn contains(self, point: Point) -> bool {
        point.x_css_px >= self.x_css_px
            && point.x_css_px <= self.right()
            && point.y_css_px >= self.y_css_px
            && point.y_css_px <= self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e_css_px: f64,
    pub f_css_px: f64,
}

impl Transform {
    pub const fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e_css_px: 0.0,
            f_css_px: 0.0,
        }
    }

    pub const fn translate(x_css_px: f64, y_css_px: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e_css_px: x_css_px,
            f_css_px: y_css_px,
        }
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e_css_px: 0.0,
            f_css_px: 0.0,
        }
    }

    pub fn rotate_radians(radians: f64) -> Self {
        let cos = radians.cos();
        let sin = radians.sin();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e_css_px: 0.0,
            f_css_px: 0.0,
        }
    }

    /// Applies `self` first and `other` second.
    pub fn then(self, other: Transform) -> Transform {
        Transform {
            a: other.a * self.a + other.c * self.b,
            b: other.b * self.a + other.d * self.b,
            c: other.a * self.c + other.c * self.d,
            d: other.b * self.c + other.d * self.d,
            e_css_px: other.a * self.e_css_px + other.c * self.f_css_px + other.e_css_px,
            f_css_px: other.b * self.e_css_px + other.d * self.f_css_px + other.f_css_px,
        }
    }

    pub fn apply(self, point: Point) -> Point {
        Point {
            x_css_px: self.a * point.x_css_px + self.c * point.y_css_px + self.e_css_px,
            y_css_px: self.b * point.x_css_px + self.d * point.y_css_px + self.f_css_px,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width_css_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageCrop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PathCommand {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CubicTo(Point, Point, Point),
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransformRecord {
    pub id: NodeId,
    pub transform: Transform,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub id: NodeId,
    pub rect_css_px: Rect,
    pub radius_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: PageId,
    pub bounds_css_px: Rect,
    /// Required scale metadata; `None` is rejected by [`DisplayList::validate`].
    pub scale: Option<ScaleMetadata>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Viewport {
    pub page: PageId,
    pub origin_css_px: Point,
    pub size_css_px: Size,
    pub zoom: f64,
    /// Required scale metadata; `None` is rejected by [`DisplayList::validate`].
    pub scale: Option<ScaleMetadata>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub glyph_index: u32,
    /// Byte offset in the owning text run where this glyph's cluster starts.
    pub cluster_byte_offset: u32,
    pub advance_css_px: f64,
    pub x_offset_css_px: f64,
    pub y_offset_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub id: NodeId,
    pub text: String,
    pub font_family: String,
    pub font_size_css_px: f64,
    pub direction: TextDirection,
    pub glyphs: Vec<Glyph>,
    pub bounds_css_px: Rect,
    pub baseline_css_px: f64,
    pub transform_id: Option<NodeId>,
    pub clip_id: Option<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub id: NodeId,
    pub commands: Vec<PathCommand>,
    pub fill: Option<Color>,
    pub stroke: Option<Stroke>,
    pub bounds_css_px: Rect,
    pub transform_id: Option<NodeId>,
    pub clip_id: Option<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub id: NodeId,
    pub bounds_css_px: Rect,
    pub image_id: String,
    pub crop: Option<ImageCrop>,
    pub alt: String,
    pub transform_id: Option<NodeId>,
    pub clip_id: Option<NodeId>,
}

/// Hit target kept separate from the node's authored bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct HitRect {
    pub node: NodeId,
    pub authored_bounds_css_px: Rect,
    pub hit_bounds_css_px: Rect,
    pub expanded_css_px: f64,
}

impl HitRect {
    /// Expands a hit target for pointer input without touching authored bounds.
    pub fn expand(
        node: NodeId,
        authored_bounds_css_px: Rect,
        expansion_css_px: f64,
    ) -> Result<Self, DisplayListError> {
        check_finite(expansion_css_px, "hit expansion")?;
        if expansion_css_px < 0.0 {
            return Err(DisplayListError::Negative("hit expansion"));
        }
        let hit_bounds_css_px = Rect::new(
            authored_bounds_css_px.x_css_px - expansion_css_px,
            authored_bounds_css_px.y_css_px - expansion_css_px,
            authored_bounds_css_px.width_css_px + expansion_css_px * 2.0,
            authored_bounds_css_px.height_css_px + expansion_css_px * 2.0,
        );
        Ok(Self {
            node,
            authored_bounds_css_px,
            hit_bounds_css_px,
            expanded_css_px: expansion_css_px,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Accessibility {
    pub node: NodeId,
    pub role: String,
    pub label: String,
    pub description: Option<String>,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderDiagnostic {
    pub code: String,
    pub message: String,
    pub approximate: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayList {
    pub version: u32,
    pub pages: Vec<Page>,
    pub viewports: Vec<Viewport>,
    pub text_runs: Vec<TextRun>,
    pub paths: Vec<Path>,
    pub images: Vec<Image>,
    pub transforms: Vec<TransformRecord>,
    pub clips: Vec<Clip>,
    pub hit_rects: Vec<HitRect>,
    pub accessibility: Vec<Accessibility>,
    pub diagnostics: Vec<RenderDiagnostic>,
}

impl DisplayList {
    pub fn empty() -> Self {
        Self {
            version: DISPLAY_LIST_VERSION,
            pages: Vec::new(),
            viewports: Vec::new(),
            text_runs: Vec::new(),
            paths: Vec::new(),
            images: Vec::new(),
            transforms: Vec::new(),
            clips: Vec::new(),
            hit_rects: Vec::new(),
            accessibility: Vec::new(),
            diagnostics: Vec::new(),
        }
    }
}

#[path = "display_list_validate.rs"]
mod validate;

pub use self::validate::RenderOutput;

#[cfg(test)]
#[path = "display_list_tests.rs"]
mod tests;
