//! Tests for parse.rs (#3095).

use super::*;

use crate::deckgen::spec::MAX_SLIDES;

#[test]
fn the_prompt_yields_topic_audience_and_page_count() {
    let brief = parse_prompt("Create a deck about harbour logistics for the board, 6 slides");
    assert_eq!(brief.topic, "harbour logistics");
    assert_eq!(brief.audience, "the board");
    assert_eq!(brief.page_count, Some(6));
}

#[test]
fn the_audience_clause_never_leaks_into_the_topic() {
    let brief = parse_prompt("a deck about renewable energy for students");
    assert_eq!(brief.topic, "renewable energy");
    assert_eq!(brief.audience, "students");
}

#[test]
fn the_topic_keeps_its_capitalisation() {
    let brief = parse_prompt("Create a deck about Harbour Logistics for the board");
    assert_eq!(brief.topic, "Harbour Logistics");
}

#[test]
fn the_page_count_is_read_from_every_common_shape() {
    assert_eq!(parse_prompt("6 slides on ports").page_count, Some(6));
    assert_eq!(parse_prompt("a 6-slide deck on ports").page_count, Some(6));
    assert_eq!(parse_prompt("ports in 8 pages").page_count, Some(8));
    assert_eq!(parse_prompt("a 6 page poster").page_count, Some(6));
    assert_eq!(parse_prompt("ports").page_count, None);
}

#[test]
fn a_huge_page_count_is_clamped_not_rejected() {
    assert_eq!(
        parse_prompt("a 400 slide deck").page_count,
        Some(MAX_SLIDES)
    );
}

#[test]
fn an_explicit_audience_field_wins() {
    let brief = parse_prompt("topic: freight, audience: regional carriers");
    assert_eq!(brief.audience, "regional carriers");
}

#[test]
fn prompt_numbers_are_collected_in_order() {
    let brief = parse_prompt("revenue grew 12%, 18% and 9% across three regions");
    assert_eq!(brief.numbers, vec![12.0, 18.0, 9.0]);
}

#[test]
fn a_quarter_label_is_not_a_number() {
    let brief = parse_prompt("the Q1 and Q2 results");
    assert!(brief.numbers.is_empty());
}

#[test]
fn a_chart_command_targets_the_named_slide() {
    assert_eq!(
        parse_refinement("make slide 3 a chart", None),
        Refinement::AddChart { slide: 2 }
    );
    assert_eq!(
        parse_refinement("turn page 3 into a pie chart", None),
        Refinement::AddChart { slide: 2 }
    );
    assert_eq!(
        parse_refinement("make this a chart", Some(4)),
        Refinement::AddChart { slide: 4 }
    );
}

#[test]
fn a_regenerate_command_targets_the_named_slide() {
    assert_eq!(
        parse_refinement("regenerate slide 5", None),
        Refinement::Regenerate { slide: 4 }
    );
    assert_eq!(
        parse_refinement("redo the 2nd slide", None),
        Refinement::Regenerate { slide: 1 }
    );
}

#[test]
fn other_refinements_are_typed_too() {
    assert_eq!(
        parse_refinement("duplicate slide 2", None),
        Refinement::Duplicate { slide: 1 }
    );
    assert_eq!(
        parse_refinement("delete slide 4", None),
        Refinement::Delete { slide: 3 }
    );
    assert_eq!(parse_refinement("add slide", None), Refinement::AddSlide);
    assert_eq!(
        parse_refinement("shorter title", Some(6)),
        Refinement::ShortenTitle { slide: Some(6) }
    );
    assert_eq!(
        parse_refinement("shorter title on slide 1", None),
        Refinement::ShortenTitle { slide: Some(0) }
    );
}

#[test]
fn an_unrelated_command_changes_nothing() {
    assert!(matches!(
        parse_refinement("tell me a joke", None),
        Refinement::Unknown { .. }
    ));
}

#[test]
fn a_markup_command_is_never_parsed_as_markup() {
    let parsed = parse_refinement("make slide 3 a chart <script>", None);
    assert_eq!(parsed, Refinement::AddChart { slide: 2 });
}
