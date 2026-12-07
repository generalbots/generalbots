//! Pins **Settings → Model** (#3236).
//!
//! The panel body is pure, so the contract the suite UI relies on — resolved
//! value, documented default, accepted range, which fields are stored, which
//! engine values are read-only — is checked here instead of in a browser run.

use super::*;
use crate::on_device_ai::launch_plan::Placement;
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

fn map(rows: &[(&str, &str)]) -> HashMap<String, String> {
    rows.iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

fn engine_rows() -> Vec<DerivedValue> {
    derived_values("/opt/gbo", None)
}

#[test]
fn an_empty_panel_shows_the_defaults_the_read_path_uses() {
    let payload = payload(Uuid::nil(), &HashMap::new(), &engine_rows());
    assert_eq!(
        payload["settings"]["temperature"],
        json_number(DEFAULT_TEMPERATURE)
    );
    assert_eq!(
        payload["settings"]["cache"]["enabled"],
        json!(DEFAULT_CACHE_ENABLED)
    );
    assert_eq!(
        payload["settings"]["cache"]["semantic"],
        json!(DEFAULT_CACHE_SEMANTIC)
    );
    assert_eq!(
        payload["settings"]["cache"]["threshold"],
        json_number(DEFAULT_CACHE_THRESHOLD)
    );
    assert_eq!(
        payload["settings"]["cache"]["ttl"],
        json!(DEFAULT_CACHE_TTL_SECONDS)
    );
    // Every default is also published as a default, so the UI can say
    // "inherited" instead of showing a stored value.
    assert_eq!(
        payload["defaults"]["cache"]["threshold"],
        json_number(DEFAULT_CACHE_THRESHOLD)
    );
    let stored = payload["stored"].as_object().expect("stored is an object");
    assert_eq!(stored.len(), 5);
    assert!(stored.values().all(|flag| flag == &Value::Bool(false)));
    assert_eq!(payload["restart_required"], json!(false));
}

#[test]
fn a_stored_cache_and_temperature_are_shown_and_marked_as_stored() {
    let stored = map(&[
        (KEY_TEMPERATURE, "0.2"),
        (KEY_CACHE_ENABLED, "false"),
        (KEY_CACHE_SEMANTIC, "TRUE"),
        (KEY_CACHE_THRESHOLD, "0.92"),
        (KEY_CACHE_TTL, "600"),
    ]);
    let payload = payload(Uuid::nil(), &stored, &engine_rows());
    assert_eq!(payload["settings"]["temperature"], json_number(0.2));
    assert_eq!(payload["settings"]["cache"]["enabled"], json!(false));
    assert_eq!(payload["settings"]["cache"]["semantic"], json!(true));
    assert_eq!(payload["settings"]["cache"]["threshold"], json_number(0.92));
    assert_eq!(payload["settings"]["cache"]["ttl"], json!(600));
    for key in [
        KEY_TEMPERATURE,
        KEY_CACHE_ENABLED,
        KEY_CACHE_SEMANTIC,
        KEY_CACHE_THRESHOLD,
        KEY_CACHE_TTL,
    ] {
        assert_eq!(payload["stored"][key], Value::Bool(true), "{key}");
    }
}

#[test]
fn a_stored_value_the_runtime_cannot_use_falls_back_to_the_default() {
    // A hand-edited row must not make the panel promise something the read
    // path would replace.
    let stored = map(&[
        (KEY_TEMPERATURE, "9"),
        (KEY_CACHE_THRESHOLD, "1.4"),
        (KEY_CACHE_TTL, "0"),
        (KEY_CACHE_ENABLED, "maybe"),
    ]);
    let cache = CacheSettings::from_map(&stored);
    assert_eq!(cache, CacheSettings::default());
    let payload = payload(Uuid::nil(), &stored, &engine_rows());
    assert_eq!(
        payload["settings"]["temperature"],
        json_number(DEFAULT_TEMPERATURE)
    );
}

#[test]
fn an_update_stores_every_sent_field_and_keeps_the_absent_ones() {
    let update = ModelUpdate {
        cache_enabled: Some(false),
        cache_semantic: Some(true),
        cache_threshold: Some(0.9),
        cache_ttl: Some(900),
        ..ModelUpdate::default()
    };
    assert_eq!(
        update.rows().expect("every value is in range"),
        vec![
            (KEY_CACHE_ENABLED, "false".to_string()),
            (KEY_CACHE_SEMANTIC, "true".to_string()),
            (KEY_CACHE_THRESHOLD, "0.9".to_string()),
            (KEY_CACHE_TTL, "900".to_string()),
        ]
    );
    assert!(ModelUpdate::default()
        .rows()
        .expect("nothing to write")
        .is_empty());
}

#[test]
fn every_out_of_range_value_is_refused_not_defaulted() {
    let cases = [
        (
            ModelUpdate {
                temperature: Some(-0.1),
                ..ModelUpdate::default()
            },
            "temperature",
            "invalid_temperature",
        ),
        (
            ModelUpdate {
                temperature: Some(2.5),
                ..ModelUpdate::default()
            },
            "temperature",
            "invalid_temperature",
        ),
        (
            ModelUpdate {
                cache_threshold: Some(0.0),
                ..ModelUpdate::default()
            },
            "cache_threshold",
            "invalid_cache_threshold",
        ),
        (
            ModelUpdate {
                cache_threshold: Some(1.5),
                ..ModelUpdate::default()
            },
            "cache_threshold",
            "invalid_cache_threshold",
        ),
        (
            ModelUpdate {
                cache_ttl: Some(MIN_CACHE_TTL_SECONDS - 1),
                ..ModelUpdate::default()
            },
            "cache_ttl",
            "invalid_cache_ttl",
        ),
        (
            ModelUpdate {
                cache_ttl: Some(MAX_CACHE_TTL_SECONDS + 1),
                ..ModelUpdate::default()
            },
            "cache_ttl",
            "invalid_cache_ttl",
        ),
    ];
    for (update, field, code) in cases {
        assert_eq!(update.rows(), Err(Refused::new(field, code)), "{field}");
    }
}

#[test]
fn the_stored_row_reads_like_the_number_that_was_typed() {
    let update = ModelUpdate {
        temperature: Some(0.70),
        cache_threshold: Some(0.85),
        ..ModelUpdate::default()
    };
    let rows = update.rows().expect("in range");
    assert_eq!(
        rows,
        vec![
            (KEY_TEMPERATURE, "0.7".to_string()),
            (KEY_CACHE_THRESHOLD, "0.85".to_string()),
        ]
    );
    // And a rounded value reads back as the same number, not as 0.85000002.
    let payload = payload(
        Uuid::nil(),
        &map(&[(KEY_CACHE_THRESHOLD, "0.85")]),
        &engine_rows(),
    );
    assert_eq!(payload["settings"]["cache"]["threshold"], json_number(0.85));
}

#[test]
fn the_engine_values_are_read_only_and_cover_every_llm_server_key() {
    let rows = engine_rows();
    let keys: Vec<&str> = rows.iter().map(|row| row.key).collect();
    for key in [
        "llm-server",
        "llm-server-path",
        "llm-server-ctx-size",
        "llm-server-gpu-layers",
        "llm-server-parallel",
        "llm-server-ubatch-size",
        "llm-server-cont-batching",
        "llm-server-mlock",
        "llm-server-no-mmap",
        "llm-server-reasoning-format",
        "llm-server-n-moe",
        "llm-server-n-predict",
    ] {
        assert!(keys.contains(&key), "{key} has no derived row");
    }
    assert_eq!(keys.len(), 12, "one row per retired llm-server key");
    // Every row names where its value comes from, so the UI can label it.
    for row in &rows {
        assert!(
            ["engine", "host", "model", "limits", "stack"].contains(&row.source),
            "{} has an unknown source '{}'",
            row.key,
            row.source
        );
    }
    // The binary path follows the stack layout of this installation.
    let engine = rows
        .iter()
        .find(|row| row.key == "llm-server")
        .expect("the engine directory is listed");
    assert_eq!(engine.value.as_deref(), Some("/opt/gbo/bin/llm"));
}

#[test]
fn a_measured_launch_replaces_the_engine_defaults() {
    let launch = LaunchRecord {
        model_file: "model.gguf".to_string(),
        model_mib: 4096,
        ctx_size: "16384".to_string(),
        gpu_layers: "auto".to_string(),
        vram_free_before_mib: Some(8192),
        vram_free_after_mib: Some(2048),
        placement: Placement::Gpu,
        offloaded_layers: Some("33/33".to_string()),
        projected_vram_mib: Some(6000),
        log_mark: 0,
    };
    let rows = derived_values("/opt/gbo", Some(&launch));
    let value = |key: &str| {
        rows.iter()
            .find(|row| row.key == key)
            .and_then(|row| row.value.clone())
    };
    assert_eq!(value("llm-server-ctx-size").as_deref(), Some("16384"));
    assert_eq!(value("llm-server-gpu-layers").as_deref(), Some("auto"));
    // Nothing measured yet: no number is invented for the engine default.
    let cold = derived_values("/opt/gbo", None);
    let cold_value = |key: &str| {
        cold.iter()
            .find(|row| row.key == key)
            .and_then(|row| row.value.clone())
    };
    assert_eq!(cold_value("llm-server-ctx-size"), None);
}
