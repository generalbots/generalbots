//! Serializable scene geometry and options for the slides scene adapter.

use botooxml::scene::SceneError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub enum SlideSceneAdapterError {
    Scene(SceneError),
    Package(String),
    AnimationPlaybackRefused,
}

impl std::fmt::Display for SlideSceneAdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scene(error) => write!(f, "{error}"),
            Self::Package(message) => write!(f, "cannot open presentation package: {message}"),
            Self::AnimationPlaybackRefused => {
                f.write_str("a static slide scene cannot validate animation playback")
            }
        }
    }
}

impl std::error::Error for SlideSceneAdapterError {}

impl From<SceneError> for SlideSceneAdapterError {
    fn from(error: SceneError) -> Self {
        Self::Scene(error)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlideSceneOptions {
    pub hit_expansion_css_px: f64,
    pub default_width_css_px: f64,
    pub default_height_css_px: f64,
}

impl Default for SlideSceneOptions {
    fn default() -> Self {
        Self {
            hit_expansion_css_px: 4.0,
            default_width_css_px: 1280.0,
            default_height_css_px: 720.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresentationSceneGeometry {
    pub slide_count: usize,
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub theme_font_family: String,
    pub slides: Vec<SlideSceneGeometry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideSceneGeometry {
    pub slide_index: usize,
    pub slide_name: String,
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub theme_font_family: String,
    pub shapes: Vec<SceneShapeGeometry>,
    pub hit_targets: Vec<SceneHitGeometry>,
    pub diagnostics: Vec<SceneDiagnostic>,
    pub static_frame_only: bool,
    pub animation_playback_validated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneShapeGeometry {
    pub uid: u32,
    pub name: String,
    pub origin: String,
    pub placeholder: Option<ScenePlaceholder>,
    pub authored_bounds_css_px: SceneRect,
    pub transform: SceneTransform,
    pub rotation_deg: f64,
    pub z_index: i32,
    pub stacking_order: usize,
    pub fill: Option<SceneColor>,
    pub crop: Option<SceneCrop>,
    pub text: Option<SceneTextBox>,
    pub unsupported: Vec<SceneDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenePlaceholder {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idx: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneRect {
    pub x_css_px: f64,
    pub y_css_px: f64,
    pub width_css_px: f64,
    pub height_css_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneTransform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e_css_px: f64,
    pub f_css_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneCrop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneTextBox {
    pub paragraphs: Vec<String>,
    pub font_family: Option<String>,
    pub font_size_css_px: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<SceneColor>,
    pub direction: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneDiagnostic {
    pub kind: String,
    pub source: String,
    pub preserved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneHitGeometry {
    pub uid: u32,
    pub authored_bounds_css_px: SceneRect,
    pub hit_bounds_css_px: SceneRect,
    pub expanded_css_px: f64,
}
