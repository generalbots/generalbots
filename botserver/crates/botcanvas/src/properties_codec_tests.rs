//! Compact property codec: round-trip, legacy readability and measured size.

use super::{decode, encode, PROPERTY_KEYS};
use crate::models::ElementProperties;
use serde_json::json;

fn full_properties() -> ElementProperties {
    ElementProperties {
        fill_color: Some("#ffffff".to_string()),
        stroke_color: Some("#101828".to_string()),
        stroke_width: Some(1.5),
        opacity: Some(0.30000000000000004),
        text: Some("Line one\nLine two".to_string()),
        font_size: Some(18.0),
        font_family: Some("Inter".to_string()),
        text_align: Some("center".to_string()),
        image_url: Some("/tmp/image.png".to_string()),
        path_data: Some("M 0.1 0.2 C 0.30000000000000004 0.4 0.5 0.6 0.7 0.8".to_string()),
        corner_radius: Some(4.0),
        start_arrow: Some("dot".to_string()),
        end_arrow: Some("triangle".to_string()),
    }
}

#[test]
fn every_property_round_trips_without_changing_a_value() {
    let properties = full_properties();
    let compact = encode(&properties);
    let decoded = decode(&compact);
    assert_eq!(decoded.fill_color, properties.fill_color);
    assert_eq!(decoded.stroke_color, properties.stroke_color);
    assert_eq!(decoded.stroke_width, properties.stroke_width);
    assert_eq!(decoded.opacity, properties.opacity);
    assert_eq!(decoded.text, properties.text);
    assert_eq!(decoded.font_size, properties.font_size);
    assert_eq!(decoded.font_family, properties.font_family);
    assert_eq!(decoded.text_align, properties.text_align);
    assert_eq!(decoded.image_url, properties.image_url);
    assert_eq!(decoded.path_data, properties.path_data);
    assert_eq!(decoded.corner_radius, properties.corner_radius);
    assert_eq!(decoded.start_arrow, properties.start_arrow);
    assert_eq!(decoded.end_arrow, properties.end_arrow);
}

#[test]
fn stored_object_uses_only_the_documented_codes() {
    let compact = encode(&full_properties());
    let object = compact.as_object().expect("object");
    for (field, code) in PROPERTY_KEYS {
        assert!(object.contains_key(code), "{field} must be stored as {code}");
        assert!(!object.contains_key(field), "{field} must not be stored long");
    }
}

#[test]
fn legacy_long_keys_are_still_readable() {
    let legacy = json!({
        "fill_color": "#fff",
        "stroke_width": 2.0,
        "text": "legacy",
        "unknown_field": 42
    });
    let properties = decode(&legacy);
    assert_eq!(properties.fill_color.as_deref(), Some("#fff"));
    assert_eq!(properties.stroke_width, Some(2.0));
    assert_eq!(properties.text.as_deref(), Some("legacy"));
    assert_eq!(properties.corner_radius, None);
}

#[test]
fn the_unknown_element_label_bookmark_is_not_a_property() {
    let stored = json!({
        "$f": "#fff",
        "$type": "callout",
    });
    let properties = decode(&stored);
    assert_eq!(properties.fill_color.as_deref(), Some("#fff"));
    assert_eq!(properties.text, None);
}

#[test]
fn empty_and_non_object_values_degrade_to_the_default() {
    assert_eq!(
        decode(&json!({})).fill_color,
        ElementProperties::default().fill_color
    );
    assert_eq!(
        decode(&json!("nope")).fill_color,
        ElementProperties::default().fill_color
    );
}

#[test]
fn compact_json_is_smaller_than_the_legacy_json() {
    let properties = full_properties();
    let legacy = serde_json::to_string(&properties).expect("legacy json");
    let compact = serde_json::to_string(&encode(&properties)).expect("compact json");
    assert!(
        compact.len() < legacy.len(),
        "compact {} bytes must be smaller than legacy {} bytes",
        compact.len(),
        legacy.len()
    );
    // The measured saving is reported by the test runner with `--nocapture`.
    println!(
        "canvas properties: legacy={} compact={} saved={}",
        legacy.len(),
        compact.len(),
        legacy.len() - compact.len()
    );
}
