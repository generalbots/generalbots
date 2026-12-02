use super::*;
use crate::types_core::Document;

fn doc(content: &str) -> Document {
    crate::handlers_api::history::test_document(content)
}

#[test]
fn undo_redo_round_trip() {
    let mut h = DocHistory::default();
    h.capture(doc("v1"));
    h.capture(doc("v2"));
    assert_eq!(h.undo().unwrap().content, "v1");
    assert_eq!(h.redo().unwrap().content, "v2");
    assert!(h.redo().is_none());
}

#[test]
fn unchanged_capture_is_noop() {
    let mut h = DocHistory::default();
    h.capture(doc("v1"));
    h.capture(doc("v1"));
    assert!(h.undo().is_none());
}

#[test]
fn undo_clears_redo_branch() {
    let mut h = DocHistory::default();
    h.capture(doc("v1"));
    h.capture(doc("v2"));
    assert_eq!(h.undo().unwrap().content, "v1");
    h.capture(doc("v3")); // branch: redo stack must clear
    assert!(h.redo().is_none());
    assert_eq!(h.undo().unwrap().content, "v1");
}
