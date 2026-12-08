//! Tests for spec.rs (#3095).

use super::*;

fn chart() -> ChartSpec {
    ChartSpec {
        kind: ChartKind::Column,
        title: "Focus by phase".to_string(),
        labels: vec!["Q1".to_string(), "Q2".to_string()],
        series: vec![ChartSeriesSpec {
            label: "Plan".to_string(),
            values: vec![1.0, 2.0],
        }],
        illustrative: true,
    }
}

fn slide(layout: SlideLayout) -> SlideSpec {
    SlideSpec {
        layout,
        title: "Where we are".to_string(),
        bullets: vec!["First point".to_string(), "Second point".to_string()],
        notes: Some("Say the outcome first".to_string()),
        chart: None,
    }
}

fn spec() -> DeckSpec {
    DeckSpec {
        topic: "Harbour logistics".to_string(),
        audience: "port operators".to_string(),
        page_count: 2,
        theme: "corporate".to_string(),
        slides: vec![slide(SlideLayout::Title), slide(SlideLayout::Content)],
        poster: PosterSpec {
            headline: "Harbour logistics".to_string(),
            subhead: "For port operators".to_string(),
            facts: vec!["One".to_string(), "Two".to_string(), "Three".to_string()],
            call_to_action: "Book a pilot".to_string(),
        },
    }
}

#[test]
fn a_plain_spec_is_valid() {
    assert!(validate_deck_spec(&spec()).is_ok());
}

#[test]
fn markup_in_any_field_is_rejected() {
    let mut bad = spec();
    bad.slides[0].title = "<script>alert(1)</script>".to_string();
    assert!(validate_deck_spec(&bad).is_err());

    let mut bad = spec();
    bad.slides[1].bullets[0] = "<img src=x onerror=alert(1)>".to_string();
    assert!(validate_deck_spec(&bad).is_err());

    let mut bad = spec();
    bad.poster.facts[0] = "<a href=\"javascript:alert(1)\">x</a>".to_string();
    assert!(validate_deck_spec(&bad).is_err());
}

#[test]
fn markup_in_notes_chart_or_poster_text_is_rejected() {
    let mut bad = spec();
    bad.slides[0].notes = Some("<script>alert(1)</script>".to_string());
    assert!(validate_deck_spec(&bad).is_err());

    let mut bad = spec();
    bad.slides[1].layout = SlideLayout::Chart;
    bad.slides[1].chart = Some(chart());
    bad.slides[1].chart.as_mut().unwrap().labels[0] = "<img>".to_string();
    assert!(validate_deck_spec(&bad).is_err());

    let mut bad = spec();
    bad.poster.subhead = "<b>unsafe</b>".to_string();
    assert!(validate_deck_spec(&bad).is_err());
}

#[test]
fn the_slide_count_must_match_the_requested_page_count() {
    let mut bad = spec();
    bad.page_count = 6;
    assert!(validate_deck_spec(&bad).is_err());
}

#[test]
fn a_chart_slide_needs_a_real_chart() {
    let mut bad = spec();
    bad.slides[1].layout = SlideLayout::Chart;
    assert!(validate_deck_spec(&bad).is_err());

    let mut ok = spec();
    ok.slides[1].layout = SlideLayout::Chart;
    ok.slides[1].chart = Some(chart());
    assert!(validate_deck_spec(&ok).is_ok());

    let mut uneven = ok;
    uneven.slides[1].chart = Some(ChartSpec {
        kind: ChartKind::Pie,
        title: "Share".to_string(),
        labels: vec!["A".to_string(), "B".to_string()],
        series: vec![ChartSeriesSpec {
            label: "Share".to_string(),
            values: vec![1.0],
        }],
        illustrative: false,
    });
    assert!(validate_deck_spec(&uneven).is_err());
}

#[test]
fn sanitize_text_cuts_markup_and_control_characters() {
    assert_eq!(
        sanitize_text("  Harbour   logistics ", 200),
        "Harbour logistics"
    );
    assert_eq!(sanitize_text("a<b", 200), "a");
    assert_eq!(sanitize_text("line\nnext", 200), "line next");
    assert_eq!(sanitize_text("abcdef", 3), "abc");
}

#[test]
fn chart_kinds_map_to_the_names_the_exporters_understand() {
    assert_eq!(ChartKind::Bar.as_str(), "horizontal");
    assert_eq!(ChartKind::Column.as_str(), "column");
    assert_eq!(ChartKind::from_words("a pie chart"), Some(ChartKind::Pie));
    assert_eq!(ChartKind::from_words("a line chart"), Some(ChartKind::Line));
    assert_eq!(ChartKind::from_words("a table"), None);
}
