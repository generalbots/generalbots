//! #3270 — the slides save response must publish the write-back target and the
//! fidelity vocabulary instead of leaving both in a server log. These tests pin
//! the serialised contract the suite UI renders, so a rename of a field or a
//! dropped `skip_serializing_if` fails here before a user sees a silent save.

use crate::types::{PresentationSaveResponse, SaveTargetInfo};

fn value(response: &PresentationSaveResponse) -> serde_json::Value {
    serde_json::to_value(response).expect("save response serialises")
}

#[test]
fn a_written_copy_names_the_object_and_carries_the_reason() {
    let response = PresentationSaveResponse::wrote_target(
        "deck-1".to_string(),
        SaveTargetInfo {
            bucket: "bot.gbai".to_string(),
            path: "deck.gbslides.pptx".to_string(),
            in_place: false,
        },
        "regenerated",
        Some("structural_change"),
        "Saved to deck.gbslides.pptx".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["success"].as_bool(), Some(true));
    assert_eq!(body["target"]["path"].as_str(), Some("deck.gbslides.pptx"));
    assert_eq!(body["target"]["in_place"].as_bool(), Some(false));
    assert_eq!(body["fidelity"].as_str(), Some("regenerated"));
    assert_eq!(body["reason"].as_str(), Some("structural_change"));
    assert_eq!(body["message"].as_str(), Some("Saved to deck.gbslides.pptx"));
}

#[test]
fn a_preserved_write_has_no_reason_field() {
    let response = PresentationSaveResponse::wrote_target(
        "deck-2".to_string(),
        SaveTargetInfo {
            bucket: "bot.gbai".to_string(),
            path: "deck.gbslides.pptx".to_string(),
            in_place: false,
        },
        "preserved",
        None,
        "Saved to deck.gbslides.pptx".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("preserved"));
    assert!(body.get("reason").is_none(), "preserved saves carry no reason");
}

#[test]
fn a_failed_write_back_is_never_reported_as_a_written_file() {
    let response = PresentationSaveResponse::write_failed(
        "deck-3".to_string(),
        "write_failed",
        "Presentation saved, but the Drive copy was not updated".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("not_written"));
    assert_eq!(body["reason"].as_str(), Some("write_failed"));
    assert!(
        body.get("target").is_none(),
        "a failed write-back must not name a written target"
    );
}

#[test]
fn a_deck_without_a_drive_source_is_modelled_not_written() {
    let response =
        PresentationSaveResponse::model_only("deck-4".to_string(), Some("Presentation saved".into()));

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("model_only"));
    assert!(body.get("target").is_none());
    assert!(body.get("reason").is_none());
    assert_eq!(body["success"].as_bool(), Some(true));
}
