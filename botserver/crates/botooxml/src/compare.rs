//! Semantic-first native/browser preview comparison with explicit tolerances.
//!
//! No rasterizer dependency is added here; images are inert RGBA data and the
//! comparator records geometry deltas, effect deltas and changed pixel regions.
//! A missing font, missing baseline, missing tolerance or skipped test is
//! `Unverified`, never `Passed`. Lost glyphs, wrong UIDs and clipped controls
//! fail regardless of aggregate pixel similarity. Compare never updates the
//! approved baseline.

use std::collections::BTreeMap;
use std::fmt;

use crate::display_list::Rect;

#[path = "compare_eval.rs"]
mod eval;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppKind {
    Docs,
    Sheet,
    Slides,
    Project,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewportSize {
    pub width_css_px: f64,
    pub height_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderEnvironment {
    pub fonts: Vec<String>,
    pub locale: String,
    pub time_zone: String,
    pub scale_css_px: f64,
    pub viewport: ViewportSize,
    pub renderer_version: String,
}

impl RenderEnvironment {
    pub fn validate(&self) -> Result<(), CompareError> {
        if self.fonts.is_empty() || self.fonts.iter().any(|font| font.trim().is_empty()) {
            return Err(CompareError::InvalidEnvironment("fonts"));
        }
        if self.locale.trim().is_empty() || self.time_zone.trim().is_empty() || self.renderer_version.trim().is_empty() {
            return Err(CompareError::InvalidEnvironment("environment metadata"));
        }
        if !self.scale_css_px.is_finite() || self.scale_css_px <= 0.0 {
            return Err(CompareError::InvalidEnvironment("scale"));
        }
        if !self.viewport.width_css_px.is_finite()
            || !self.viewport.height_css_px.is_finite()
            || self.viewport.width_css_px <= 0.0
            || self.viewport.height_css_px <= 0.0
        {
            return Err(CompareError::InvalidEnvironment("viewport"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareError {
    InvalidEnvironment(&'static str),
    InvalidTolerance(&'static str),
    InvalidImage(&'static str),
    InvalidBaseline(&'static str),
}

impl fmt::Display for CompareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompareError::InvalidEnvironment(label) => write!(f, "invalid render environment: {label}"),
            CompareError::InvalidTolerance(label) => write!(f, "invalid tolerance: {label}"),
            CompareError::InvalidImage(label) => write!(f, "invalid image: {label}"),
            CompareError::InvalidBaseline(label) => write!(f, "invalid baseline: {label}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderTolerance {
    pub geometry_delta_css_px: f64,
    pub allowed_antialias_delta: u8,
    pub max_changed_region_fraction: f64,
}

impl RenderTolerance {
    pub fn validate(&self) -> Result<(), CompareError> {
        if !self.geometry_delta_css_px.is_finite() || self.geometry_delta_css_px < 0.0 {
            return Err(CompareError::InvalidTolerance("geometry delta"));
        }
        if !self.max_changed_region_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.max_changed_region_fraction)
        {
            return Err(CompareError::InvalidTolerance("changed region fraction"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SemanticControl {
    pub uid: String,
    pub role: String,
    pub label: String,
    pub clipped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SemanticNode {
    pub uid: String,
    pub kind: String,
    pub label: String,
    pub bounds_css_px: Rect,
    pub text: String,
    pub glyphs: Vec<String>,
    pub controls: Vec<SemanticControl>,
    pub effect: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl ImageFrame {
    pub fn validate(&self) -> Result<(), CompareError> {
        if self.width == 0 || self.height == 0 {
            return Err(CompareError::InvalidImage("dimensions"));
        }
        let expected = self
            .width
            .checked_mul(self.height)
            .and_then(|v| v.checked_mul(4))
            .ok_or(CompareError::InvalidImage("size overflow"))?;
        if expected != self.rgba.len() {
            return Err(CompareError::InvalidImage("rgba length"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApprovedBaseline {
    pub app: AppKind,
    pub case_id: String,
    pub environment: RenderEnvironment,
    pub semantic: Vec<SemanticNode>,
    pub reference_image: Option<ImageFrame>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CandidatePreview {
    pub app: AppKind,
    pub case_id: String,
    pub environment: RenderEnvironment,
    pub semantic: Vec<SemanticNode>,
    pub image: Option<ImageFrame>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixtureCase {
    pub baseline: Option<ApprovedBaseline>,
    pub candidate: CandidatePreview,
    pub tolerance: Option<RenderTolerance>,
    pub skipped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonVerdict {
    Passed,
    Failed,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnverifiedReason {
    MissingBaseline,
    MissingTolerance,
    InvalidTolerance(String),
    MissingFont(String),
    SkippedTest,
    EnvironmentMismatch(String),
    MissingImageBaseline,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ComparisonFailure {
    AppMismatch { expected: AppKind, actual: AppKind },
    CaseMismatch { expected: String, actual: String },
    InvalidBaseline(String),
    InvalidCandidate(String),
    MissingSemanticUid(String),
    ExtraSemanticUid(String),
    UidMismatch { expected: String, actual: String },
    GeometryDelta { uid: String, delta_css_px: f64, tolerance_css_px: f64 },
    KindChanged { uid: String, expected: String, actual: String },
    LabelChanged { uid: String, expected: String, actual: String },
    LostGlyph { uid: String, glyph: String },
    ExtraGlyph { uid: String, glyph: String },
    TextChanged { uid: String },
    MissingControl { uid: String, control_uid: String },
    ExtraControl { uid: String, control_uid: String },
    ControlChanged { uid: String, control_uid: String },
    ClippedControl { uid: String, control_uid: String },
    EffectChanged { uid: String, expected: Option<String>, actual: Option<String> },
    ImageSizeMismatch { expected: (usize, usize), actual: (usize, usize) },
    ImageChangedRegions { changed_pixels: usize, fraction: f64, max_fraction: f64 },
    InvalidImage(String),
    InvalidImageBaseline(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeometryDelta {
    pub uid: String,
    pub dx_css_px: f64,
    pub dy_css_px: f64,
    pub dw_css_px: f64,
    pub dh_css_px: f64,
    pub max_abs_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectDelta {
    pub uid: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChangedRegion {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub changed_pixels: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonReport {
    pub app: AppKind,
    pub case_id: String,
    pub verdict: ComparisonVerdict,
    pub failures: Vec<ComparisonFailure>,
    pub unverified: Option<UnverifiedReason>,
    pub geometry_deltas: Vec<GeometryDelta>,
    pub effects: Vec<EffectDelta>,
    pub changed_regions: Vec<ChangedRegion>,
    pub compared_nodes: usize,
    pub compared_pixels: usize,
    pub semantic_first: bool,
    pub image_compared: bool,
}

impl ComparisonReport {
    pub fn passed(&self) -> bool {
        self.verdict == ComparisonVerdict::Passed
    }
}

fn unverified(
    candidate: &CandidatePreview,
    baseline: Option<&ApprovedBaseline>,
    reason: UnverifiedReason,
) -> ComparisonReport {
    ComparisonReport {
        app: candidate.app.clone(),
        case_id: candidate.case_id.clone(),
        verdict: ComparisonVerdict::Unverified,
        failures: Vec::new(),
        unverified: Some(reason),
        geometry_deltas: Vec::new(),
        effects: Vec::new(),
        changed_regions: Vec::new(),
        compared_nodes: 0,
        compared_pixels: 0,
        semantic_first: true,
        image_compared: false,
    }
    .with_baseline_case(candidate, baseline)
}

impl ComparisonReport {
    fn with_baseline_case(self, candidate: &CandidatePreview, baseline: Option<&ApprovedBaseline>) -> Self {
        let mut report = self;
        if let Some(baseline) = baseline {
            report.case_id = baseline.case_id.clone();
        } else {
            report.case_id = candidate.case_id.clone();
        }
        report
    }
}

pub fn compare_fixture(case: &FixtureCase) -> ComparisonReport {
    if case.skipped {
        return unverified(&case.candidate, case.baseline.as_ref(), UnverifiedReason::SkippedTest);
    }
    let baseline = match case.baseline.as_ref() {
        Some(baseline) => baseline,
        None => return unverified(&case.candidate, None, UnverifiedReason::MissingBaseline),
    };
    let tolerance = match case.tolerance.as_ref() {
        Some(tolerance) => tolerance,
        None => return unverified(&case.candidate, Some(baseline), UnverifiedReason::MissingTolerance),
    };
    compare_previews(Some(baseline), &case.candidate, Some(tolerance))
}

pub use eval::compare_previews;


#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "compare_fixture_tests.rs"]
mod fixture_tests;
