//! Tests for refine.rs (#3095).

use super::*;

use crate::storage::create_presentation_with;
use crate::types::DeckSlideInput;

fn deck() -> Presentation {
    create_presentation_with(
        "owner-1",
        Some("Harbour Logistics"),
        Some(&[
            DeckSlideInput {
                title: Some("Where we are".to_string()),
                body: Some("- Point one\n- Point two\n- Point three".to_string()),
            },
            DeckSlideInput {
                title: Some("Next steps".to_string()),
                body: Some("- Book the pilot".to_string()),
            },
        ]),
    )
}

fn brief() -> PromptBrief {
    PromptBrief {
        topic: "harbour logistics".to_string(),
        audience: "the board".to_string(),
        page_count: Some(2),
        numbers: vec![],
    }
}

#[test]
fn a_chart_command_touches_only_the_named_slide() {
    let mut deck = deck();
    let outcome = apply_refinement(&mut deck, "make slide 1 a chart", None, &brief());
    assert!(outcome.applied);
    assert_eq!(outcome.slide_index, Some(0));
    assert_eq!(deck.slides.len(), 2, "no slide added or removed");
    assert_eq!(
        deck.slides[1].elements[0].content.text.as_deref(),
        Some("Next steps")
    );
    let chart_slide = &deck.slides[0];
    assert_eq!(chart_slide.layout, "chart");
    assert!(chart_slide
        .elements
        .iter()
        .any(|element| element.element_type == "chart"));
    assert_eq!(
        chart_slide.elements[0].content.text.as_deref(),
        Some("Where we are"),
        "the heading survives a refinement"
    );
}

#[test]
fn a_regenerate_command_retypesets_only_that_slide() {
    let mut deck = deck();
    let outcome = apply_refinement(&mut deck, "regenerate slide 2", None, &brief());
    assert!(outcome.applied);
    assert_eq!(outcome.slide_index, Some(1));
    assert_eq!(deck.slides.len(), 2);
    assert_eq!(
        deck.slides[1].elements[0].content.text.as_deref(),
        Some("Next steps")
    );
    assert_eq!(
        deck.slides[0].elements[0].content.text.as_deref(),
        Some("Where we are")
    );
}

#[test]
fn a_short_title_command_only_changes_the_title() {
    let mut deck = deck();
    deck.slides[0].elements[0].content.text =
        Some("Where we are: harbour logistics in detail".to_string());
    let outcome = apply_refinement(&mut deck, "shorter title on slide 1", None, &brief());
    assert!(outcome.applied);
    assert_eq!(
        deck.slides[0].elements[0].content.text.as_deref(),
        Some("Where we are")
    );
    assert_eq!(
        deck.slides[1].elements[0].content.text.as_deref(),
        Some("Next steps")
    );
}

#[test]
fn a_duplicate_command_inserts_after_the_named_slide() {
    let mut deck = deck();
    let outcome = apply_refinement(&mut deck, "duplicate slide 1", None, &brief());
    assert!(outcome.applied);
    assert_eq!(deck.slides.len(), 3);
    assert_eq!(
        deck.slides[1].elements[0].content.text.as_deref(),
        Some("Where we are")
    );
    assert_eq!(
        deck.slides[2].elements[0].content.text.as_deref(),
        Some("Next steps")
    );
    assert_ne!(deck.slides[0].id, deck.slides[1].id);
}

#[test]
fn a_delete_command_removes_only_that_slide() {
    let mut deck = deck();
    let outcome = apply_refinement(&mut deck, "delete slide 2", None, &brief());
    assert!(outcome.applied);
    assert_eq!(deck.slides.len(), 1);
    assert_eq!(
        deck.slides[0].elements[0].content.text.as_deref(),
        Some("Where we are")
    );
}

#[test]
fn an_out_of_range_slide_changes_nothing() {
    let mut deck = deck();
    let outcome = apply_refinement(&mut deck, "make slide 9 a chart", None, &brief());
    assert!(!outcome.applied);
    assert_eq!(deck.slides.len(), 2);
    assert_ne!(deck.slides[0].layout, "chart");
}

#[test]
fn an_unknown_command_changes_nothing() {
    let mut deck = deck();
    let before = format!("{:?}", deck);
    let outcome = apply_refinement(&mut deck, "tell me a joke", None, &brief());
    assert!(!outcome.applied);
    assert_eq!(format!("{:?}", deck), before);
}

#[test]
fn regenerating_a_chart_slide_keeps_the_chart() {
    let mut deck = deck();
    assert!(apply_refinement(&mut deck, "make slide 1 a chart", None, &brief()).applied);
    let outcome = apply_refinement(&mut deck, "regenerate slide 1", None, &brief());
    assert!(outcome.applied);
    assert_eq!(deck.slides[0].layout, "chart");
    assert!(deck.slides[0]
        .elements
        .iter()
        .any(|element| element.element_type == "chart"));
    assert_eq!(
        deck.slides[0].elements[0].content.text.as_deref(),
        Some("Where we are")
    );
}

#[test]
fn three_refinements_in_a_row_apply_in_order() {
    let mut deck = deck();
    assert!(apply_refinement(&mut deck, "make slide 1 a chart", None, &brief()).applied);
    assert!(apply_refinement(&mut deck, "duplicate slide 1", None, &brief()).applied);
    assert!(apply_refinement(&mut deck, "regenerate slide 3", None, &brief()).applied);
    assert_eq!(deck.slides.len(), 3);
    assert!(deck.slides.iter().any(|slide| slide
        .elements
        .iter()
        .any(|element| element.element_type == "chart")));
}
