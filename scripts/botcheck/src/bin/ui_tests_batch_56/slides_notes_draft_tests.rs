use super::super::support::{require_text, suite};
use super::*;

#[test]
fn chat_notes_source_exposes_bind_review_seed_and_remove() {
    let notes_source = suite("chat/chat-ask-notes.js");
    for needle in [
        "window.GBChatAskNotes",
        "function seed",
        "function remove",
        "function bind",
        "function review",
        "notesKey",
    ] {
        require_text(&notes_source, needle, "Chat notes module surface");
    }
    let about = suite("chat/chat-ask-about.js");
    require_text(&about, "GBChatAskNotes", "review panel uses notes module");
    require_text(&about, "gb:entity-chat-handoff", "handoff event is consumed");
    let present_chat = suite("slides/modules/91b_present_chat.js");
    require_text(&present_chat, "notesKey", "presenter keeps notes bound to source");
    let present = suite("slides/modules/91c_present_notes_review.js");
    require_text(&present, "stableId", "notes panel binds its snapshot to the slide identity");
}

#[test]
fn notes_present_seed_reviewable_chat_draft_bound_to_active_slide() {
    let mut fixture = Fixture::build("QA-42");
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert_eq!(fixture.add_notes(), true);
    assert_eq!(fixture.stage_calls.len(), 1);
    assert_eq!(fixture.stage_calls[0].slide, "2");
    assert_eq!(fixture.stage_calls[0].notes, "QA-42");
    assert_eq!(fixture.delivered.len(), 1);
    let payload = fixture.delivered[0].clone();
    assert_eq!(payload.notes.as_deref(), Some("QA-42"));
    assert_eq!(payload.notes_key.as_deref(), Some(payload.source.as_str()));
    assert_eq!(payload.source, "slides:deck-3834:slide:2");
    assert!(!payload.question.contains("QA-42"));
    assert!(payload.question.chars().count() <= 240);
    let review = fixture.chat.review().unwrap_or_else(|| { assert!(false, "reviewable draft"); unreachable!() });
    assert_eq!(review.notes.as_deref(), Some("QA-42"));
    assert_eq!(review.source, "slides:deck-3834:slide:2");
    assert_eq!(review.notes_key.as_deref(), Some(review.source.as_str()));
    assert_eq!(review.question, payload.question);
    assert_eq!(review.context, payload.context);
    assert!(review.cross_app);
    assert!(fixture.input.contains("QA-42"));
    assert!(fixture
        .input
        .contains("Speaker notes (private draft):\nQA-42"));
    assert!(fixture.sent.is_empty());
}

#[test]
fn explicit_removal_drops_only_the_notes_and_keeps_question() {
    let mut fixture = Fixture::build("QA-42");
    fixture.open(true);
    fixture.flush();
    fixture.add_notes();
    fixture.chat.remove_notes();
    fixture.input = fixture.chat.input.clone();
    assert!(fixture.chat.review().unwrap_or_else(|| { assert!(false, "review"); unreachable!() }).notes.is_none());
    assert_eq!(
        fixture.chat.review().unwrap_or_else(|| { assert!(false, "review"); unreachable!() }).source,
        "slides:deck-3834:slide:2"
    );
    assert!(!fixture.input.contains("QA-42"));
    assert!(fixture.input.contains("Help me present slide 3"));
}

#[test]
fn empty_notes_create_no_draft_until_presenter_continues() {
    let mut fixture = Fixture::build("");
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert!(fixture.stage_calls.is_empty());
    assert!(fixture.delivered.is_empty());
    assert!(fixture.chat.review().is_none());
    assert_eq!(fixture.input, "");
    assert!(!fixture.is_pending());
    assert_eq!(fixture.continue_without_notes(), true);
    assert_eq!(fixture.delivered.len(), 1);
    assert!(fixture.delivered[0].notes.is_none());
}

#[test]
fn notes_not_bound_to_their_source_are_dropped() {
    let mut fixture = Fixture::build("");
    fixture.direct_handoff(
        "slides:deck-3834:slide:7",
        "slide 7 context",
        "question",
        "notes from slide 2",
        "slides:deck-3834:slide:2",
    );
    let review = fixture.chat.review().unwrap_or_else(|| { assert!(false, "review"); unreachable!() });
    assert!(review.notes.is_none());
    assert_eq!(review.source, "slides:deck-3834:slide:7");
}

#[test]
fn matching_source_seeds_notes_again_without_sending() {
    let mut fixture = Fixture::build("");
    fixture.direct_handoff(
        "slides:deck-3834:slide:7",
        "slide 7 context",
        "question",
        "slide 7 notes",
        "slides:deck-3834:slide:7",
    );
    let review = fixture.chat.review().unwrap_or_else(|| { assert!(false, "review"); unreachable!() });
    assert_eq!(review.notes.as_deref(), Some("slide 7 notes"));
    assert!(fixture.sent.is_empty());
}
