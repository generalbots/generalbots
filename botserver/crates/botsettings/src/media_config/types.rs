//! The values of the Settings → Media cards (#3238).
//!
//! The image and video generators used to be configured from `config.csv`, so
//! the only way to change a size or a step count was to edit a file in Drive.
//! These types are the card contract: they carry the documented defaults, read
//! a stored value back, and reject a value the bundled pythonbox cannot use
//! instead of silently clamping it.
//!
//! Pure by design — the handlers in `mod.rs` do the storage — so every default
//! and every bound is pinned by `types_tests.rs` without a database.

use serde::{Deserialize, Serialize};

/// Lower/upper bound of an output dimension in pixels.
pub const DIMENSION_RANGE: (u32, u32) = (64, 2048);
/// Sampling steps accepted by the image card.
pub const STEPS_RANGE: (u32, u32) = (1, 100);
/// GPU layers accepted by either card (0 = CPU only).
pub const GPU_LAYERS_RANGE: (u32, u32) = (0, 200);
/// Frames per second accepted by the video card.
pub const FPS_RANGE: (u32, u32) = (1, 60);
/// Frame count accepted by the video card.
pub const FRAMES_RANGE: (u32, u32) = (1, 240);
/// Longest model reference the card accepts.
pub const MODEL_MAX_LEN: usize = 128;

/// Settings key of the media service switch.
pub const ENABLED_KEY: &str = "botmodels-enabled";

/// Image card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSettings {
    /// Model reference; empty keeps the pythonbox default.
    #[serde(default)]
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub gpu_layers: u32,
}

impl Default for ImageSettings {
    fn default() -> Self {
        Self {
            model: String::new(),
            width: 512,
            height: 512,
            steps: 4,
            gpu_layers: 20,
        }
    }
}

/// Video card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSettings {
    /// Model reference; empty keeps the pythonbox default.
    #[serde(default)]
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u32,
    pub gpu_layers: u32,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            model: String::new(),
            width: 320,
            height: 576,
            fps: 8,
            frames: 24,
            gpu_layers: 15,
        }
    }
}

/// A validation failure carrying the field a person has to fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub field: &'static str,
    pub code: &'static str,
}

impl ImageSettings {
    pub fn validate(&self) -> Result<(), FieldError> {
        in_range("image.width", self.width, DIMENSION_RANGE)?;
        in_range("image.height", self.height, DIMENSION_RANGE)?;
        in_range("image.steps", self.steps, STEPS_RANGE)?;
        in_range("image.gpu_layers", self.gpu_layers, GPU_LAYERS_RANGE)?;
        valid_model("image.model", &self.model)
    }
}

impl VideoSettings {
    pub fn validate(&self) -> Result<(), FieldError> {
        in_range("video.width", self.width, DIMENSION_RANGE)?;
        in_range("video.height", self.height, DIMENSION_RANGE)?;
        in_range("video.fps", self.fps, FPS_RANGE)?;
        in_range("video.frames", self.frames, FRAMES_RANGE)?;
        in_range("video.gpu_layers", self.gpu_layers, GPU_LAYERS_RANGE)?;
        valid_model("video.model", &self.model)
    }
}

impl ImageSettings {
    /// Read the card from stored settings; a stored value that is not a number
    /// keeps the default, exactly like the media client does at generation
    /// time, so the card never shows `0` for a broken row.
    pub fn from_lookup(read: impl Fn(&str) -> Option<String>) -> Self {
        let default = Self::default();
        Self {
            model: text(read("image-generator-model")),
            width: number(read("image-generator-width"), default.width),
            height: number(read("image-generator-height"), default.height),
            steps: number(read("image-generator-steps"), default.steps),
            gpu_layers: number(read("image-generator-gpu-layers"), default.gpu_layers),
        }
    }

    /// Stored pairs, in the key names the importer and the client use.
    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("image-generator-model", self.model.clone()),
            ("image-generator-width", self.width.to_string()),
            ("image-generator-height", self.height.to_string()),
            ("image-generator-steps", self.steps.to_string()),
            ("image-generator-gpu-layers", self.gpu_layers.to_string()),
        ]
    }
}

impl VideoSettings {
    pub fn from_lookup(read: impl Fn(&str) -> Option<String>) -> Self {
        let default = Self::default();
        Self {
            model: text(read("video-generator-model")),
            width: number(read("video-generator-width"), default.width),
            height: number(read("video-generator-height"), default.height),
            fps: number(read("video-generator-fps"), default.fps),
            frames: number(read("video-generator-frames"), default.frames),
            gpu_layers: number(read("video-generator-gpu-layers"), default.gpu_layers),
        }
    }

    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("video-generator-model", self.model.clone()),
            ("video-generator-width", self.width.to_string()),
            ("video-generator-height", self.height.to_string()),
            ("video-generator-fps", self.fps.to_string()),
            ("video-generator-frames", self.frames.to_string()),
            ("video-generator-gpu-layers", self.gpu_layers.to_string()),
        ]
    }
}

fn in_range(field: &'static str, value: u32, range: (u32, u32)) -> Result<(), FieldError> {
    if value >= range.0 && value <= range.1 {
        return Ok(());
    }
    Err(FieldError {
        field,
        code: "out_of_range",
    })
}

fn valid_model(field: &'static str, model: &str) -> Result<(), FieldError> {
    let model = model.trim();
    if model.is_empty() {
        return Ok(());
    }
    let allowed = model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
    if !allowed || model.len() > MODEL_MAX_LEN || model.contains("..") {
        return Err(FieldError {
            field,
            code: "invalid_model",
        });
    }
    Ok(())
}

fn text(value: Option<String>) -> String {
    value
        .map(|value| value.trim().to_string())
        .unwrap_or_default()
}

fn number(value: Option<String>, default: u32) -> u32 {
    value
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(default)
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
