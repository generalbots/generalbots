//! Deterministic offline render-comparison seam for DOCX fidelity (#4258).
//!
//! The product's first render of the saved bytes and Word's render of the same
//! saved bytes are recorded separately as [`RenderObservation`] manifests with
//! explicit page metrics, header/footer selection, printed page numbers, text
//! bounds, floating-object bounds and optional raster frames. Comparison uses
//! predeclared [`RenderTolerances`]; a missing page, object or label always
//! fails, and only antialias-sized raster deltas may be masked.

use serde::{Deserialize, Serialize};

pub const PRODUCT_RENDER_SOURCE: &str = "product-first-render";
pub const WORD_RENDER_SOURCE: &str = "word-saved-bytes";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageObservation {
    pub page: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    #[serde(default)]
    pub header: Option<String>,
    #[serde(default)]
    pub footer: Option<String>,
    #[serde(default)]
    pub printed_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextObservation {
    pub id: String,
    pub page: usize,
    pub label: String,
    pub text: String,
    #[serde(default)]
    pub printed_number: Option<String>,
    pub bounds: RenderBounds,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectObservation {
    pub id: String,
    pub kind: String,
    pub page: usize,
    #[serde(default)]
    pub text: Option<String>,
    pub bounds: RenderBounds,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterFrame {
    pub page: usize,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderObservation {
    pub case_id: String,
    pub source: String,
    pub document_sha256: String,
    #[serde(default)]
    pub pages: Vec<PageObservation>,
    #[serde(default)]
    pub text_bounds: Vec<TextObservation>,
    #[serde(default)]
    pub objects: Vec<ObjectObservation>,
    #[serde(default)]
    pub raster_frames: Vec<RasterFrame>,
}

/// Predeclared comparison tolerances. They must come from the pinned case
/// manifest, never be widened inside the comparator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderTolerances {
    pub text_bounds_pt: f64,
    pub object_bounds_pt: f64,
    pub paper_metrics_pt: f64,
    pub allowed_antialias_delta: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderComparisonReport {
    pub passed: bool,
    pub errors: Vec<String>,
    pub compared_pages: usize,
    pub compared_text: usize,
    pub compared_objects: usize,
    pub masked_antialias_pixels: usize,
    pub document_sha256: String,
}

pub fn parse_render_observation(json: &str) -> Result<RenderObservation, String> {
    serde_json::from_str(json).map_err(|error| format!("render observation JSON: {error}"))
}

pub fn parse_render_tolerances(json: &str) -> Result<RenderTolerances, String> {
    serde_json::from_str(json).map_err(|error| format!("render tolerances JSON: {error}"))
}

fn tolerance_error(label: &str, value: f64) -> Option<String> {
    if !value.is_finite() || value <= 0.0 {
        Some(format!("{label} tolerance must be predeclared and positive (got {value})"))
    } else {
        None
    }
}

pub fn validate_tolerances(tolerances: &RenderTolerances) -> Result<(), String> {
    let mut errors = Vec::new();
    for (label, value) in [
        ("text bounds", tolerances.text_bounds_pt),
        ("object bounds", tolerances.object_bounds_pt),
        ("paper metrics", tolerances.paper_metrics_pt),
    ] {
        if let Some(error) = tolerance_error(label, value) {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[path = "docx_render_compare_eval.rs"]
mod eval;
pub use eval::compare_render_observations;

#[cfg(test)]
#[path = "docx_render_compare_tests.rs"]
mod tests;
