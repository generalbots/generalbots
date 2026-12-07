//! What **Settings → Model** shows and stores beyond the model choice
//! (#3236, epic #3233).
//!
//! Three groups of values, one screen:
//!
//! | key | screen | owner | default |
//! |-----|--------|-------|---------|
//! | `llm-temperature` | Model → Generation | this panel | `0.7` |
//! | `llm-cache` | Model → Response cache | this panel | `true` |
//! | `llm-cache-semantic` | Model → Response cache | this panel | `false` |
//! | `llm-cache-threshold` | Model → Response cache | this panel | `0.85` |
//! | `llm-cache-ttl` | Model → Response cache | this panel | `3600` s |
//! | `llm-server*` | Model → Advanced (read-only) | the installed engine | — |
//!
//! The first five are operator settings and this module is their only writer.
//! The `llm-server*` keys are **not** settings: the engine binary, the context,
//! the GPU offload and the batching flags come from the installed engine and
//! this computer. They are shown behind the “advanced” disclosure so an
//! operator can see what the engine actually started with, and nothing here
//! stores them — a copy in the settings store would pin a stale value after the
//! next engine update.
//!
//! The cache defaults are the ones the read path uses: `botllm::cache` reads
//! `llm-cache` with `true`, `llm-cache-semantic` with `false`,
//! `llm-cache-threshold` with `0.85` and `llm-cache-ttl` with `3600`
//! (`botserver/src/main_module/llm_setup.rs`, `botllm/src/cache/with_db_pool.rs`).
//! Keeping the same numbers here is what lets the panel say “this is what the
//! next message uses”.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::on_device_ai::launch_plan::{self, LaunchRecord};
use crate::settings_scope::stored_flags;

/// A request field this panel refuses; the type is shared with the other
/// Settings panels ([`crate::settings_scope`]).
pub use crate::settings_scope::Refused;

/// Sampling temperature of the selected model.
pub const KEY_TEMPERATURE: &str = "llm-temperature";
/// Exact-match response cache toggle.
pub const KEY_CACHE_ENABLED: &str = "llm-cache";
/// Semantic (embedding) response cache toggle.
pub const KEY_CACHE_SEMANTIC: &str = "llm-cache-semantic";
/// Similarity a cached answer needs to be reused.
pub const KEY_CACHE_THRESHOLD: &str = "llm-cache-threshold";
/// How long a cached answer stays valid.
pub const KEY_CACHE_TTL: &str = "llm-cache-ttl";

/// Temperature the bot editor and the console have always shown.
pub const DEFAULT_TEMPERATURE: f32 = 0.7;
/// The cache is on when the bot has no stored value (`is_cache_enabled`).
pub const DEFAULT_CACHE_ENABLED: bool = true;
/// Semantic matching is opt-in: it needs the embedding engine.
pub const DEFAULT_CACHE_SEMANTIC: bool = false;
/// Closeness at which a cached answer is reused.
pub const DEFAULT_CACHE_THRESHOLD: f32 = 0.85;
/// Lifetime of a cached answer, in seconds.
pub const DEFAULT_CACHE_TTL_SECONDS: u64 = 3600;

/// Every provider API accepts `0..=2`; outside it the request is rejected.
pub const MIN_TEMPERATURE: f32 = 0.0;
pub const MAX_TEMPERATURE: f32 = 2.0;
/// A similarity of `0` would reuse the first answer for every question; above
/// `1` nothing can ever match.
pub const MIN_CACHE_THRESHOLD: f32 = 0.01;
pub const MAX_CACHE_THRESHOLD: f32 = 1.0;
/// An answer that expires within a minute costs more to store than it saves.
pub const MIN_CACHE_TTL_SECONDS: u64 = 60;
/// Thirty days: longer than that, the answer is older than the model.
pub const MAX_CACHE_TTL_SECONDS: u64 = 2_592_000;

/// The response-cache half of **Settings → Model**, already resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CacheSettings {
    pub enabled: bool,
    pub semantic: bool,
    pub threshold: f32,
    pub ttl: u64,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_CACHE_ENABLED,
            semantic: DEFAULT_CACHE_SEMANTIC,
            threshold: DEFAULT_CACHE_THRESHOLD,
            ttl: DEFAULT_CACHE_TTL_SECONDS,
        }
    }
}

impl CacheSettings {
    /// Resolve the cache from stored rows. Pure: nothing but `stored` is read,
    /// so the process environment cannot change the answer. A stored value the
    /// runtime could not use falls back to the default instead of propagating.
    pub fn from_map(stored: &HashMap<String, String>) -> Self {
        let defaults = Self::default();
        Self {
            enabled: stored
                .get(KEY_CACHE_ENABLED)
                .and_then(|raw| boolean(raw))
                .unwrap_or(defaults.enabled),
            semantic: stored
                .get(KEY_CACHE_SEMANTIC)
                .and_then(|raw| boolean(raw))
                .unwrap_or(defaults.semantic),
            threshold: stored
                .get(KEY_CACHE_THRESHOLD)
                .and_then(|raw| raw.trim().parse::<f32>().ok())
                .filter(|value| (MIN_CACHE_THRESHOLD..=MAX_CACHE_THRESHOLD).contains(value))
                .unwrap_or(defaults.threshold),
            ttl: stored
                .get(KEY_CACHE_TTL)
                .and_then(|raw| raw.trim().parse::<u64>().ok())
                .filter(|value| (MIN_CACHE_TTL_SECONDS..=MAX_CACHE_TTL_SECONDS).contains(value))
                .unwrap_or(defaults.ttl),
        }
    }
}

/// Fields **Settings → Model** may send. An absent field keeps the stored
/// value; a value the runtime would silently replace is refused.
#[derive(Debug, Default, Deserialize)]
pub struct ModelUpdate {
    pub temperature: Option<f32>,
    pub cache_enabled: Option<bool>,
    pub cache_semantic: Option<bool>,
    pub cache_threshold: Option<f32>,
    pub cache_ttl: Option<u64>,
}

impl ModelUpdate {
    /// The rows to store, normalized, or the first field the runtime would not
    /// be able to honour.
    pub fn rows(&self) -> Result<Vec<(&'static str, String)>, Refused> {
        let mut rows = Vec::new();
        if let Some(value) = self.temperature {
            if !(MIN_TEMPERATURE..=MAX_TEMPERATURE).contains(&value) {
                return Err(Refused::new("temperature", "invalid_temperature"));
            }
            rows.push((KEY_TEMPERATURE, number(value)));
        }
        if let Some(value) = self.cache_enabled {
            rows.push((KEY_CACHE_ENABLED, flag(value)));
        }
        if let Some(value) = self.cache_semantic {
            rows.push((KEY_CACHE_SEMANTIC, flag(value)));
        }
        if let Some(value) = self.cache_threshold {
            if !(MIN_CACHE_THRESHOLD..=MAX_CACHE_THRESHOLD).contains(&value) {
                return Err(Refused::new("cache_threshold", "invalid_cache_threshold"));
            }
            rows.push((KEY_CACHE_THRESHOLD, number(value)));
        }
        if let Some(value) = self.cache_ttl {
            if !(MIN_CACHE_TTL_SECONDS..=MAX_CACHE_TTL_SECONDS).contains(&value) {
                return Err(Refused::new("cache_ttl", "invalid_cache_ttl"));
            }
            rows.push((KEY_CACHE_TTL, value.to_string()));
        }
        Ok(rows)
    }
}

/// One `llm-server*` key and what the installed engine uses for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedValue {
    /// The `config.csv` key this replaces; never written by the panel.
    pub key: &'static str,
    /// The value now in use; `None` means “whatever the engine's build chose”,
    /// which the UI shows as the source instead of inventing a number.
    pub value: Option<String>,
    /// Where the value comes from: `engine`, `host`, `model`, `limits` or
    /// `stack` (a code the UI translates).
    pub source: &'static str,
}

/// The `llm-server*` values of this installation, read from the installed
/// engine, the last launch record and the stack layout.
pub fn derived_values(stack: &str, launch: Option<&LaunchRecord>) -> Vec<DerivedValue> {
    let engine = format!("{stack}/bin/llm");
    let binary = if cfg!(windows) {
        format!("{engine}\\llama-server.exe")
    } else {
        format!("{engine}/llama-server")
    };
    let measured = |pick: fn(&LaunchRecord) -> String| launch.map(pick);
    vec![
        DerivedValue {
            key: "llm-server",
            value: Some(engine),
            source: "stack",
        },
        DerivedValue {
            key: "llm-server-path",
            value: Some(binary),
            source: "stack",
        },
        DerivedValue {
            key: "llm-server-ctx-size",
            value: measured(|record| record.ctx_size.clone()),
            source: "host",
        },
        DerivedValue {
            key: "llm-server-gpu-layers",
            value: measured(|record| record.gpu_layers.clone()),
            source: "host",
        },
        DerivedValue {
            key: "llm-server-parallel",
            value: Some(launch_plan::PARALLEL_SLOTS.to_string()),
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-ubatch-size",
            value: None,
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-cont-batching",
            value: None,
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-mlock",
            value: None,
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-no-mmap",
            value: None,
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-reasoning-format",
            value: None,
            source: "engine",
        },
        DerivedValue {
            key: "llm-server-n-moe",
            value: None,
            source: "model",
        },
        DerivedValue {
            key: "llm-server-n-predict",
            value: None,
            source: "limits",
        },
    ]
}

/// **Settings → Model** body: the values the operator owns, the documented
/// defaults, the accepted ranges, which fields are stored, and the read-only
/// engine values behind the advanced disclosure.
pub fn payload(bot_id: Uuid, stored: &HashMap<String, String>, derived: &[DerivedValue]) -> Value {
    let cache = CacheSettings::from_map(stored);
    let temperature = stored
        .get(KEY_TEMPERATURE)
        .and_then(|raw| raw.trim().parse::<f32>().ok())
        .filter(|value| (MIN_TEMPERATURE..=MAX_TEMPERATURE).contains(value))
        .unwrap_or(DEFAULT_TEMPERATURE);
    let defaults = CacheSettings::default();
    json!({
        "bot_id": bot_id,
        // What the next message uses, after the defaults.
        "settings": {
            "temperature": json_number(temperature),
            "cache": {
                "enabled": cache.enabled,
                "semantic": cache.semantic,
                "threshold": json_number(cache.threshold),
                "ttl": cache.ttl,
            },
        },
        "defaults": {
            "temperature": json_number(DEFAULT_TEMPERATURE),
            "cache": {
                "enabled": defaults.enabled,
                "semantic": defaults.semantic,
                "threshold": json_number(defaults.threshold),
                "ttl": defaults.ttl,
            },
        },
        "limits": {
            "min_temperature": json_number(MIN_TEMPERATURE),
            "max_temperature": json_number(MAX_TEMPERATURE),
            "min_cache_threshold": json_number(MIN_CACHE_THRESHOLD),
            "max_cache_threshold": json_number(MAX_CACHE_THRESHOLD),
            "min_cache_ttl": MIN_CACHE_TTL_SECONDS,
            "max_cache_ttl": MAX_CACHE_TTL_SECONDS,
        },
        "stored": stored_flags(stored, &[
            KEY_TEMPERATURE,
            KEY_CACHE_ENABLED,
            KEY_CACHE_SEMANTIC,
            KEY_CACHE_THRESHOLD,
            KEY_CACHE_TTL,
        ]),
        // Not settings: read-only, so the panel shows what the engine really
        // started with instead of inviting an edit that the next engine update
        // would overwrite.
        "engine": {
            "derived": true,
            "rows": derived.iter().map(|row| json!({
                "key": row.key,
                "value": row.value,
                "source": row.source,
            })).collect::<Vec<Value>>(),
        },
        // Read per turn: the next message already uses it.
        "restart_required": false,
    })
}

/// `true` / `false` in the spelling the cache read sites compare against.
fn flag(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

/// A stored boolean: `true`/`false` in any case, `1`/`0` for old CSV rows.
fn boolean(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// Two decimals without trailing zeros (`0.85`, `0.7`, `1`), so the stored row
/// reads like the number the operator typed.
fn number(value: f32) -> String {
    let text = format!("{value:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// The same number as a JSON number, parsed from the stored spelling so
/// `0.85` stays `0.85` instead of the f32→f64 expansion (`0.850000023…`).
fn json_number(value: f32) -> Value {
    match number(value).parse::<serde_json::Number>() {
        Ok(parsed) => Value::Number(parsed),
        Err(err) => {
            log::warn!("settings: could not render the number '{value}': {err}");
            Value::Null
        }
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
