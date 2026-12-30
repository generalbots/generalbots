use super::minutes_model::{CallLog, Scenario};
use super::support::{occurrences, read, require_text, suite};

const MEETING_A: &str = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";
const MEETING_B: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0a1b2c3d4e5f";
const MEETING_C: &str = "aaaabbbb-cccc-4ddd-8eee-ffff00001111";
const FOLLOWUP: &str = "[data-minutes-to-followup]";
const DECISION: &str = "[data-minutes-to-decision]";
const NEW_KEYS: [&str; 5] = [
    "minutes-convert-replace-confirm",
    "minutes-convert-kept",
    "minutes-convert-replaced",
    "minutes-convert-undone",
    "minutes-convert-undo",
];

fn populated() -> [(&'static str, &'static str); 4] {
    [
        ("title", "Send report"),
        ("owner", "Alice"),
        ("due", "2026-10-15"),
        ("priority", "high"),
    ]
}

fn assert_kept(scenario: &Scenario) {
    assert_eq!(scenario.form.title.value, "Send report");
    assert_eq!(scenario.form.owner.value, "Alice");
    assert_eq!(scenario.form.due.value, "2026-10-15");
    assert_eq!(scenario.form.priority.value, "high");
    assert_eq!(scenario.form.meeting_id.value, scenario.meeting_id);
}

#[test]
fn minutes_followup_static_contract() -> Result<(), String> {
    let fragment =
        read("botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs")?;
    assert!(
        fragment.contains("form[data-minutes-endpoint=\"/api/minutes/forms/action\"]")
            || fragment.contains("data-minutes-endpoint=\"/api/minutes/forms/action\""),
        "the follow-up form is the conversion target"
    );
    require_text(&fragment, "name=\"owner\"", "the follow-up form carries an owner")?;
    require_text(&fragment, "name=\"due\"", "the follow-up form carries a due date")?;
    require_text(
        &fragment,
        "value=\"medium\" selected",
        "the follow-up form declares its priority default",
    )?;
    require_text(
        &fragment,
        "data-minutes-to-followup",
        "live notes expose the conversion action",
    )?;

    let inline = suite("minutes/minutes-inline.js")?;
    for helper in [
        "readDraft",
        "hasMeaningfulEdits",
        "applyDraft",
        "restoreDraft",
        "undoConversion",
    ] {
        require_text(
            &inline,
            &format!("function {helper}"),
            &format!("the conversion owns {helper}"),
        )?;
    }
    require_text(
        &inline,
        "GBModal.confirm",
        "replacement needs an explicit decision",
    )?;
    require_text(
        &inline,
        "__minutesUndo",
        "the before-state is remembered for undo",
    )?;

    for locale in super::support::LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"))?;
        for key in NEW_KEYS {
            let needle = format!("\n{key} =");
            require_text(&catalog, &needle, &format!("{locale} carries {key}"))?;
            assert_eq!(
                occurrences(&catalog, &needle),
                1,
                "{locale} carries {key} once"
            );
        }
    }
    Ok(())
}

#[test]
fn blank_conversion_copies_selection_once() {
    let mut scenario = Scenario::fixture(MEETING_A, "followup", &[]);
    scenario.select("Book next meeting", 0, 0);
    let mut calls = CallLog::new(false);
    scenario.click_action(&mut calls, FOLLOWUP);
    assert_eq!(calls.confirm.len(), 0, "a blank form converts in one action");
    assert_eq!(scenario.form.title.value, "Book next meeting");
    assert_eq!(scenario.form.owner.value, "");
    assert_eq!(scenario.form.due.value, "");
    assert_eq!(scenario.form.priority.value, "medium");
    assert_eq!(scenario.form.meeting_id.value, MEETING_A);
    assert!(scenario.form.title.focused, "the title takes focus");
    assert!(
        scenario.form.title.events.iter().any(|event| event == "input"),
        "the filled title notifies the form"
    );
    assert!(
        scenario.status_text.starts_with("Selection copied"),
        "the notes explain where the selection went"
    );
    assert_eq!(scenario.status_children.len(), 0);
    assert_eq!(calls.fetch, 0, "no request is sent before submission");
}

#[test]
fn cancel_keeps_pending_draft() {
    let mut scenario = Scenario::fixture(MEETING_A, "followup", &populated());
    scenario.select("Book next meeting", 0, 0);
    let mut calls = CallLog::new(false);
    scenario.click_action(&mut calls, FOLLOWUP);
    assert_eq!(calls.confirm.len(), 1, "a pending draft asks before replacing");
    assert!(calls.confirm[0].contains("already has a draft"));
    assert_kept(&scenario);
    assert_eq!(scenario.form.title.events.len(), 0, "cancel touches no field");
    assert!(!scenario.form.title.focused, "cancel keeps the original focus");
    assert!(
        scenario.status_text.starts_with("Draft kept"),
        "cancel is announced"
    );
    assert_eq!(scenario.status_children.len(), 0, "cancel offers no undo");
    assert_eq!(calls.fetch, 0, "cancel sends no request");
}

#[test]
fn replace_applies_selection_and_undo_restores_draft() {
    let mut scenario = Scenario::fixture(MEETING_A, "followup", &populated());
    scenario.select("Book next meeting", 0, 0);
    let mut calls = CallLog::new(true);
    scenario.click_action(&mut calls, FOLLOWUP);
    assert_eq!(calls.confirm.len(), 1, "replacement is explicit");
    assert_eq!(scenario.form.title.value, "Book next meeting");
    assert_eq!(scenario.form.owner.value, "");
    assert_eq!(scenario.form.due.value, "");
    assert_eq!(scenario.form.priority.value, "medium");
    assert_eq!(scenario.form.meeting_id.value, MEETING_A);
    assert!(scenario.status_text.starts_with("Draft replaced"));
    assert_eq!(calls.fetch, 0, "replacement sends no request");
    assert_eq!(scenario.status_children.len(), 1, "replacement offers undo");
    if let Some(undo) = scenario.status_children.first() {
        assert_eq!(
            undo.attributes.get("data-minutes-undo").map(String::as_str),
            Some("followup"),
            "undo knows the draft kind"
        );
        assert_eq!(
            undo.attributes.get("data-i18n").map(String::as_str),
            Some("minutes-convert-undo"),
            "undo is localizable"
        );
        assert_eq!(undo.text_content, "Undo", "undo carries its label");
        assert_eq!(undo.kind_type, "button", "undo never submits the form");
    }
    scenario.click_undo();
    assert_kept(&scenario);
    assert!(scenario.status_text.starts_with("Previous draft restored"));
    assert_eq!(scenario.status_children.len(), 0, "undo removes its own button");
    assert!(
        scenario.form.title.focused,
        "undo returns focus to the title"
    );
}

#[test]
fn decision_draft_is_guarded_and_undoable() {
    let mut cancelled =
        Scenario::fixture(MEETING_A, "decision", &[("content", "Existing context")]);
    cancelled.select("Adopt the Q3 budget", 0, 0);
    let mut calls = CallLog::new(false);
    cancelled.click_action(&mut calls, DECISION);
    assert_eq!(calls.confirm.len(), 1, "a described decision draft is guarded");
    assert_eq!(cancelled.form.title.value, "");
    assert_eq!(cancelled.form.content.value, "Existing context");

    let mut replaced =
        Scenario::fixture(MEETING_A, "decision", &[("content", "Existing context")]);
    replaced.select("Adopt the Q3 budget", 0, 0);
    let mut confirm_calls = CallLog::new(true);
    replaced.click_action(&mut confirm_calls, DECISION);
    assert_eq!(replaced.form.title.value, "Adopt the Q3 budget");
    assert_eq!(replaced.form.content.value, "");
    assert_eq!(replaced.status_children.len(), 1);
}

#[test]
fn two_meetings_keep_independent_drafts() {
    let mut first = Scenario::fixture(MEETING_A, "followup", &[]);
    let mut second = Scenario::fixture(
        MEETING_B,
        "followup",
        &[
            ("title", "Other task"),
            ("owner", "Bob"),
            ("due", "2026-11-01"),
            ("priority", "low"),
        ],
    );
    first.select("Book next meeting", 0, 0);
    second.select("Second selection", 0, 0);
    let mut calls = CallLog::new(false);
    first.click_action(&mut calls, FOLLOWUP);
    assert_eq!(first.form.title.value, "Book next meeting");
    assert_eq!(calls.confirm.len(), 0, "meeting A was blank");
    assert_eq!(second.form.title.value, "Other task");
    assert_eq!(second.form.owner.value, "Bob");
    assert_eq!(second.form.due.value, "2026-11-01");
    assert_eq!(second.form.priority.value, "low");
    assert_eq!(second.form.meeting_id.value, MEETING_B);
    assert_eq!(second.form.title.events.len(), 0, "meeting B is not touched");

    second.click_action(&mut calls, FOLLOWUP);
    assert_eq!(calls.confirm.len(), 1, "meeting B asks about its own draft");
    assert_eq!(second.form.title.value, "Other task");
    assert_eq!(first.form.title.value, "Book next meeting");
}

#[test]
fn mismatched_meeting_never_replaces_form() {
    let mut scenario = Scenario::fixture(MEETING_C, "followup", &[]);
    scenario.form.meeting_id.value = MEETING_B.to_string();
    scenario.select("Wrong meeting", 0, 0);
    let mut calls = CallLog::new(true);
    scenario.click_action(&mut calls, FOLLOWUP);
    assert_eq!(calls.confirm.len(), 0, "a mismatched form is never replaced");
    assert_eq!(scenario.form.title.value, "");
    assert!(
        scenario.status_text.contains("not available"),
        "a mismatched form is reported as unavailable"
    );
}

#[test]
fn multiline_and_keyboard_selection_pick_the_right_line() {
    let notes = "Adopt the Q3 budget\nShip the release\nBook next meeting";
    let start = notes.find("Ship the release").unwrap_or(0);
    let end = notes.find("Book next meeting").unwrap_or(0) + "Book next meeting".len();

    let mut multiline = Scenario::fixture(MEETING_A, "followup", &[]);
    multiline.select(notes, start, end);
    let mut calls = CallLog::new(false);
    multiline.click_action(&mut calls, FOLLOWUP);
    assert_eq!(
        multiline.form.title.value, "Ship the release\nBook next meeting",
        "a multiline selection is kept as one title"
    );
    assert_eq!(calls.confirm.len(), 0, "a blank form still converts");

    let mut keyboard = Scenario::fixture(MEETING_A, "followup", &[]);
    let caret = notes.find("release").unwrap_or(0);
    keyboard.select(notes, caret, caret);
    let mut second_calls = CallLog::new(false);
    keyboard.click_action(&mut second_calls, FOLLOWUP);
    assert_eq!(
        keyboard.form.title.value, "Ship the release",
        "a collapsed keyboard caret picks the line under it"
    );
    assert_eq!(second_calls.confirm.len(), 0, "a blank form needs no decision");
}
