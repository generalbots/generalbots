//! The keys and defaults of the image/video cards in Settings → Media (#3238).
//!
//! The generated-media feature used to be configured from `config.csv`, which
//! made every value invisible in the app. The two cards now own the model, the
//! output size, the sampling steps (image) / frames+fps (video) and the GPU
//! offload; the batch size is derived because the bundled pythonbox renders one
//! item per request.

use super::*;

// ── image ────────────────────────────────────────────────────────────────

pub(crate) const IMAGE_MODEL_KEY: &str = "image-generator-model";
pub(crate) const IMAGE_STEPS_KEY: &str = "image-generator-steps";
pub(crate) const IMAGE_WIDTH_KEY: &str = "image-generator-width";
pub(crate) const IMAGE_HEIGHT_KEY: &str = "image-generator-height";
pub(crate) const IMAGE_GPU_LAYERS_KEY: &str = "image-generator-gpu-layers";

pub(crate) const IMAGE_DEFAULT_STEPS: u32 = 4;
pub(crate) const IMAGE_DEFAULT_WIDTH: u32 = 512;
pub(crate) const IMAGE_DEFAULT_HEIGHT: u32 = 512;
pub(crate) const IMAGE_DEFAULT_GPU_LAYERS: u32 = 20;

// ── video ────────────────────────────────────────────────────────────────

pub(crate) const VIDEO_MODEL_KEY: &str = "video-generator-model";
pub(crate) const VIDEO_FRAMES_KEY: &str = "video-generator-frames";
pub(crate) const VIDEO_FPS_KEY: &str = "video-generator-fps";
pub(crate) const VIDEO_WIDTH_KEY: &str = "video-generator-width";
pub(crate) const VIDEO_HEIGHT_KEY: &str = "video-generator-height";
pub(crate) const VIDEO_GPU_LAYERS_KEY: &str = "video-generator-gpu-layers";

pub(crate) const VIDEO_DEFAULT_FRAMES: u32 = 24;
pub(crate) const VIDEO_DEFAULT_FPS: u32 = 8;
pub(crate) const VIDEO_DEFAULT_WIDTH: u32 = 320;
pub(crate) const VIDEO_DEFAULT_HEIGHT: u32 = 576;
pub(crate) const VIDEO_DEFAULT_GPU_LAYERS: u32 = 15;

// ── derived ──────────────────────────────────────────────────────────────

/// One item per request: not offered by the media cards, therefore derived.
pub(crate) const BATCH_SIZE: u32 = 1;

/// A model setting, or an empty string when the card leaves it blank (the
/// pythonbox then keeps its own default model).
pub(crate) fn model(provider: &dyn ConfigProvider, bot_id: &Uuid, key: &str) -> String {
    provider
        .get_config(bot_id, key, None)
        .map(|value| value.trim().to_string())
        .unwrap_or_default()
}

/// A numeric setting, keeping the documented default when it is absent or not
/// a number — a typo in the card must not zero a size or a step count.
pub(crate) fn number(provider: &dyn ConfigProvider, bot_id: &Uuid, key: &str, default: u32) -> u32 {
    let raw = provider.get_config(bot_id, key, None).unwrap_or_default();
    let value = raw.trim();
    if value.is_empty() {
        return default;
    }
    match value.parse::<u32>() {
        Ok(parsed) => parsed,
        Err(err) => {
            log::warn!("{key} setting {value:?} is not a number ({err}); using {default}");
            default
        }
    }
}
