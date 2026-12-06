//! Tests for reading a model-authored outline (#3095).
//!
//! No model is called: every answer here is a string a model could have
//! written, and the parser is the only thing under test.

use super::*;

fn outline(slides: &str) -> String {
    format!(r#"{{"topic": "Harbour Logistics", "audience": "the board", "slides": {slides}}}"#)
}

fn content_slide(title: &str) -> String {
    format!(
        r#"{{"layout": "content", "title": "{title}", "bullets": ["One point", "Two point"], "notes": "Walk the points"}}"#
    )
}

#[test]
fn a_model_outline_becomes_a_deck_spec() {
    let answer = r#"{
        "topic": "Harbour Logistics",
        "audience": "the board",
        "theme": "dark",
        "slides": [
            {"layout": "title", "title": "Harbour Logistics", "bullets": ["Prepared for the board"]},
            {"layout": "content", "title": "Where value is created", "bullets": ["- One point", "Two point"], "notes": "Walk the points"},
            {"layout": "chart", "title": "By the numbers", "chart": {
                "kind": "bar",
                "title": "Revenue",
                "labels": ["Now", "Next"],
                "series": [{"label": "Value", "values": [12.0, 18.0]}]
            }}
        ]
    }"#;
    let spec = parse_model_outline(answer).expect("a valid outline parses");
    assert_eq!(spec.page_count, 3);
    assert_eq!(spec.slides.len(), 3);
    assert_eq!(spec.theme, "dark");
    assert_eq!(spec.audience, "the board");
    assert_eq!(spec.slides[1].layout, SlideLayout::Content);
    assert_eq!(spec.slides[1].bullets[0], "- One point", "one marker only");
    assert_eq!(spec.slides[1].notes.as_deref(), Some("Walk the points"));
    let chart = spec.slides[2].chart.as_ref().expect("chart data");
    assert_eq!(chart.kind, ChartKind::Bar);
    assert_eq!(chart.labels, vec!["Now", "Next"]);
    assert_eq!(chart.series[0].values, vec![12.0, 18.0]);
    assert!(!chart.illustrative, "model numbers are not illustrative");
}

#[test]
fn a_fenced_answer_is_read() {
    let answer = format!(
        "```json\n{}\n```",
        outline(&format!(
            "[{}, {}]",
            content_slide("One"),
            content_slide("Two")
        ))
    );
    let spec = parse_model_outline(&answer).expect("a fenced outline parses");
    assert_eq!(spec.slides.len(), 2);
}

#[test]
fn a_malformed_answer_is_refused_whole() {
    let refusal = parse_model_outline(r#"{"topic": "Half a dec"#).expect_err("must refuse");
    assert_eq!(refusal.code(), "slides.deck.unparseable_model_output");
    assert!(refusal.detail().is_some());
}

#[test]
fn an_empty_answer_is_refused() {
    let refusal = parse_model_outline("   ").expect_err("must refuse");
    assert_eq!(refusal.code(), "slides.deck.unparseable_model_output");
}

#[test]
fn an_answer_without_slides_is_refused() {
    let refusal = parse_model_outline(&outline("[]")).expect_err("must refuse");
    assert_eq!(refusal, DeckError::NoSlides);
}

#[test]
fn an_answer_with_too_many_slides_is_refused() {
    let slides: Vec<String> = (0..=MAX_SLIDES)
        .map(|index| content_slide(&format!("Slide {index}")))
        .collect();
    let refusal =
        parse_model_outline(&outline(&format!("[{}]", slides.join(",")))).expect_err("refuse");
    assert_eq!(
        refusal,
        DeckError::TooManySlides {
            found: MAX_SLIDES + 1,
            max: MAX_SLIDES,
        }
    );
}

#[test]
fn an_unknown_layout_is_refused() {
    let answer = outline(r#"[{"layout": "three_panel_hero", "title": "Hero"}]"#);
    let refusal = parse_model_outline(&answer).expect_err("must refuse");
    assert_eq!(refusal.code(), "slides.deck.unparseable_model_output");
    assert!(refusal
        .detail()
        .unwrap_or_default()
        .contains("unknown layout"));
}

#[test]
fn a_chart_without_labels_is_refused() {
    let answer = outline(
        r#"[{"layout": "chart", "title": "Numbers", "chart": {"series": [{"values": [1.0]}]}}]"#,
    );
    let refusal = parse_model_outline(&answer).expect_err("must refuse");
    assert!(refusal
        .detail()
        .unwrap_or_default()
        .contains("without labels"));
}

#[test]
fn a_chart_with_mismatched_series_is_refused() {
    let answer = outline(
        r#"[{"layout": "chart", "title": "Numbers", "chart": {
            "labels": ["Now", "Next"],
            "series": [{"label": "Value", "values": [1.0]}]
        }}]"#,
    );
    let refusal = parse_model_outline(&answer).expect_err("must refuse");
    assert!(refusal.detail().unwrap_or_default().contains("values for"));
}

#[test]
fn a_chart_slide_without_chart_data_is_refused() {
    let answer = outline(r#"[{"layout": "chart", "title": "Numbers"}]"#);
    let refusal = parse_model_outline(&answer).expect_err("must refuse");
    assert!(refusal
        .detail()
        .unwrap_or_default()
        .contains("without chart data"));
}

#[test]
fn model_markup_never_reaches_the_spec() {
    let answer = outline(
        r#"[{"layout": "content",
             "title": "<script>alert(1)</script>Harbour",
             "bullets": ["<img src=x onerror=alert(1)>", "Plain point"],
             "notes": "<b>bold</b>"}]"#,
    );
    let spec = parse_model_outline(&answer).expect("markup is cut, not carried");
    let json = serde_json::to_string(&spec).expect("spec json");
    assert!(!json.contains('<'));
    assert!(!json.contains("onerror"));
    assert!(!json.contains("alert"));
    assert_eq!(
        spec.slides[0].title, "Slide 1",
        "text before a tag is cut at the tag and the slide keeps its position"
    );
    assert_eq!(spec.slides[0].bullets[0], "- Plain point");
    assert!(spec.slides[0].notes.is_none(), "an empty note is dropped");
}

#[test]
fn the_topic_falls_back_to_the_cover_title() {
    let answer = r#"{"slides": [{"layout": "title", "title": "Quarterly Review"}]}"#;
    let spec = parse_model_outline(answer).expect("the cover names the deck");
    assert_eq!(spec.topic, "Quarterly Review");
    assert_eq!(spec.poster.headline, "Quarterly Review");
}

#[test]
fn a_model_theme_stays_a_plain_name() {
    let spec = parse_model_outline(&outline(
        r#"[{"layout": "content", "title": "One", "bullets": ["A"]}]"#,
    ))
    .expect("parses");
    assert_eq!(
        spec.theme,
        crate::identity::IDENTITY_THEME_NAME,
        "an outline without a theme follows the identity"
    );

    let hostile = format!(
        r#"{{"topic": "X", "theme": "<script>x</script>", "slides": [{}]}}"#,
        content_slide("One")
    );
    let spec = parse_model_outline(&hostile).expect("the theme name is cut");
    assert_eq!(spec.theme, crate::identity::IDENTITY_THEME_NAME);
}

#[test]
fn a_poster_section_from_the_model_is_used() {
    let answer = r#"{
        "topic": "Harbour Logistics",
        "slides": [{"layout": "content", "title": "One", "bullets": ["A"]}],
        "poster": {
            "headline": "Harbour Atlas",
            "subhead": "A field guide",
            "facts": ["Fast", "Reliable", "Open"],
            "callToAction": "Book a demo"
        }
    }"#;
    let spec = parse_model_outline(answer).expect("parses");
    assert_eq!(spec.poster.headline, "Harbour Atlas");
    assert_eq!(spec.poster.facts.len(), 3);
    assert_eq!(spec.poster.call_to_action, "Book a demo");
}
