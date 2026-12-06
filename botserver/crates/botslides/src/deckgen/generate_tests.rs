//! Tests for the prompt-to-deck generator (#3095).
//!
//! No model is called: a model-authored answer is supplied as a string, so the
//! generation, refusal, determinism and theming paths are all exercised offline.

use super::*;
use crate::deckgen::refusal::DeckError;

fn request(prompt: &str) -> DeckRequest {
    DeckRequest {
        prompt: prompt.to_string(),
        poster: true,
        ..DeckRequest::default()
    }
}

/// Generates or fails the test without a panic in the production code path.
macro_rules! generate {
    ($ask:expr) => {
        match generate_deck_and_poster("owner-1", &$ask) {
            Ok(artifacts) => artifacts,
            Err(error) => {
                assert!(false, "generation failed: {error}");
                return;
            }
        }
    };
}

#[test]
fn one_prompt_yields_a_deck_and_a_poster() {
    let artifacts = generate!(request(
        "Create a deck about harbour logistics for the board, 6 slides"
    ));
    assert_eq!(artifacts.deck.slides.len(), 6);
    assert_eq!(artifacts.poster.slides.len(), 1);
    assert_eq!(artifacts.poster.slides[0].layout, "poster");
    assert_eq!(artifacts.deck.owner_id, "owner-1");
    assert_ne!(artifacts.deck.id, artifacts.poster.id);
    assert!(artifacts
        .deck
        .slides
        .iter()
        .any(|slide| slide.layout == "chart"));
    assert!(validate_deck_spec(&artifacts.spec).is_ok());
}

#[test]
fn the_requested_page_count_wins_over_the_prompt() {
    let mut ask = request("Create a deck about freight");
    ask.page_count = Some(9);
    let artifacts = generate!(ask);
    assert_eq!(artifacts.deck.slides.len(), 9);
}

#[test]
fn the_prompt_page_count_is_honoured_without_a_request_field() {
    let artifacts = generate!(request("Create a deck about freight in 12 pages"));
    assert_eq!(artifacts.deck.slides.len(), 12);
}

#[test]
fn the_default_page_count_is_six() {
    let artifacts = generate!(request("Create a deck about freight"));
    assert_eq!(artifacts.deck.slides.len(), DEFAULT_PAGES);
}

#[test]
fn a_poster_can_be_skipped() {
    let mut ask = request("Create a deck about freight");
    ask.poster = false;
    let artifacts = generate!(ask);
    assert!(artifacts.poster.slides.is_empty());
}

#[test]
fn the_audience_field_overrides_the_prompt() {
    let mut ask = request("Create a deck about freight");
    ask.audience = Some("students".to_string());
    let artifacts = generate!(ask);
    assert_eq!(artifacts.brief.audience, "students");
    assert!(artifacts.spec.poster.subhead.contains("students"));
}

#[test]
fn a_generated_deck_is_persistable_json() {
    let artifacts = generate!(request("Create a deck about freight for the team"));
    let json = serde_json::to_string(&artifacts.deck).expect("deck json");
    let back: Presentation = serde_json::from_str(&json).expect("deck round trip");
    assert_eq!(back.slides.len(), artifacts.deck.slides.len());
}

#[test]
fn the_identity_snapshot_builds_the_deck_theme() {
    let mut ask = request("Create a deck about freight for the team");
    ask.identity = Some(DeckIdentity {
        accent: "#7c3aed".to_string(),
        surface: "#0b0b12".to_string(),
        ink: "#f5f5f5".to_string(),
        muted: "#a1a1a1".to_string(),
        text_base: 21.0,
        ..DeckIdentity::default()
    });
    let artifacts = generate!(ask);
    assert_eq!(artifacts.deck.theme.colors.primary, "#7c3aed");
    assert_eq!(artifacts.deck.theme.colors.background, "#0b0b12");
    assert_eq!(artifacts.deck.theme.colors.text, "#f5f5f5");
    assert_eq!(artifacts.poster.theme.colors.background, "#0b0b12");
    assert_eq!(
        artifacts.deck.slides[0].background.color.as_deref(),
        Some("#0b0b12")
    );
    let title = artifacts.deck.slides[0].elements[0]
        .style
        .font_size
        .unwrap_or(0.0);
    assert!(
        (title - 66.0).abs() < f64::EPSILON,
        "text-base 21 scales the 44pt title to 66pt, got {title}"
    );
}

#[test]
fn a_request_without_a_snapshot_uses_the_identity_defaults() {
    let artifacts = generate!(request("Create a deck about freight for the team"));
    let defaults = DeckIdentity::default().theme();
    assert_eq!(
        artifacts.deck.theme.colors.background,
        defaults.colors.background
    );
    assert_eq!(artifacts.deck.theme.colors.text, defaults.colors.text);
    assert_eq!(artifacts.deck.theme.fonts.heading, defaults.fonts.heading);
    assert_eq!(artifacts.deck.theme.name, "Default");
    assert_eq!(artifacts.spec.theme, "Default");
}

#[test]
fn a_generated_deck_carries_no_vendor_palette() {
    // "board" and "energy" used to select a preset from the prompt words.
    let artifacts = generate!(request(
        "Create a deck about clean energy for the board, 6 slides"
    ));
    let json = match serde_json::to_string(&artifacts.deck) {
        Ok(json) => json.to_ascii_lowercase(),
        Err(error) => {
            assert!(false, "deck must serialize: {error}");
            return;
        }
    };
    for vendor in [
        "#1a73e8", "#34a853", "#ea4335", "#202124", "#5f6368", "#4285f4", "#0f172a", "arial",
        "georgia",
    ] {
        assert!(
            !json.contains(vendor),
            "a generated deck must not carry {vendor}"
        );
    }
    assert!(
        json.contains("geist"),
        "the deck uses the identity typeface"
    );
}

#[test]
fn an_old_generate_payload_still_deserializes() {
    let payload = r#"{"prompt": "a deck about freight"}"#;
    let request: crate::deckgen::GenerateDeckRequest = match serde_json::from_str(payload) {
        Ok(request) => request,
        Err(error) => {
            assert!(false, "the old payload must deserialize: {error}");
            return;
        }
    };
    assert!(request.identity.is_none(), "the snapshot is optional");
    assert!(request.poster, "the poster default is unchanged");
    assert!(request.seed.is_none(), "the seed is optional");
    assert!(request.model_outline.is_none(), "the outline is optional");
}

#[test]
fn a_generate_payload_carries_the_identity_snapshot() {
    let payload = r##"{
        "prompt": "a deck about freight",
        "identity": { "accent": "#7c3aed", "text_base": 15 }
    }"##;
    let request: crate::deckgen::GenerateDeckRequest = match serde_json::from_str(payload) {
        Ok(request) => request,
        Err(error) => {
            assert!(false, "the shell payload must deserialize: {error}");
            return;
        }
    };
    let identity = match request.identity {
        Some(identity) => identity,
        None => {
            assert!(false, "the snapshot must be read");
            return;
        }
    };
    assert_eq!(identity.accent, "#7c3aed");
    assert_eq!(identity.text_base, 15.0);
    assert_eq!(identity.surface, crate::identity::DEFAULT_SURFACE);
}

#[test]
fn the_same_prompt_and_seed_produce_the_same_deck() {
    let mut ask = request("Create a deck about harbour logistics for the board, 6 slides");
    ask.seed = Some(42);
    let first = generate!(ask.clone());
    let second = generate!(ask);
    let first_jsons = (
        serde_json::to_string(&first.deck).unwrap_or_default(),
        serde_json::to_string(&first.poster).unwrap_or_default(),
    );
    let second_jsons = (
        serde_json::to_string(&second.deck).unwrap_or_default(),
        serde_json::to_string(&second.poster).unwrap_or_default(),
    );
    assert_eq!(first_jsons, second_jsons, "a seed makes the run repeatable");
    assert_eq!(first.deck.id, second.deck.id);
    assert_eq!(first.deck.created_at, second.deck.created_at);
    assert_eq!(first.poster.id, second.poster.id);
}

#[test]
fn a_different_seed_names_a_different_deck() {
    let mut first = request("Create a deck about freight for the team");
    first.seed = Some(1);
    let mut second = request("Create a deck about freight for the team");
    second.seed = Some(2);
    let first = generate!(first);
    let second = generate!(second);
    assert_ne!(first.deck.id, second.deck.id);
    assert_eq!(
        first.deck.slides.len(),
        second.deck.slides.len(),
        "the content is the same; only the identity differs"
    );
}

#[test]
fn a_request_without_a_seed_gets_a_fresh_id() {
    let first = generate!(request("Create a deck about freight"));
    let second = generate!(request("Create a deck about freight"));
    assert_ne!(first.deck.id, second.deck.id);
}

#[test]
fn a_model_outline_becomes_the_deck() {
    let mut ask = request("a deck about our results");
    ask.model_outline = Some(
        r#"{
            "topic": "Our results",
            "slides": [
                {"layout": "title", "title": "Our results", "bullets": ["Prepared for the board"]},
                {"layout": "content", "title": "What changed", "bullets": ["Revenue up", "Churn down"], "notes": "Lead with the trend"}
            ]
        }"#
        .to_string(),
    );
    let artifacts = generate!(ask);
    assert_eq!(artifacts.deck.slides.len(), 2);
    assert_eq!(
        artifacts.deck.slides[1].elements[0].content.text.as_deref(),
        Some("What changed")
    );
    assert_eq!(
        artifacts.deck.slides[1].notes.as_deref(),
        Some("Lead with the trend")
    );
    assert_eq!(
        artifacts.poster.slides.len(),
        1,
        "a model deck still yields one poster"
    );
}

#[test]
fn an_unparseable_model_outline_refuses_the_whole_request() {
    let mut ask = request("a deck about our results");
    ask.model_outline = Some(r#"{"slides": [{"layout": "content", "title": "Half a"#.to_string());
    let refusal = match generate_deck_and_poster("owner-1", &ask) {
        Ok(artifacts) => {
            assert!(
                false,
                "a broken outline must not produce {} slides",
                artifacts.deck.slides.len()
            );
            return;
        }
        Err(error) => error,
    };
    assert_eq!(refusal.code(), "slides.deck.unparseable_model_output");
}

#[test]
fn an_outline_without_slides_is_refused() {
    let mut ask = request("a deck about our results");
    ask.model_outline = Some(r#"{"topic": "Results", "slides": []}"#.to_string());
    assert_eq!(
        generate_deck_and_poster("owner-1", &ask).err(),
        Some(DeckError::NoSlides)
    );
}

#[test]
fn an_empty_prompt_is_refused() {
    assert_eq!(
        generate_deck_and_poster("owner-1", &request("   ")).err(),
        Some(DeckError::EmptyPrompt)
    );
}

#[test]
fn the_deck_and_its_poster_share_one_theme() {
    let mut ask = request("Create a deck about harbour logistics for the board");
    ask.identity = Some(DeckIdentity {
        accent: "#0ea5e9".to_string(),
        ..DeckIdentity::default()
    });
    let artifacts = generate!(ask);
    assert_eq!(artifacts.deck.theme.name, artifacts.poster.theme.name);
    assert_eq!(
        serde_json::to_value(&artifacts.deck.theme).unwrap_or_default(),
        serde_json::to_value(&artifacts.poster.theme).unwrap_or_default()
    );
    let background = artifacts.deck.theme.colors.background.clone();
    for slide in artifacts
        .deck
        .slides
        .iter()
        .chain(artifacts.poster.slides.iter())
    {
        assert_eq!(
            slide.background.color.as_deref(),
            Some(background.as_str()),
            "every generated page is drawn on the theme surface"
        );
    }
    let chart_color = artifacts
        .deck
        .slides
        .iter()
        .filter_map(|slide| {
            slide
                .elements
                .iter()
                .find(|element| element.element_type == "chart")
        })
        .filter_map(|element| element.content.chart_data.as_ref())
        .filter_map(|data| data.datasets.first())
        .map(|dataset| dataset.color.clone())
        .next();
    assert_eq!(chart_color.as_deref(), Some("#0ea5e9"));
}

#[test]
fn the_poster_is_one_page_on_a_print_sheet() {
    let artifacts = generate!(request(
        "Create a poster about harbour logistics for the board"
    ));
    assert_eq!(artifacts.poster.slides.len(), 1);
    let page = crate::layouts::page_for_slide(&artifacts.poster.slides[0]);
    assert!(page.is_print_ratio(), "the poster is an A-series sheet");
    let deck_page = crate::layouts::page_for_slide(&artifacts.deck.slides[0]);
    assert!(!deck_page.is_print_ratio(), "a deck slide stays 16:9");
}
