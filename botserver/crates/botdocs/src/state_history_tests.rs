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

#[test]
fn capture_updates_head_version_without_extra_noop_step() {
    let mut h = DocHistory::default();
    let mut v1 = doc("v1");
    v1.version = 1;
    h.capture(v1.clone());
    assert_eq!(h.head_version(), 1);
    let mut v2 = doc("v2");
    v2.version = 2;
    h.capture(v2);
    assert_eq!(h.head_version(), 2);
    // Same body/title with a newer stored revision is not a new undo step.
    let same = v2_copy("v2", 3);
    h.capture(same);
    assert_eq!(h.head_version(), 3);
    // undo still returns v1 (the only body change), then redo returns v2.
    assert_eq!(h.undo().unwrap().content, "v1");
    assert_eq!(h.redo().unwrap().content, "v2");
}

fn v2_copy(content: &str, version: u64) -> Document {
    let mut value = doc(content);
    value.version = version;
    value
}

#[test]
fn restore_version_walks_undo_and_redo_stacks() {
    let mut h = DocHistory::default();
    for (version, content) in [(1_u64, "v1"), (2, "v2"), (3, "v3")] {
        let mut snapshot = doc(content);
        snapshot.version = version;
        h.capture(snapshot);
    }
    assert_eq!(h.head_version(), 3);
    assert_eq!(h.restore_version(1).unwrap().content, "v1");
    assert_eq!(h.head_version(), 3, "cursor walk does not move the persisted head");
    assert_eq!(h.restore_version(3).unwrap().content, "v3");
    assert_eq!(h.restore_version(2).unwrap().content, "v2");
    assert!(h.restore_version(99).is_none());
    assert_eq!(h.current().unwrap().content, "v2", "unknown version leaves cursor intact");
}
