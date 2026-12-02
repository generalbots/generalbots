//! Trusted layout engine (#3095).
//!
//! This module is the only place a [`DeckSpec`] becomes a [`Slide`]. It picks a
//! builder from [`crate::layouts`] / [`crate::utils`] and fills it with the
//! spec's words; it never composes markup, never sizes a box from the spec and
//! never trusts a caller-supplied element. Charts go through
//! [`crate::layouts::create_chart_slide`], so the same bounded chart component
//! serves the insert dialog, the generator and the export path.

use super::outline::spec_theme;
use super::spec::{sanitize_text, DeckSpec, SlideLayout, SlideSpec};
use crate::layouts::{create_section_slide, create_two_column_slide};
use crate::types::{PresentationTheme, Slide, SlideElement};
use crate::utils::{create_content_slide, create_title_slide};

/// Overwrites the text of a trusted placeholder element, keeping its geometry.
fn fill_text(element: &mut SlideElement, text: &str, tag: &str) {
    element.content.text = Some(text.to_string());
    element.content.html = Some(crate::utils::tagged_html(text, tag));
}

fn body_of(spec: &SlideSpec) -> Vec<String> {
    spec.bullets.clone()
}

fn content_slide(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = create_content_slide(theme);
    if let Some(element) = slide.elements.get_mut(0) {
        fill_text(element, &spec.title, "h2");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        fill_text(element, &body_of(spec).join("\n"), "p");
    }
    slide
}

fn two_column_slide(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = create_two_column_slide(theme);
    let bullets = body_of(spec);
    let middle = bullets.len().div_ceil(2);
    let (left, right) = bullets.split_at(middle.min(bullets.len()));
    if let Some(element) = slide.elements.get_mut(0) {
        fill_text(element, &spec.title, "h2");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        fill_text(element, &left.join("\n"), "p");
    }
    if let Some(element) = slide.elements.get_mut(2) {
        fill_text(element, &right.join("\n"), "p");
    }
    slide
}

fn section_slide(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = create_section_slide(theme);
    if let Some(element) = slide.elements.get_mut(0) {
        fill_text(element, &spec.title, "h1");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        fill_text(element, &body_of(spec).join("\n"), "p");
    }
    slide
}

fn title_slide(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = create_title_slide(theme);
    if let Some(element) = slide.elements.get_mut(0) {
        fill_text(element, &spec.title, "h1");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        let subhead = spec.bullets.first().map(String::as_str).unwrap_or("");
        fill_text(element, subhead, "p");
    }
    slide
}

fn chart_slide(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let Some(chart) = spec.chart.as_ref() else {
        // The spec validator rejects this; the layout engine still answers with
        // a content slide instead of panicking.
        log::warn!("slides deckgen: chart slide requested without chart data");
        return content_slide(spec, theme);
    };
    let mut slide = crate::layouts::create_chart_slide(theme, chart);
    if let Some(element) = slide.elements.get_mut(0) {
        fill_text(element, &spec.title, "h2");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        fill_text(element, &body_of(spec).join("\n"), "p");
    }
    slide
}

/// Typesets one spec slide with the trusted components.
pub fn slide_from_spec(spec: &SlideSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = match spec.layout {
        SlideLayout::Title => title_slide(spec, theme),
        SlideLayout::Section => section_slide(spec, theme),
        SlideLayout::TwoColumn => two_column_slide(spec, theme),
        SlideLayout::Chart => chart_slide(spec, theme),
        SlideLayout::Content | SlideLayout::Closing => content_slide(spec, theme),
    };
    slide.notes = spec.notes.clone();
    slide
}

/// Typesets a whole spec into a deck's slides.
pub fn slides_from_spec(spec: &DeckSpec, theme: &PresentationTheme) -> Vec<Slide> {
    spec.slides
        .iter()
        .map(|slide| slide_from_spec(slide, theme))
        .collect()
}

/// The theme a spec resolves to, so a deck and its poster share one palette.
pub fn theme_of(spec: &DeckSpec) -> PresentationTheme {
    spec_theme(spec)
}

/// Builds the poster slide for the spec's poster copy.
pub fn poster_slide_from_spec(spec: &DeckSpec, theme: &PresentationTheme) -> Slide {
    let mut slide = crate::layouts::create_poster_slide(theme);
    crate::layouts::apply_poster_text(
        &mut slide,
        &crate::layouts::PosterText {
            headline: &spec.poster.headline,
            subhead: &spec.poster.subhead,
            facts: &spec.poster.facts,
            call_to_action: &spec.poster.call_to_action,
        },
    );
    slide.notes = Some(sanitize_text(
        "The poster repeats the deck headline, the audience line and the ask",
        240,
    ));
    slide
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deckgen::parse::parse_prompt;

    fn spec(prompt: &str) -> DeckSpec {
        super::super::outline::build_outline(&parse_prompt(prompt), 6)
    }

    #[test]
    fn the_slide_count_matches_the_spec() {
        let spec = spec("a deck about harbour logistics for the board");
        let theme = theme_of(&spec);
        assert_eq!(slides_from_spec(&spec, &theme).len(), 6);
    }

    #[test]
    fn every_layout_name_stays_a_layout_the_editor_knows() {
        let spec = spec("a deck about harbour logistics");
        let theme = theme_of(&spec);
        for slide in slides_from_spec(&spec, &theme) {
            assert!(
                crate::layouts::LAYOUTS.contains(&slide.layout.as_str()),
                "unknown layout: {}",
                slide.layout
            );
        }
    }

    #[test]
    fn a_chart_slide_carries_a_bounded_native_chart() {
        let spec = spec("a deck about revenue: 12%, 18%, 9%");
        let theme = theme_of(&spec);
        let chart_slide = slides_from_spec(&spec, &theme)
            .into_iter()
            .find(|slide| slide.layout == "chart")
            .expect("a chart slide");
        let element = chart_slide
            .elements
            .iter()
            .find(|element| element.element_type == "chart")
            .expect("a chart element");
        let data = element.content.chart_data.as_ref().expect("chart data");
        assert_eq!(data.labels.len(), 3);
        assert_eq!(data.datasets[0].data, vec![12.0, 18.0, 9.0]);
        assert_eq!(data.chart_type, "column");
        assert!(element.content.html.is_none(), "a chart is never markup");
    }

    /// True when the string is one fixed tag wrapping plain text.
    fn is_fixed_markup(html: &str) -> bool {
        for tag in ["p", "h1", "h2"] {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            if let Some(inner) = html.strip_prefix(&open) {
                return inner
                    .strip_suffix(&close)
                    .is_some_and(|inner| !inner.contains('<'));
            }
        }
        false
    }

    #[test]
    fn generated_slides_carry_no_markup_beyond_the_fixed_tags() {
        let spec = spec("a deck about harbour logistics");
        let theme = theme_of(&spec);
        for slide in slides_from_spec(&spec, &theme) {
            for element in &slide.elements {
                let html = element.content.html.as_deref().unwrap_or("");
                assert!(!html.contains("<script"), "no script in a generated slide");
                assert!(!html.contains("onerror"), "no handler in a generated slide");
                assert!(
                    html.is_empty() || is_fixed_markup(html),
                    "unexpected markup: {html}"
                );
            }
        }
    }

    #[test]
    fn the_title_slide_carries_the_topic_and_the_subtitle() {
        let spec = spec("a deck about Harbour Logistics for the board");
        let theme = theme_of(&spec);
        let slides = slides_from_spec(&spec, &theme);
        assert_eq!(
            slides[0].elements[0].content.text.as_deref(),
            Some("Harbour Logistics")
        );
        assert_eq!(
            slides[0].elements[1].content.text.as_deref(),
            Some("- Prepared for the board")
        );
    }

    #[test]
    fn a_poster_is_built_from_the_poster_layout() {
        let spec = spec("a deck about harbour logistics for the board");
        let theme = theme_of(&spec);
        let poster = poster_slide_from_spec(&spec, &theme);
        assert_eq!(poster.layout, "poster");
        let headline = poster
            .elements
            .iter()
            .find(|element| element.id == "poster-headline")
            .and_then(|element| element.content.text.clone())
            .unwrap_or_default();
        assert_eq!(headline, "Harbour Logistics");
        assert!(poster.notes.is_some(), "the poster has speaker notes too");
    }
}
