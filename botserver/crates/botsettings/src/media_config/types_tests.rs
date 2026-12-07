//! Pins the card contract of Settings → Media (#3238): defaults, stored
//! round-trip, and the bounds that turn a typo into a message for the field.

use super::*;

fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: std::collections::HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    move |key: &str| map.get(key).cloned()
}

#[test]
fn an_empty_installation_shows_the_documented_defaults() {
    let image = ImageSettings::from_lookup(lookup(&[]));
    assert_eq!(image, ImageSettings::default());
    assert_eq!((image.width, image.height), (512, 512));
    assert_eq!(image.steps, 4);
    assert_eq!(image.gpu_layers, 20);

    let video = VideoSettings::from_lookup(lookup(&[]));
    assert_eq!(video, VideoSettings::default());
    assert_eq!((video.width, video.height), (320, 576));
    assert_eq!((video.fps, video.frames), (8, 24));
    assert_eq!(video.gpu_layers, 15);
}

#[test]
fn stored_values_are_read_back() {
    let image = ImageSettings::from_lookup(lookup(&[
        ("image-generator-model", "sdxl-turbo.safetensors"),
        ("image-generator-width", "768"),
        ("image-generator-steps", "8"),
    ]));
    assert_eq!(image.model, "sdxl-turbo.safetensors");
    assert_eq!(image.width, 768);
    assert_eq!(image.steps, 8);
    assert_eq!(image.height, 512, "unset fields keep the default");
}

#[test]
fn a_broken_row_does_not_zero_the_card() {
    let video = VideoSettings::from_lookup(lookup(&[
        ("video-generator-width", "wide"),
        ("video-generator-fps", ""),
    ]));
    assert_eq!(video.width, 320);
    assert_eq!(video.fps, 8);
}

#[test]
fn the_pairs_round_trip_through_the_reader() {
    let image = ImageSettings {
        model: "flux.safetensors".to_string(),
        width: 640,
        height: 480,
        steps: 6,
        gpu_layers: 12,
    };
    let pairs: Vec<(String, String)> = image
        .to_pairs()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    assert_eq!(ImageSettings::from_lookup(lookup(&borrowed)), image);

    let video = VideoSettings {
        model: String::new(),
        width: 384,
        height: 256,
        fps: 16,
        frames: 48,
        gpu_layers: 0,
    };
    let pairs: Vec<(String, String)> = video
        .to_pairs()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    assert_eq!(VideoSettings::from_lookup(lookup(&borrowed)), video);
}

#[test]
fn defaults_are_valid() {
    assert!(ImageSettings::default().validate().is_ok());
    assert!(VideoSettings::default().validate().is_ok());
}

#[test]
fn out_of_range_values_name_the_field() {
    let image = ImageSettings {
        width: 8,
        ..ImageSettings::default()
    };
    let err = image.validate().expect_err("8 px is below the floor");
    assert_eq!(err.field, "image.width");
    assert_eq!(err.code, "out_of_range");

    let video = VideoSettings {
        fps: 120,
        ..VideoSettings::default()
    };
    assert_eq!(video.validate().expect_err("120 fps").field, "video.fps");

    let frames = VideoSettings {
        frames: 0,
        ..VideoSettings::default()
    };
    assert_eq!(
        frames.validate().expect_err("0 frames").field,
        "video.frames"
    );
}

#[test]
fn a_model_reference_cannot_escape_its_directory() {
    let long = "a".repeat(129);
    for model in ["../../etc/passwd", "model file.gguf", long.as_str()] {
        let image = ImageSettings {
            model: model.to_string(),
            ..ImageSettings::default()
        };
        let err = image.validate().expect_err("must be refused");
        assert_eq!(err.field, "image.model");
        assert_eq!(err.code, "invalid_model");
    }
    let ok = ImageSettings {
        model: "sub/dir/flux-dev-Q4.gguf".to_string(),
        ..ImageSettings::default()
    };
    assert!(ok.validate().is_ok());
}

#[test]
fn the_batch_size_is_not_a_card_field() {
    let image = ImageSettings::default().to_pairs();
    let video = VideoSettings::default().to_pairs();
    let keys: Vec<&str> = image
        .iter()
        .chain(video.iter())
        .map(|(key, _)| *key)
        .collect();
    assert!(!keys.iter().any(|key| key.contains("batch-size")));
    assert_eq!(keys.len(), 11, "5 image fields + 6 video fields");
}
