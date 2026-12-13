//! Compact, reversible JSONB schema for `canvas_elements.properties` (#3467).
//!
//! The full property names (`fill_color`, `stroke_width`, ...) were repeated on
//! every row. The stored object now uses the codes below; values are copied
//! unchanged, so numbers keep their exact JSON representation and no geometry
//! precision is touched. `decode` accepts both the compact codes and the old
//! long names, which keeps a rolling deployment and un-migrated rows readable.
//!
//! The SQL side of the same mapping lives in
//! `botserver/migrations/6.9.46-canvas-element-storage/`.

use crate::models::ElementProperties;
use serde_json::{Map, Value};

/// `(domain field, stored code)` — the order is the documented schema order.
pub(crate) const PROPERTY_KEYS: [(&str, &str); 13] = [
    ("fill_color", "$f"),
    ("stroke_color", "$s"),
    ("stroke_width", "$w"),
    ("opacity", "$o"),
    ("text", "$t"),
    ("font_size", "$z"),
    ("font_family", "$ff"),
    ("text_align", "$ta"),
    ("image_url", "$i"),
    ("path_data", "$p"),
    ("corner_radius", "$r"),
    ("start_arrow", "$sa"),
    ("end_arrow", "$ea"),
];

/// Reserved key used by migration 6.9.46 to keep an unknown element label.
pub(crate) const UNKNOWN_TYPE_KEY: &str = "$type";

fn code_for(field: &str) -> Option<&'static str> {
    PROPERTY_KEYS
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, code)| *code)
}

fn field_for(code: &str) -> Option<&'static str> {
    PROPERTY_KEYS
        .iter()
        .find(|(_, stored)| *stored == code)
        .map(|(name, _)| *name)
}

/// Encode the typed domain model into the compact JSONB object.
pub(crate) fn encode(properties: &ElementProperties) -> Value {
    let full = match serde_json::to_value(properties) {
        Ok(Value::Object(map)) => map,
        Ok(other) => {
            log::warn!("canvas: element properties serialized as {}", other);
            Map::new()
        }
        Err(e) => {
            log::warn!("canvas: failed to serialize element properties: {e}");
            Map::new()
        }
    };
    let mut compact = Map::new();
    for (key, value) in full {
        let stored = code_for(&key).unwrap_or(key.as_str());
        compact.insert(stored.to_string(), value);
    }
    Value::Object(compact)
}

/// Decode either the compact object or a legacy long-name object.
pub(crate) fn decode(value: &Value) -> ElementProperties {
    let Value::Object(map) = value else {
        log::warn!("canvas: element properties are not a JSON object");
        return ElementProperties::default();
    };
    let mut full = Map::new();
    for (key, value) in map {
        if key == UNKNOWN_TYPE_KEY {
            continue;
        }
        let field = field_for(key).unwrap_or(key.as_str());
        full.insert(field.to_string(), value.clone());
    }
    match serde_json::from_value(Value::Object(full)) {
        Ok(properties) => properties,
        Err(e) => {
            log::warn!("canvas: invalid element properties: {e}");
            ElementProperties::default()
        }
    }
}

#[cfg(test)]
#[path = "properties_codec_tests.rs"]
mod tests;
