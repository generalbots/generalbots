use super::super::support::{require_absent, require_text, suite};
use super::*;

#[test]
fn notes_review_source_modules_keep_static_contracts() {
    let notes_source = suite("chat/chat-ask-notes.js");
    for needle in [
        "gb-chat-ask-notes",
        "function remove",
        "function seed",
        "function review",
        "function bind",
    ] {
        require_text(&notes_source, needle, "Chat notes module contract");
    }
    let about = suite("chat/chat-ask-about.js");
    require_text(&about, "GBChatAskNotes", "review panel uses notes module");
    require_absent(&about, r"sendMessage\s*\(", "notes are never sent automatically");
    let present_notes = suite("slides/modules/91c_present_notes_review.js");
    for needle in [
        "slPresentNotesPanel",
        "notes request failed",
        "slides-present-notes-pending",
        "slide_id=",
        "revision=",
    ] {
        require_text(&present_notes, needle, "presenter notes review contract");
    }
}

#[test]
fn loading_state_suppresses_duplicate_click_and_reviews_notes() {
    let mut fixture = Fixture::build(&[Ok("QA-42".to_string())]);
    assert_eq!(fixture.open(true), true);
    assert_eq!(fixture.fetch_calls.len(), 1);
    assert_eq!(fixture.status, "Loading speaker notes…");
    assert_eq!(
        fixture.panel_text(".sl-present-notes-status"),
        "Loading speaker notes…"
    );
    assert_eq!(fixture.open(true), false);
    assert_eq!(fixture.fetch_calls.len(), 1);
    fixture.flush();
    assert_eq!(fixture.panel_text(".sl-present-notes-body"), "QA-42");
    assert_eq!(
        fixture.panel_text(".sl-present-notes-status"),
        "Review the speaker notes before adding them to Chat."
    );
    assert_eq!(fixture.add_notes(), true);
    assert_eq!(fixture.delivered.len(), 1);
    let delivered = &fixture.delivered[0];
    assert_eq!(delivered.source, "slides:deck-3834:slide:2");
    assert_eq!(delivered.notes.as_deref(), Some("QA-42"));
    assert!(!delivered.question.contains("QA-42"));
    assert!(delivered.question.chars().count() <= 240);
    assert!(delivered
        .notes_key
        .as_deref()
        .unwrap_or("")
        .contains("slide:2"));
    assert!(fixture.panel.is_none());
    assert!(fixture.sent.is_empty());
}

#[test]
fn explicit_removal_before_handoff_is_announced_and_clears_notes() {
    let mut fixture = Fixture::build(&[Ok("Remove me".to_string())]);
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert_eq!(fixture.remove_notes(), true);
    assert_eq!(
        fixture.panel_text(".sl-present-notes-status"),
        "Speaker notes removed. The draft will open without them."
    );
    assert!(fixture.body_hidden());
    assert_eq!(fixture.add_notes(), true);
    assert!(fixture.delivered[0].notes.is_none());
}

#[test]
fn genuinely_empty_response_is_distinct_from_failed_request() {
    let mut fixture = Fixture::build(&[Ok(String::new())]);
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert_eq!(
        fixture.panel_text(".sl-present-notes-status"),
        "No speaker notes for this slide. Continue without them."
    );
    assert_eq!(fixture.status, "No speaker notes for this slide.");
    assert_eq!(fixture.continue_without_notes(), true);
    assert!(fixture.delivered[0].notes.is_none());
}

#[test]
fn failed_request_offers_retry_and_continue_and_retry_rereads_slide() {
    let mut fixture = Fixture::build(&[
        Err("offline".to_string()),
        Ok("Recovered".to_string()),
    ]);
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert_eq!(
        fixture.panel_text(".sl-present-notes-status"),
        "Could not load the speaker notes."
    );
    assert!(fixture.delivered.is_empty());
    assert_eq!(fixture.retry(), true);
    fixture.flush();
    assert_eq!(fixture.panel_text(".sl-present-notes-body"), "Recovered");
    assert_eq!(fixture.continue_without_notes(), true);
    assert!(fixture.delivered[0].notes.is_none());
}

#[test]
fn response_after_slide_change_is_discarded() {
    let mut fixture = Fixture::build(&[Ok("Old slide notes".to_string())]);
    assert_eq!(fixture.open(true), true);
    fixture.set_slide(5, "Another slide");
    fixture.flush();
    assert!(fixture.delivered.is_empty());
    assert!(fixture.panel.is_none());
    assert_eq!(
        fixture.status,
        "The deck changed, so the draft was not created."
    );
}

#[test]
fn long_notes_survive_review_without_silent_cut() {
    let long_notes = format!("{}-END-3834", "n".repeat(500));
    let mut fixture = Fixture::build(&[Ok(long_notes.clone())]);
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert!(fixture
        .panel_text(".sl-present-notes-body")
        .contains("-END-3834"));
    assert_eq!(fixture.add_notes(), true);
    assert_eq!(fixture.delivered[0].notes.as_deref(), Some(long_notes.as_str()));
}

#[test]
fn cancelling_while_pending_discards_late_response() {
    let mut fixture = Fixture::build(&[Ok("Too late".to_string())]);
    assert_eq!(fixture.open(true), true);
    assert_eq!(fixture.cancel(), true);
    fixture.next_result = None;
    fixture.pending = false;
    assert!(fixture.delivered.is_empty());
    assert!(fixture.panel.is_none());
    assert_eq!(fixture.status, "Speaker notes review closed.");
}

#[test]
fn stable_slide_id_is_used_for_request_and_draft_key() {
    let mut fixture = Fixture::build(&[Ok("Stable note".to_string())]);
    fixture.stable_delivery = Some("slide-stable-77".to_string());
    assert_eq!(fixture.open(true), true);
    let url = fixture.fetch_calls[0].clone();
    assert!(url.contains("/api/slides/presenter/notes"));
    assert!(url.contains("slide_id=slide-stable-77"));
    assert!(url.contains("slide_index=2"));
    assert!(url.contains("revision=rev-8"));
    fixture.flush();
    assert_eq!(fixture.panel_text(".sl-present-notes-body"), "Stable note");
    assert_eq!(fixture.add_notes(), true);
    assert!(fixture.delivered[0]
        .notes_key
        .as_deref()
        .unwrap_or("")
        .contains("slide:slide-stable-77"));
    assert!(fixture.panel.is_none());
}

#[test]
fn chat_chip_seeds_a_removable_notes_block_and_keeps_draft() {
    let mut input = "my draft".to_string();
    chip_seed(&mut input, "QA-42");
    assert!(input.contains("my draft"));
    assert!(input.contains("Speaker notes (private draft):\nQA-42"));
    chip_remove(&mut input, "QA-42");
    assert_eq!(input, "my draft");
}
