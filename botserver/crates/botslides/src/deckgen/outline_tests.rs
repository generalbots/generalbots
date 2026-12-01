//! Tests for outline.rs (#3095).

use super::*;

use super::PromptBrief;
use crate::deckgen::parse::parse_prompt;
use crate::deckgen::spec::{
    validate_deck_spec, SlideLayout, DEFAULT_PAGES, MAX_FACTS, MAX_SLIDES, MIN_SLIDES,
};

fn brief(prompt: &str) -> PromptBrief {
    parse_prompt(prompt)
}

#[test]
fn the_requested_page_count_is_honoured() {
    for pages in [MIN_SLIDES, 6, 12, MAX_SLIDES] {
        let spec = build_outline(&brief("a deck about harbour logistics"), pages);
        assert_eq!(spec.page_count, pages);
        assert_eq!(spec.slides.len(), pages);
        assert!(super::super::spec::validate_deck_spec(&spec).is_ok());
    }
}

#[test]
fn the_default_page_count_is_six() {
    assert_eq!(DEFAULT_PAGES, 6);
    let spec = build_outline(&brief("a deck about freight"), DEFAULT_PAGES);
    assert_eq!(spec.slides.len(), 6);
}

#[test]
fn a_trimmed_deck_keeps_the_cover_the_chart_and_the_closing() {
    let spec = build_outline(&brief("a deck about freight"), 4);
    assert_eq!(spec.slides.len(), 4);
    assert_eq!(spec.slides[0].layout, SlideLayout::Title);
    let last = spec.slides.last().map(|slide| slide.layout);
    assert_eq!(last, Some(SlideLayout::Closing));
    assert!(spec
        .slides
        .iter()
        .any(|slide| slide.layout == SlideLayout::Chart));
}

#[test]
fn a_prompt_with_numbers_feeds_the_chart() {
    let spec = build_outline(&brief("a deck about revenue: it grew 12%, 18% and 9%"), 6);
    let chart = spec
        .slides
        .iter()
        .find(|slide| slide.layout == SlideLayout::Chart)
        .and_then(|slide| slide.chart.clone())
        .expect("a chart slide");
    assert!(!chart.illustrative);
    assert_eq!(chart.series[0].values, vec![12.0, 18.0, 9.0]);
}

#[test]
fn a_prompt_without_numbers_labels_the_chart_illustrative() {
    let spec = build_outline(&brief("a deck about freight"), 6);
    let chart = spec
        .slides
        .iter()
        .find(|slide| slide.layout == SlideLayout::Chart)
        .and_then(|slide| slide.chart.clone())
        .expect("a chart slide");
    assert!(chart.illustrative);
    assert!(chart.title.contains("illustrative"));
}

#[test]
fn the_audience_shapes_the_words() {
    let spec = build_outline(&brief("a deck about freight for the board"), 6);
    assert_eq!(spec.audience, "the board");
    let closing = spec
        .slides
        .last()
        .map(|slide| slide.title.clone())
        .unwrap_or_default();
    assert_eq!(closing, "Decisions we need today");

    let student = build_outline(&brief("a deck about freight for students"), 6);
    let closing = student
        .slides
        .last()
        .map(|slide| slide.title.clone())
        .unwrap_or_default();
    assert_eq!(closing, "Where to read more");
}

#[test]
fn every_slide_carries_speaker_notes_for_the_presenter() {
    let spec = build_outline(&brief("a deck about freight"), 6);
    for slide in &spec.slides {
        assert!(slide
            .notes
            .as_deref()
            .is_some_and(|notes| !notes.is_empty()));
    }
}

#[test]
fn the_poster_carries_three_facts_and_a_call_to_action() {
    let spec = build_outline(&brief("a deck about freight for the team"), 6);
    assert_eq!(spec.poster.facts.len(), MAX_FACTS);
    assert!(!spec.poster.headline.is_empty());
    assert!(!spec.poster.call_to_action.is_empty());
}
