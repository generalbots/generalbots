use super::slides_ai_model::{proposal, SlidesEnv, EVENTS_MODULE, RESULT_MODULE, STALE};
use super::support::{read, require_text, suite, LOCALES};

#[test]
fn slides_ai_receipt_is_inert_and_previews_controls() {
    let mut env = SlidesEnv::setup("");
    env.deliver(&proposal());
    assert!(env.writes.is_empty(), "receiving a proposal must not write the deck");
    assert_eq!(env.response_text, "Review", "model prose is kept");
    assert!(env.card, "notes review card missing");
    assert_eq!(env.card_title, "Review notes for slide 3", "bound slide title missing");
    assert_eq!(env.preview, "XYZ", "proposal preview missing proposed text");
    assert!(!env.apply_disabled, "Apply control missing");
    assert!(!env.discard_disabled, "Discard control missing");
    assert!(env.undo_disabled, "Undo is enabled before any write");
    assert_eq!(env.status_role, "status", "progress region is not announced");
}

#[test]
fn slides_ai_bare_after_request_path_also_reviews_notes() {
    let mut env = SlidesEnv::setup("");
    env.deliver(&proposal());
    assert!(env.writes.is_empty(), "bare path must not write deck");
    assert_eq!(env.response_text, "Review", "bare path dropped model prose");
    assert_eq!(env.preview, "XYZ", "bare path dropped proposed notes");
}

#[test]
fn slides_ai_apply_writes_once_and_undo_restores_previous_notes() {
    let mut env = SlidesEnv::setup("old notes");
    env.deliver(&proposal());
    env.apply_click();
    assert_eq!(env.writes.len(), 1, "Apply must write exactly once");
    let body = &env.writes[0];
    assert_eq!(body.presentation_id, "deck-A", "Apply lost bound deck");
    assert_eq!(body.slide_index, 2, "Apply lost bound slide");
    assert_eq!(body.notes, "XYZ", "Apply did not send proposed notes");
    assert_eq!(env.notes_value, "XYZ", "open note editor was not updated");
    assert!(env.apply_disabled, "Apply stayed enabled");
    assert!(!env.undo_disabled, "Undo was not enabled");
    assert_eq!(env.status_text, "Notes applied to slide 3.", "success status missing");

    env.undo_click();
    assert_eq!(env.writes.len(), 2, "Undo must write previous notes once");
    let body = &env.writes[1];
    assert_eq!(body.slide_index, 2, "Undo changed bound slide");
    assert_eq!(body.notes, "old notes", "Undo did not restore previous notes");
    assert_eq!(env.notes_value, "old notes", "note editor was not restored");
    assert!(env.undo_disabled, "Undo stayed enabled");
    assert_eq!(
        env.status_text,
        "The previous notes were restored.",
        "undo status missing"
    );
}

#[test]
fn slides_ai_discard_drops_proposal_and_restores_prompt_focus() {
    let mut env = SlidesEnv::setup("");
    env.deliver(&proposal());
    env.discard_click();
    assert!(env.writes.is_empty(), "Discard wrote the deck");
    assert!(!env.card, "Discard kept the proposal");
    assert_eq!(env.focus, "prompt", "Discard did not restore focus to prompt");
    assert_eq!(env.response_text, "Review", "Discard dropped model prose");
}

#[test]
fn slides_ai_double_activation_while_saving_writes_only_once() {
    let mut env = SlidesEnv::setup("");
    env.deliver(&proposal());
    env.hold_saves = true;
    env.apply_click();
    env.apply_click();
    env.apply_click();
    assert_eq!(env.writes.len(), 1, "double activation posted more than one write");
    assert!(env.apply_disabled, "Apply is not disabled while saving");
    assert!(env.pending_save, "save request did not start");
    env.release_save();
    assert_eq!(env.notes_value, "XYZ");
}

#[test]
fn slides_ai_plain_malformed_and_unsupported_answers_have_no_controls() {
    let mut plain = SlidesEnv::setup("");
    plain.deliver(&serde_json::json!({"response": "Three ideas"}));
    assert_eq!(plain.response_text, "Three ideas", "plain answer lost");
    assert!(!plain.card, "plain answer rendered a proposal");
    assert_eq!(plain.proposal_attr, "none", "plain answer was marked as proposal");

    let mut missing = SlidesEnv::setup("");
    missing.deliver(&serde_json::json!({
        "response": "Review",
        "action": "slides.slide.notes",
        "data": {"slide_index": 2}
    }));
    assert_eq!(missing.response_text, "Review", "malformed proposal lost prose");
    assert!(!missing.card, "proposal without notes rendered controls");

    let mut unsupported = SlidesEnv::setup("");
    unsupported.deliver(&serde_json::json!({
        "response": "Review",
        "action": "shell.exec",
        "data": {"notes": "XYZ"}
    }));
    assert!(!unsupported.card, "unsupported action rendered controls");
    assert!(unsupported.writes.is_empty(), "unsupported action wrote the deck");
}

#[test]
fn slides_ai_failed_save_keeps_proposal_actionable() {
    let mut env = SlidesEnv::setup("old notes");
    env.deliver(&proposal());
    env.fail_next = true;
    env.apply_click();
    assert_eq!(env.writes.len(), 1, "failed save did not post once");
    assert_eq!(env.notes_value, "old notes", "failed save changed note editor");
    assert!(!env.apply_disabled, "Apply stayed disabled after failure");
    assert!(env.undo_disabled, "Undo enabled after a failed save");
    assert_eq!(
        env.status_text,
        "The notes could not be saved. Try again.",
        "failure status missing"
    );
}

#[test]
fn slides_ai_navigation_deck_switch_reorder_and_swap_refuse_apply() {
    let mut nav = SlidesEnv::setup("");
    nav.deliver(&proposal());
    nav.set_slide(5);
    nav.apply_click();
    assert!(nav.writes.is_empty(), "Apply wrote bound slide after navigating away");
    assert!(nav.apply_disabled, "Apply stayed enabled on stale proposal");
    assert_eq!(nav.status_text, STALE, "stale refusal was not announced");
    assert_eq!(nav.card_state.as_deref(), Some("stale"), "proposal not marked stale");
    assert_eq!(nav.notes_value, "", "refused apply touched note editor");
    nav.discard_click();
    assert!(!nav.card, "Discard did not dismiss stale proposal");
    assert_eq!(nav.focus, "prompt", "Discard did not restore focus");

    let mut reorder = SlidesEnv::setup("");
    reorder.set_elements(&["a", "b"]);
    reorder.deliver(&proposal());
    reorder.set_elements(&["c", "d"]);
    reorder.apply_click();
    assert!(reorder.writes.is_empty(), "Apply wrote slide reordered under proposal");
    assert_eq!(reorder.status_text, STALE, "reorder was not announced");

    let mut switch = SlidesEnv::setup("");
    switch.deliver(&proposal());
    switch.deck_id = "deck-B".to_string();
    switch.apply_click();
    assert!(switch.writes.is_empty(), "Apply wrote previous deck after switch");
    assert!(switch.apply_disabled, "Apply stayed enabled after deck switch");

    let mut swap = SlidesEnv::setup("");
    swap.deliver(&proposal());
    swap.set_slide(4);
    swap.after_swap();
    assert!(swap.apply_disabled, "swap did not disable Apply before click");
    assert_eq!(swap.status_text, STALE, "swap was not announced");
}

#[test]
fn slides_ai_model_named_deck_cannot_redirect_and_undo_keeps_bound_slide() {
    let mut evil = SlidesEnv::setup("");
    evil.deliver(&serde_json::json!({
        "response": "Review",
        "action": "slides.slide.notes",
        "data": {"presentation_id": "deck-evil", "slide_index": 2, "notes": "XYZ"}
    }));
    assert_eq!(evil.card_deck, "deck-A", "proposal was bound to model-named deck");
    evil.apply_click();
    assert_eq!(evil.writes.len(), 1, "Apply did not write once");
    assert_eq!(evil.writes[0].presentation_id, "deck-A", "Apply wrote model-named deck");

    let mut undo = SlidesEnv::setup("old notes");
    undo.deliver(&proposal());
    undo.apply_click();
    assert_eq!(undo.notes_value, "XYZ", "apply did not reach bound editor");
    undo.set_slide(5);
    undo.undo_click();
    assert_eq!(undo.writes.len(), 2, "Undo after navigating wrote wrong count");
    assert_eq!(undo.writes[1].slide_index, 2, "Undo lost bound slide");
    assert_eq!(undo.writes[1].notes, "old notes", "Undo did not restore previous notes");
    assert_eq!(undo.notes_value, "XYZ", "Undo overwrote another slide's editor");
}

#[test]
fn slides_ai_ships_result_module_styles_and_locale_keys() {
    let html = suite("slides/slides.html");
    require_text(&html, "/suite/slides/modules/04b_ai_result.js", "slides.html loads result module");
    require_text(&html, "/suite/slides/slides-ai.css", "slides.html loads result styles");
    let source = suite(RESULT_MODULE);
    for needle in [
        "slides-ai-notes-preview",
        "slides-ai-notes-apply",
        "slides-ai-notes-undo",
        "slides-ai-notes-discard",
        "/api/slides/slide/notes",
    ] {
        require_text(&source, needle, "result module missing marker");
    }
    let events = suite(EVENTS_MODULE);
    require_text(&events, "window.GBSlidesAiResult.render(target", "events module renders typed proposals");
    require_text(&events, "SlidesAI.rejectResult(snapshot, target)", "events module consults stale snapshot");
    for key in [
        "slides-ai-notes-review",
        "slides-ai-notes-apply",
        "slides-ai-notes-discard",
        "slides-ai-notes-undo",
        "slides-ai-notes-failed",
        "slides-ai-stale-slide",
    ] {
        for locale in LOCALES {
            let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
            assert!(
                catalog.contains(&format!("\n{key} =")),
                "{locale} is missing {key}"
            );
        }
    }
}
