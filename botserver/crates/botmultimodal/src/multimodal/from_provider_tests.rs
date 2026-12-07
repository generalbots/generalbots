//! Pins the BotModels client contract after #3238: the endpoint and the
//! credential are not bot settings any more, and the media cards only carry
//! the values a person can reason about.
//!
//! The settings keys are spelled out here on purpose: the test pins the names a
//! card writes, so a rename in `generator_settings.rs` has to be a decision
//! rather than a silent follow-through.

use super::*;

/// Keys the image card stores (see `generator_settings.rs`).
const IMAGE_MODEL: &str = "image-generator-model";
const IMAGE_WIDTH: &str = "image-generator-width";
const IMAGE_HEIGHT: &str = "image-generator-height";
const IMAGE_STEPS: &str = "image-generator-steps";
const IMAGE_GPU_LAYERS: &str = "image-generator-gpu-layers";

/// Keys the video card stores.
const VIDEO_MODEL: &str = "video-generator-model";
const VIDEO_FPS: &str = "video-generator-fps";
const VIDEO_FRAMES: &str = "video-generator-frames";

struct MapProvider(std::collections::HashMap<String, String>);

impl ConfigProvider for MapProvider {
    fn get_config(&self, _bot_id: &Uuid, key: &str, default: Option<&str>) -> Option<String> {
        self.0
            .get(key)
            .cloned()
            .or_else(|| default.map(str::to_string))
    }
}

fn provider(pairs: &[(&str, &str)]) -> MapProvider {
    MapProvider(
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect(),
    )
}

#[test]
fn endpoint_parts_runs_over_what_the_installer_provisions() {
    let (host, port, https) = endpoint_parts("http://127.0.0.1:8085", 8085);
    assert_eq!((host.as_str(), port, https), ("127.0.0.1", 8085, false));

    let (host, port, https) = endpoint_parts("https://botmodels.internal/", 8085);
    assert_eq!(
        (host.as_str(), port, https),
        ("botmodels.internal", 8085, true)
    );

    let (host, port, https) = endpoint_parts("http://botmodels:9999", 8085);
    assert_eq!((host.as_str(), port, https), ("botmodels", 9999, false));
}

#[test]
fn unusable_installer_endpoint_falls_back_to_loopback() {
    let (host, port, https) = endpoint_parts("", 8085);
    assert_eq!((host.as_str(), port, https), ("127.0.0.1", 8085, false));
}

#[test]
fn the_endpoint_is_never_taken_from_the_bot_settings() {
    // A bot that still carries the retired keys must use the installed
    // service, not a hand-written second instance.
    let settings = provider(&[
        ("botmodels-host", "10.0.0.1"),
        ("botmodels-port", "9999"),
        ("botmodels-https", "true"),
        (BOTMODELS_ENABLED_KEY, "true"),
    ]);
    let config = BotModelsConfig::from_provider(&settings, &Uuid::nil());
    assert!(config.enabled);
    assert_ne!(config.host, "10.0.0.1");
    assert_ne!(config.port, 9999);
    assert_eq!(config.base_url(), botcore::config::botmodels_base_url());
}

#[test]
fn only_an_explicit_off_value_disables_the_service() {
    let unset = provider(&[]);
    assert!(
        BotModelsConfig::from_provider(&unset, &Uuid::nil()).enabled,
        "a stack without the setting inherits the installed service"
    );

    let off = provider(&[(BOTMODELS_ENABLED_KEY, "false")]);
    assert!(!BotModelsConfig::from_provider(&off, &Uuid::nil()).enabled);

    let on = provider(&[(BOTMODELS_ENABLED_KEY, "TRUE")]);
    assert!(BotModelsConfig::from_provider(&on, &Uuid::nil()).enabled);
}

#[test]
fn media_cards_keep_their_documented_defaults() {
    let empty = provider(&[]);
    let image = ImageGeneratorConfig::from_provider(&empty, &Uuid::nil());
    assert_eq!(image.steps, 4);
    assert_eq!((image.width, image.height), (512, 512));
    assert_eq!(image.gpu_layers, 20);
    assert_eq!(image.batch_size, 1);

    let video = VideoGeneratorConfig::from_provider(&empty, &Uuid::nil());
    assert_eq!(video.frames, 24);
    assert_eq!(video.fps, 8);
    assert_eq!((video.width, video.height), (320, 576));
    assert_eq!(video.gpu_layers, 15);
    assert_eq!(video.batch_size, 1);
}

#[test]
fn media_cards_read_their_settings() {
    let settings = provider(&[
        (IMAGE_MODEL, "sdxl-turbo.safetensors"),
        (IMAGE_WIDTH, "768"),
        (IMAGE_HEIGHT, "1024"),
        (IMAGE_STEPS, "6"),
        (IMAGE_GPU_LAYERS, "32"),
        (VIDEO_MODEL, "svd.gguf"),
        (VIDEO_FPS, "12"),
    ]);
    let image = ImageGeneratorConfig::from_provider(&settings, &Uuid::nil());
    assert_eq!(image.model, "sdxl-turbo.safetensors");
    assert_eq!((image.width, image.height), (768, 1024));
    assert_eq!(image.steps, 6);
    assert_eq!(image.gpu_layers, 32);

    let video = VideoGeneratorConfig::from_provider(&settings, &Uuid::nil());
    assert_eq!(video.model, "svd.gguf");
    assert_eq!(video.fps, 12);
}

#[test]
fn a_typo_in_a_number_keeps_the_default() {
    // `-3` is not a `u32`, and `big` is not a number at all.
    let settings = provider(&[(IMAGE_WIDTH, "big"), (VIDEO_FRAMES, "-3")]);
    let image = ImageGeneratorConfig::from_provider(&settings, &Uuid::nil());
    assert_eq!(image.width, 512);
    let video = VideoGeneratorConfig::from_provider(&settings, &Uuid::nil());
    assert_eq!(video.frames, 24);
}

#[test]
fn the_client_sources_do_not_read_the_retired_botmodels_keys() {
    let sources = [
        ("from_provider.rs", include_str!("from_provider.rs")),
        (
            "generator_settings.rs",
            include_str!("generator_settings.rs"),
        ),
    ];
    let retired = [
        "botmodels-host",
        "botmodels-port",
        "botmodels-https",
        "botmodels-api-key",
        "image-generator-batch-size",
        "video-generator-batch-size",
    ];
    for (file, source) in sources {
        for key in retired {
            let quoted = format!("\"{key}\"");
            assert!(
                !source.contains(&quoted),
                "{file} reads the retired config key {key} (#3238)"
            );
        }
    }
}
