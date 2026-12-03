//! Tests for the deck identity mapping (#3169).

use super::*;
use crate::utils::{create_content_slide, create_default_theme, theme_from_name};

/// Palettes the issue names: a generated deck must never fall back to them.
const VENDOR_HEXES: [&str; 7] = [
    "#4285F4", "#1a73e8", "#34a853", "#ea4335", "#202124", "#5f6368", "#0f172a",
];

fn theme_json(theme: &PresentationTheme) -> String {
    match serde_json::to_string(theme) {
        Ok(json) => json.to_ascii_lowercase(),
        Err(error) => {
            assert!(false, "a theme must serialize: {error}");
            String::new()
        }
    }
}

#[test]
fn a_snapshot_maps_to_the_generated_theme() {
    let identity = DeckIdentity {
        accent: "#7c3aed".to_string(),
        accent_text: "#c4b5fd".to_string(),
        surface: "#0b0b12".to_string(),
        ink: "#f5f5f5".to_string(),
        muted: "#a1a1a1".to_string(),
        heading: "\"Inter\", sans-serif".to_string(),
        body: "\"Source Sans Pro\", serif".to_string(),
        text_base: 16.0,
        series: vec![
            "#7c3aed".to_string(),
            "#6d28d9".to_string(),
            "#5b21b6".to_string(),
            "#4c1d95".to_string(),
        ],
        ..DeckIdentity::default()
    };
    let theme = identity.theme();
    assert_eq!(theme.colors.primary, "#7c3aed");
    assert_eq!(theme.colors.secondary, "#6d28d9");
    assert_eq!(theme.colors.accent, "#5b21b6");
    assert_eq!(theme.colors.background, "#0b0b12");
    assert_eq!(theme.colors.text, "#f5f5f5");
    assert_eq!(theme.colors.text_light, "#a1a1a1");
    assert_eq!(theme.fonts.heading, "\"Inter\", sans-serif");
    assert_eq!(theme.fonts.body, "\"Source Sans Pro\", serif");
    assert!(
        (identity.type_scale() - 16.0 / DEFAULT_TEXT_BASE).abs() < f64::EPSILON,
        "the type scale follows --id-text-base"
    );
}

#[test]
fn defaults_are_the_documented_identity_tokens() {
    let identity = DeckIdentity::default();
    let theme = identity.theme();
    assert_eq!(theme.colors.background, DEFAULT_SURFACE);
    assert_eq!(theme.colors.text, DEFAULT_INK);
    assert_eq!(theme.colors.text_light, DEFAULT_MUTED);
    assert_eq!(theme.fonts.heading, DEFAULT_FONT);
    assert_eq!(theme.fonts.body, DEFAULT_FONT);
    assert!(
        theme.colors.primary.eq_ignore_ascii_case(DEFAULT_ACCENT),
        "the ladder starts at the identity accent, got {}",
        theme.colors.primary
    );
    assert_eq!(identity.type_scale(), 1.0);
    assert_eq!(
        theme.name, IDENTITY_THEME_NAME,
        "a generated deck follows the identity"
    );
}

#[test]
fn the_generated_theme_never_carries_a_vendor_palette() {
    let snapshot = DeckIdentity {
        accent: DEFAULT_ACCENT.to_string(),
        ..DeckIdentity::default()
    };
    for theme in [
        DeckIdentity::default().theme(),
        snapshot.theme(),
        create_default_theme(),
        theme_from_name(""),
        theme_from_name("nonexistent"),
        theme_from_name(IDENTITY_THEME_NAME),
    ] {
        let json = theme_json(&theme);
        for vendor in VENDOR_HEXES {
            assert!(
                !json.contains(&vendor.to_ascii_lowercase()),
                "generated theme must not use {vendor}: {json}"
            );
        }
    }
}

#[test]
fn a_hostile_snapshot_falls_back_per_value() {
    let identity = DeckIdentity {
        accent: "url(javascript:alert(1))".to_string(),
        heading: "Inter; } body { background: red".to_string(),
        text_base: 10_000.0,
        series: vec!["not-a-colour".to_string()],
        ..DeckIdentity::default()
    }
    .normalized();
    assert_eq!(identity.accent, DEFAULT_ACCENT);
    assert_eq!(identity.heading, DEFAULT_FONT);
    assert_eq!(identity.text_base, DEFAULT_TEXT_BASE);
    assert_eq!(identity.series.len(), MAX_SERIES);
    assert!(
        identity.series.iter().all(|color| color.starts_with('#')),
        "an invalid series is replaced by the identity ladder: {:?}",
        identity.series
    );
}

#[test]
fn the_series_ladder_comes_from_the_accent() {
    let identity = DeckIdentity {
        accent: "#7c3aed".to_string(),
        ink: "#111111".to_string(),
        ..DeckIdentity::default()
    }
    .normalized();
    assert_eq!(identity.series.len(), MAX_SERIES);
    assert_eq!(identity.series.first().map(String::as_str), Some("#7c3aed"));
    assert_eq!(
        identity.series.last().map(String::as_str),
        Some(DEFAULT_MUTED)
    );
    let distinct: std::collections::HashSet<&String> = identity.series.iter().collect();
    assert!(
        distinct.len() >= 4,
        "the ladder must separate chart series: {:?}",
        identity.series
    );
}

#[test]
fn the_type_scale_follows_the_snapshot() {
    let identity = DeckIdentity {
        text_base: 21.0,
        ..DeckIdentity::default()
    };
    let theme = identity.theme();
    let mut slide = create_content_slide(&theme);
    let before = slide.elements[0].style.font_size.unwrap_or(0.0);
    scale_slide_type(&mut slide, identity.type_scale());
    let after = slide.elements[0].style.font_size.unwrap_or(0.0);
    assert!(after > before, "a larger text preference grows the type");
    assert!((after - before * 1.5).abs() < f64::EPSILON);
}

#[test]
fn identity_theme_names_are_recognised() {
    for name in ["", "default", "DEFAULT", "Identity"] {
        assert!(is_identity_theme(name), "{name} follows the identity");
    }
    assert!(!is_identity_theme("corporate"));
    assert!(!is_identity_theme("dark"));
}

#[test]
fn an_empty_snapshot_deserializes_to_the_defaults() {
    let identity = match serde_json::from_str::<DeckIdentity>("{}") {
        Ok(identity) => identity,
        Err(error) => {
            assert!(false, "an empty snapshot must deserialize: {error}");
            DeckIdentity::default()
        }
    };
    assert_eq!(identity, DeckIdentity::default());
}

#[test]
fn a_shell_snapshot_deserializes_from_the_wire() {
    let payload = r##"{
        "accent": "#7c3aed",
        "accent_text": "#c4b5fd",
        "paper": "#fafafa",
        "surface": "#0b0b12",
        "ink": "#f5f5f5",
        "text": "#d4d4d4",
        "muted": "#a1a1a1",
        "line": "#262626",
        "heading": "\"Inter\", sans-serif",
        "body": "\"Inter\", sans-serif",
        "text_xs": 11,
        "text_sm": "13",
        "text_base": 15,
        "text_lg": 17,
        "series": ["#7c3aed", "#6d28d9"]
    }"##;
    let identity = match serde_json::from_str::<DeckIdentity>(payload) {
        Ok(identity) => identity,
        Err(error) => {
            assert!(false, "the shell snapshot must deserialize: {error}");
            DeckIdentity::default()
        }
    };
    assert_eq!(identity.accent, "#7c3aed");
    assert_eq!(identity.text_sm, 13.0, "a numeric string is accepted");
    assert_eq!(identity.text_base, 15.0);
    assert_eq!(
        identity.normalized().series.len(),
        MAX_SERIES,
        "the ladder is completed on use"
    );
}
