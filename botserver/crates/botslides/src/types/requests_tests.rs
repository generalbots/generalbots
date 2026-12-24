//! Offline unit tests for the shell-form number decoding (#2075).
//!
//! HTMX forms post numbers as strings ("0", "3"), while the JSON API sends real
//! numbers. The `deserialize_*` helpers accept both shapes and default instead
//! of rejecting the request — a wrong value here silently edits the wrong
//! slide, so the fallbacks are pinned.

use super::*;

#[test]
fn a_numeric_slide_index_is_accepted() {
    let request: UpdateSlideNotesRequest =
        serde_json::from_str(r#"{"presentation_id":"p","slide_index":2,"notes":"x"}"#)
            .expect("numeric form");
    assert_eq!(request.slide_index, 2);
}

#[test]
fn a_string_slide_index_is_accepted() {
    let request: UpdateSlideNotesRequest =
        serde_json::from_str(r#"{"presentation_id":"p","slide_index":" 3 ","notes":"x"}"#)
            .expect("string form");
    assert_eq!(request.slide_index, 3);
}

#[test]
fn a_missing_or_invalid_slide_index_defaults_to_the_first_slide() {
    for body in [
        r#"{"presentation_id":"p","notes":"x"}"#,
        r#"{"presentation_id":"p","slide_index":"","notes":"x"}"#,
        r#"{"presentation_id":"p","slide_index":"abc","notes":"x"}"#,
        r#"{"presentation_id":"p","slide_index":null,"notes":"x"}"#,
        r#"{"presentation_id":"p","slide_index":-1,"notes":"x"}"#,
    ] {
        let request: UpdateSlideNotesRequest =
            serde_json::from_str(body).expect("must not reject the request");
        assert_eq!(request.slide_index, 0, "{body}");
    }
}

#[test]
fn slide_notes_request_carries_an_optional_stable_slide_id() {
    let request: UpdateSlideNotesRequest = serde_json::from_str(
        r#"{"presentation_id":"p","slide_index":2,"slide_id":"slide-abc","notes":"x"}"#,
    )
    .expect("stable id form");
    assert_eq!(request.slide_id.as_deref(), Some("slide-abc"));
    for body in [
        r#"{"presentation_id":"p","slide_index":2,"notes":"x"}"#,
        r#"{"presentation_id":"p","slide_index":2,"slide_id":null,"notes":"x"}"#,
    ] {
        let request: UpdateSlideNotesRequest =
            serde_json::from_str(body).expect("legacy form");
        assert_eq!(request.slide_id, None, "{body}");
    }
}

#[test]
fn a_flat_transition_duration_accepts_both_shapes() {
    let numeric: SetTransitionRequest =
        serde_json::from_str(r#"{"presentation_id":"p","slide_index":1,"duration":1.5}"#)
            .expect("numeric duration");
    assert_eq!(numeric.duration, Some(1.5));

    let textual: SetTransitionRequest =
        serde_json::from_str(r#"{"presentation_id":"p","slide_index":"1","duration":" 2.25 "}"#)
            .expect("string duration");
    assert_eq!(textual.duration, Some(2.25));
    assert_eq!(textual.slide_index, 1);
}

#[test]
fn an_invalid_duration_becomes_none_instead_of_failing() {
    for body in [
        r#"{"presentation_id":"p","duration":"fast"}"#,
        r#"{"presentation_id":"p","duration":""}"#,
        r#"{"presentation_id":"p"}"#,
        r#"{"presentation_id":"p","duration":null}"#,
    ] {
        let request: SetTransitionRequest =
            serde_json::from_str(body).expect("must not reject the request");
        assert_eq!(request.duration, None, "{body}");
    }
}

#[test]
fn an_optional_slide_index_keeps_absence_distinct_from_zero() {
    let absent: UpdatePresenterRequest =
        serde_json::from_str(r#"{"session_id":"s"}"#).expect("no slide");
    assert_eq!(absent.current_slide, None);

    let zero: UpdatePresenterRequest =
        serde_json::from_str(r#"{"session_id":"s","current_slide":"0"}"#).expect("zero");
    assert_eq!(zero.current_slide, Some(0));

    let invalid: UpdatePresenterRequest =
        serde_json::from_str(r#"{"session_id":"s","current_slide":"last"}"#).expect("invalid");
    assert_eq!(invalid.current_slide, None);

    let numeric: UpdatePresenterRequest =
        serde_json::from_str(r#"{"session_id":"s","current_slide":4}"#).expect("numeric");
    assert_eq!(numeric.current_slide, Some(4));
}

#[test]
fn the_export_request_accepts_both_id_field_names() {
    let by_id: ExportRequest =
        serde_json::from_str(r#"{"id":"p1","format":"pdf"}"#).expect("id form");
    assert_eq!(by_id.id, "p1");

    let by_presentation: ExportRequest =
        serde_json::from_str(r#"{"presentation_id":"p2","format":"html"}"#).expect("alias form");
    assert_eq!(by_presentation.id, "p2");
}

#[test]
fn the_export_request_carries_an_optional_selected_revision() {
    let numeric: ExportRequest =
        serde_json::from_str(r#"{"id":"p","format":"pptx","revision":1725000000123}"#)
            .expect("numeric revision");
    assert_eq!(numeric.revision, Some(1_725_000_000_123));

    let textual: ExportRequest =
        serde_json::from_str(r#"{"id":"p","format":"pptx","revision":" 1725000000123 "}"#)
            .expect("string revision");
    assert_eq!(textual.revision, Some(1_725_000_000_123));

    for body in [
        r#"{"id":"p","format":"pptx"}"#,
        r#"{"id":"p","format":"pptx","revision":null}"#,
        r#"{"id":"p","format":"pptx","revision":""}"#,
        r#"{"id":"p","format":"pptx","revision":"stale"}"#,
        r#"{"id":"p","format":"pptx","revision":-1}"#,
    ] {
        let request: ExportRequest =
            serde_json::from_str(body).expect("must not reject legacy export");
        assert_eq!(request.revision, None, "{body}");
    }
}

#[test]
fn an_add_slide_carries_the_batch_operation_and_frozen_revision() {
    // #3712 - the AI adapter sends a batch id, a stable operation id per
    // queued slide and the deck revision it was created against.
    let numeric: AddSlideRequest = serde_json::from_str(
        r#"{"presentation_id":"p","layout":"x","batch_id":"b1","operation_id":"b1:insert:1","revision":1725000000123}"#,
    )
    .expect("numeric revision");
    assert_eq!(numeric.batch_id.as_deref(), Some("b1"));
    assert_eq!(numeric.operation_id.as_deref(), Some("b1:insert:1"));
    assert_eq!(numeric.revision, Some(1_725_000_000_123));

    let textual: AddSlideRequest = serde_json::from_str(
        r#"{"presentation_id":"p","layout":"x","operation_id":"op","revision":"1725000000123"}"#,
    )
    .expect("string revision");
    assert_eq!(textual.revision, Some(1_725_000_000_123));
    assert_eq!(textual.batch_id, None);
}

#[test]
fn a_form_add_slide_without_operation_or_revision_stays_valid() {
    for body in [
        r#"{"presentation_id":"p","layout":"x"}"#,
        r#"{"presentation_id":"p","layout":"x","revision":null}"#,
        r#"{"presentation_id":"p","layout":"x","revision":""}"#,
        r#"{"presentation_id":"p","layout":"x","operation_id":"  "}"#,
    ] {
        let request: AddSlideRequest =
            serde_json::from_str(body).expect("must not reject the request");
        assert_eq!(request.revision, None, "{body}");
        assert!(request.title.is_none(), "{body}");
    }
}

#[test]
fn the_add_slide_reply_reports_the_revision_and_a_replay() {
    let reply = AddSlideResponse {
        id: "p".to_string(),
        success: true,
        message: Some("Slide already saved".to_string()),
        revision: Some(42),
        replayed: true,
    };
    let json = serde_json::to_value(&reply).expect("serialize reply");
    assert_eq!(json["revision"], 42);
    assert_eq!(json["replayed"], true);
    assert_eq!(json["success"], true);
}

#[test]
fn a_save_request_revision_accepts_numbers_strings_and_treats_invalid_as_absent() {
    let numeric: SavePresentationRequest =
        serde_json::from_str(r#"{"id":"p","revision":1725000000123}"#).expect("numeric");
    assert_eq!(numeric.revision, Some(1_725_000_000_123));

    let textual: SavePresentationRequest =
        serde_json::from_str(r#"{"id":"p","revision":" 1725000000123 "}"#).expect("string");
    assert_eq!(textual.revision, Some(1_725_000_000_123));

    for body in [
        r#"{"id":"p"}"#,
        r#"{"id":"p","revision":null}"#,
        r#"{"id":"p","revision":""}"#,
        r#"{"id":"p","revision":"stale"}"#,
        r#"{"id":"p","revision":-1}"#,
    ] {
        let request: SavePresentationRequest =
            serde_json::from_str(body).expect("must not reject the save");
        assert_eq!(request.revision, None, "{body}");
    }
}
