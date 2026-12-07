use super::generator_settings::*;
use super::*;

impl VideoGeneratorConfig {
    /// Settings → Media (video card) owns model, size, frames, fps and GPU
    /// offload; the batch size is derived (#3238).
    pub fn from_provider(provider: &dyn ConfigProvider, bot_id: &Uuid) -> Self {
        Self {
            model: model(provider, bot_id, VIDEO_MODEL_KEY),
            frames: number(provider, bot_id, VIDEO_FRAMES_KEY, VIDEO_DEFAULT_FRAMES),
            fps: number(provider, bot_id, VIDEO_FPS_KEY, VIDEO_DEFAULT_FPS),
            width: number(provider, bot_id, VIDEO_WIDTH_KEY, VIDEO_DEFAULT_WIDTH),
            height: number(provider, bot_id, VIDEO_HEIGHT_KEY, VIDEO_DEFAULT_HEIGHT),
            gpu_layers: number(
                provider,
                bot_id,
                VIDEO_GPU_LAYERS_KEY,
                VIDEO_DEFAULT_GPU_LAYERS,
            ),
            batch_size: BATCH_SIZE,
        }
    }
}
