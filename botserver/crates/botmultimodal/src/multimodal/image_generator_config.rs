use super::generator_settings::*;
use super::*;

impl ImageGeneratorConfig {
    /// Settings → Media (image card) owns model, size, steps and GPU offload;
    /// the batch size is derived (#3238).
    pub fn from_provider(provider: &dyn ConfigProvider, bot_id: &Uuid) -> Self {
        Self {
            model: model(provider, bot_id, IMAGE_MODEL_KEY),
            steps: number(provider, bot_id, IMAGE_STEPS_KEY, IMAGE_DEFAULT_STEPS),
            width: number(provider, bot_id, IMAGE_WIDTH_KEY, IMAGE_DEFAULT_WIDTH),
            height: number(provider, bot_id, IMAGE_HEIGHT_KEY, IMAGE_DEFAULT_HEIGHT),
            gpu_layers: number(
                provider,
                bot_id,
                IMAGE_GPU_LAYERS_KEY,
                IMAGE_DEFAULT_GPU_LAYERS,
            ),
            batch_size: BATCH_SIZE,
        }
    }
}
