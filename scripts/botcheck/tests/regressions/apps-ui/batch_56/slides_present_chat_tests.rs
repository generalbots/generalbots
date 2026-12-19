use super::super::support::{locale, require_absent, require_text, suite, LOCALES};
use super::*;

#[test]
fn present_chat_source_uses_shared_handoff_without_send_or_storage() {
    let source = suite("slides/modules/91b_present_chat.js");
    require_text(&source, "helper.handoff(", "the presenter uses the shared handoff");
    require_absent(&source, r"GBEntityChat\.open\s*\(", "old open path is gone");
    require_absent(&source, r"sendMessage\s*\(", "handoff never sends");
    require_absent(&source, r"requestSubmit\s*\(", "handoff never submits");
    require_absent(&source, r"localStorage|sessionStorage", "handoff stores nothing");
    require_text(&source, "checkAccess", "handoff re-checks the active slide");
    for locale_code in LOCALES {
        let catalog = locale(locale_code, "slides-outline.ftl");
        for key in [
            "slides-present-question",
            "slides-present-slide-label",
            "slides-present-content",
            "slides-present-no-slide",
            "slides-present-unavailable",
            "slides-present-staged",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale_code} carries {key}"
            );
        }
    }
}

#[test]
fn active_slide_is_resolved_at_click_time_and_staged_as_draft() {
    let mut fixture = Fixture::build(Build {
        draft: "my draft".to_string(),
        ..Build::default()
    });
    assert_eq!(fixture.open(false), true);
    assert!(fixture.fetch_calls.is_empty());
    assert!(fixture.input.contains("Quarterly results"));
    assert!(fixture.input.contains("Slide 3"));
    assert!(fixture.input.contains("my draft"));
    assert!(fixture.input.trim().ends_with("my draft"));
    assert!(fixture.focus_calls.iter().any(|id| id == "chat"));
    assert!(fixture.sent.is_empty());
    assert!(fixture.status.contains("ready to discuss"));
}

#[test]
fn missing_active_thumbnail_falls_back_to_canvas_identity_and_title() {
    let mut fixture = Fixture::build(Build {
        draft: "my draft".to_string(),
        ..Build::default()
    });
    fixture.thumb = None;
    fixture.input = "draft two".to_string();
    assert_eq!(fixture.open(false), true);
    assert!(fixture.input.contains("Quarterly results"));
    assert!(fixture.input.contains("draft two"));
}

#[test]
fn reordered_slide_uses_live_canvas_position_and_title() {
    let mut fixture = Fixture::build(Build {
        draft: "my draft".to_string(),
        ..Build::default()
    });
    fixture.set_slide(0, "Opening");
    fixture.input.clear();
    assert_eq!(fixture.open(false), true);
    assert!(fixture.input.contains("Slide 1"));
    assert!(fixture.input.contains("Opening"));
}

#[test]
fn chip_event_path_delivers_scoped_payload_and_keeps_composer() {
    let mut fixture = Fixture::build(Build {
        draft: "my draft".to_string(),
        ..Build::default()
    });
    fixture.set_slide(0, "Opening");
    fixture.has_chip = true;
    fixture.input = "untouched".to_string();
    assert_eq!(fixture.open(false), true);
    assert_eq!(fixture.delivered.len(), 1);
    let payload = &fixture.delivered[0];
    assert!(payload.context.contains("Opening"));
    assert!(payload.question.contains("Opening"));
    assert_eq!(payload.source, "slides:deck-3833:slide:0");
    assert!(payload.context.contains("rev-7"));
    assert!(payload.context.contains("Revenue grew 12%"));
    assert!(payload.context.chars().count() <= 240);
    assert!(payload.question.starts_with("Help me present slide 1"));
    assert_eq!(fixture.input, "untouched");
    assert!(fixture.sent.is_empty());
}

#[test]
fn long_slide_body_is_clipped_with_visible_ellipsis() {
    let mut fixture = Fixture::build(Build {
        draft: "my draft".to_string(),
        ..Build::default()
    });
    fixture.set_slide(0, "Opening");
    fixture.has_chip = true;
    fixture.set_body_text(&"x".repeat(400));
    assert_eq!(fixture.open(false), true);
    let payload = fixture.delivered.last().cloned().unwrap_or_else(|| { assert!(false, "payload"); unreachable!() });
    assert!(payload.context.chars().count() <= 240);
    assert!(payload.context.ends_with('…'));
}

#[test]
fn no_active_slide_is_error_not_chat_with_slide_zero() {
    let mut fixture = Fixture::build(Build {
        has_slide: false,
        ..Build::default()
    });
    assert_eq!(fixture.open(false), false);
    assert_eq!(fixture.status, "Select a slide, then try again.");
    assert!(fixture.delivered.is_empty());
    assert!(fixture.focus_calls.is_empty());
    assert_eq!(fixture.input, "");
}

#[test]
fn missing_chat_helper_reports_error_instead_of_throwing() {
    let mut fixture = Fixture::build(Build {
        load_entity_chat: false,
        ..Build::default()
    });
    assert_eq!(fixture.open(false), false);
    assert_eq!(fixture.status, "Could not open the chat.");
}

#[test]
fn notes_are_requested_for_resolved_slide_and_staged_after_review() {
    let mut fixture = Fixture::build(Build {
        draft: "keep".to_string(),
        notes_response: "Pause before the chart.".to_string(),
        ..Build::default()
    });
    assert_eq!(fixture.open(true), true);
    assert_eq!(fixture.fetch_calls.len(), 1);
    let url = &fixture.fetch_calls[0];
    assert!(url.contains("slide_index=2"));
    assert!(url.contains("slide_id=2"));
    assert!(url.contains("revision=rev-7"));
    fixture.flush();
    let panel = fixture.notes_panel.clone().unwrap_or_else(|| { assert!(false, "review panel"); unreachable!() });
    assert!(panel.body.contains("Pause before the chart."));
    assert_eq!(fixture.add_notes(), true);
    assert!(fixture.input.contains("Pause before the chart."));
    assert!(fixture.input.contains("Revenue grew 12%"));
    assert!(fixture.input.contains("keep"));
    assert!(fixture.sent.is_empty());
}

#[test]
fn notes_payload_carries_notes_and_source_key() {
    let mut fixture = Fixture::build(Build {
        notes_response: "Pause before the chart.".to_string(),
        ..Build::default()
    });
    fixture.has_chip = true;
    assert_eq!(fixture.open(true), true);
    fixture.flush();
    assert_eq!(fixture.add_notes(), true);
    let payload = fixture.delivered.last().cloned().unwrap_or_else(|| { assert!(false, "payload"); unreachable!() });
    assert_eq!(payload.notes.as_deref(), Some("Pause before the chart."));
    assert!(payload
        .notes_key
        .as_deref()
        .unwrap_or("")
        .ends_with(":slide:2"));
}

#[test]
fn stale_notes_after_slide_change_are_discarded() {
    let mut fixture = Fixture::build(Build {
        draft: "keep".to_string(),
        notes_response: "Old slide notes.".to_string(),
        ..Build::default()
    });
    assert_eq!(fixture.open(true), true);
    fixture.set_slide(5, "Another slide");
    fixture.flush();
    assert_eq!(fixture.input, "keep");
    assert_eq!(
        fixture.status,
        "The deck changed, so the draft was not created."
    );
    assert!(fixture.sent.is_empty());
}
