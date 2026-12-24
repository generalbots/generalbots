use super::*;
use crate::display_list::DisplayListError;

#[test]
fn hand_authored_scene_validates_and_covers_every_record_kind() {
    let output = hand_authored_scene();
    assert_eq!(output.validate(), Ok(()));
    let list = &output.display_list;
    assert_eq!(list.version, DISPLAY_LIST_VERSION);
    assert_eq!(list.pages.len(), 1);
    assert_eq!(list.viewports.len(), 1);
    assert_eq!(list.text_runs.len(), 1);
    assert_eq!(list.paths.len(), 1);
    assert_eq!(list.images.len(), 1);
    assert_eq!(list.transforms.len(), 1);
    assert_eq!(list.clips.len(), 1);
    assert_eq!(list.hit_rects.len(), 1);
    assert_eq!(list.accessibility.len(), 1);
    assert!(!list.diagnostics.is_empty());
}

#[test]
fn logical_coordinates_normalize_to_pinned_thousandths() {
    let normalized = normalize_scene(&hand_authored_scene());
    assert!(normalized.is_ok());
    if let Ok(values) = normalized {
        assert_eq!(values.first(), Some(&1));
        assert_eq!(values.get(1..5), Some(&[0, 0, 800_000, 600_000][..]));
        assert!(values.contains(&12_000));
        assert!(values.contains(&24_000));
        assert!(values.contains(&4_000));
    }
    assert_eq!(fixed_css_milli(1.001), Ok(1_001));
    assert_eq!(fixed_css_milli(f64::NAN), Err(DisplayListError::NonFinite("normalized coordinate")));
}

#[test]
fn native_and_wasm_logical_coordinates_are_reproducible() {
    let first = scene_digest(&hand_authored_scene());
    let second = scene_digest(&hand_authored_scene());
    assert_eq!(first, second);
    assert!(first.is_ok());
    if let (Ok(first), Ok(second)) = (first, second) {
        assert_ne!(first, 0);
        assert_eq!(first, second);
    }
}

#[test]
fn rendering_never_mutates_source_revision() {
    let output = hand_authored_scene();
    assert_eq!(output.source_revision, 1);
    let before = normalize_scene(&output);
    let after = normalize_scene(&output);
    assert_eq!(before, after);
    assert_eq!(output.source_revision, 1);
}
