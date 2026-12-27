//! End-to-end #4260 preservation contracts through the real preserve planner.
//!
//! Edits run through `load_pptx` -> `model_slides` -> `preserve_pptx` and the
//! patched package is reopened with `load_pptx_preserving` to verify the same
//! physical shapes keep the same effects.

#[path = "issue_4260_support.rs"]
mod support;

use std::collections::BTreeSet;

use self::support::{
    assert_timing_references_equal, complex_slide_document, deck, element, group_transforms,
    model_from, set, shape_ids, shape_with_exact, simple_slide_document,
};
use super::model::ModelShape;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{part, raw_entry, source_of};
use crate::ooxml::{
    load_pptx_preserving, update_pptx_parts_and_structure, GeometryPx, ParagraphOp, ShapePatch,
    ShapeRemoval, ShapeStructure, SlidePatch, SlideStructure, TextFormat,
};

#[test]
fn unrelated_slide_edit_preserves_complex_timing_groups_transitions_and_notes() {
    let original = deck(
        &[complex_slide_document(), simple_slide_document()],
        &[Some("Speaker note keep"), None],
    );
    let before = source_of(&original);
    assert_eq!(before.slides.len(), 2);
    assert_eq!(
        before.slides[0]
            .timing
            .effect_targets
            .iter()
            .map(|target| target.shape_id)
            .collect::<Vec<_>>(),
        vec![12, 13, 2]
    );
    assert!(before.slides[0].timing.shape_index.contains_key(&2));
    assert!(before.slides[1].timing.shape_index.contains_key(&2));
    assert_eq!(before.slides[1].timing.targets, set(&[2]));
    assert_eq!(before.slides[1].timing.effect_targets.len(), 1);

    let slide1_xml = part(&original, "ppt/slides/slide1.xml");
    let timing_xml = element(&slide1_xml, "<p:timing", "</p:timing>");
    let transforms = group_transforms(&slide1_xml);
    let original_bytes = original.clone();

    let mut model = model_from(&original);
    let slide = &mut model[1];
    let title = shape_with_exact(slide, &["Q3 review"]);
    slide.shapes[title].paragraphs = vec!["Q4 review".to_string()];

    let patched = match preserve_pptx(&original, &before, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("editing the plain title must patch: {other:?}"),
    };
    assert_eq!(original, original_bytes, "preserve must not mutate its input");
    assert_eq!(
        raw_entry(&patched, "ppt/slides/slide1.xml"),
        raw_entry(&original, "ppt/slides/slide1.xml"),
        "the complex slide keeps every byte"
    );
    assert_eq!(
        raw_entry(&patched, "ppt/notesSlides/notesSlide1.xml"),
        raw_entry(&original, "ppt/notesSlides/notesSlide1.xml"),
        "speaker notes keep every byte"
    );
    assert_eq!(
        raw_entry(&patched, "ppt/slides/_rels/slide1.xml.rels"),
        raw_entry(&original, "ppt/slides/_rels/slide1.xml.rels"),
        "slide relationships keep every byte"
    );
    assert!(part(&patched, "ppt/slides/slide2.xml").contains("Q4 review"));

    let reopened = load_pptx_preserving(&patched).expect("reopen patched deck");
    assert_eq!(reopened.slides.len(), 2);
    assert_eq!(reopened.slides[0].timing, before.slides[0].timing);
    assert_eq!(
        reopened.slides[0]
            .notes
            .as_ref()
            .map(|notes| notes.paragraphs.clone()),
        Some(vec!["Speaker note keep".to_string()])
    );
    assert_eq!(reopened.slides[1].timing.targets, set(&[2]));
    assert!(reopened.slides[1].timing.shape_index.contains_key(&2));
    let reopened_xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(element(&reopened_xml, "<p:timing", "</p:timing>"), timing_xml);
    assert_eq!(group_transforms(&reopened_xml), transforms);
}

#[test]
fn editing_one_word_in_a_timed_shape_keeps_effects_and_build_order() {
    let original = deck(&[complex_slide_document()], &[Some("Speaker note keep")]);
    let before = source_of(&original);
    let original_xml = part(&original, "ppt/slides/slide1.xml");
    let timing_xml = element(&original_xml, "<p:timing", "</p:timing>");
    let transition_xml = element(&original_xml, "<p:transition", "</p:transition>");
    let transforms = group_transforms(&original_xml);

    let mut model = model_from(&original);
    let label_a = shape_with_exact(&model[0], &["Same", "Second"]);
    model[0].shapes[label_a].paragraphs =
        vec!["Same".to_string(), "Second edited".to_string()];

    let patched = match preserve_pptx(&original, &before, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("rewriting a word inside a timed paragraph must patch: {other:?}"),
    };
    let patched_xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(patched_xml.contains("<a:t>Second edited</a:t>"), "{patched_xml}");
    assert_eq!(
        element(&patched_xml, "<p:timing", "</p:timing>"),
        timing_xml,
        "the timing subtree stays byte-identical"
    );
    assert_eq!(
        element(&patched_xml, "<p:transition", "</p:transition>"),
        transition_xml,
        "the transition settings stay byte-identical"
    );
    assert_eq!(group_transforms(&patched_xml), transforms);

    let reopened = load_pptx_preserving(&patched).expect("reopen patched deck");
    let timing = &reopened.slides[0].timing;
    assert_timing_references_equal(&before.slides[0].timing, timing);
    assert_eq!(
        timing
            .effect_targets
            .iter()
            .map(|target| (target.shape_id, target.timing_node, target.paragraph_ranges.clone()))
            .collect::<Vec<_>>(),
        vec![
            (12, Some(3), vec![(1, 1)]),
            (13, Some(4), Vec::new()),
            (2, Some(1), Vec::new()),
        ],
        "the same physical shape keeps the same effects in the same order"
    );
    let timed = timing.shape_index.get(&12).expect("id 12 survives");
    assert_eq!(timed.parent_groups, vec![10, 11]);
    assert_eq!(timed.content_signature, "sp|Label A|Same\nSecond edited");
    assert_eq!(
        timing
            .shape_index
            .get(&13)
            .map(|entry| entry.content_signature.as_str()),
        Some("sp|Label B|Same")
    );
}

#[test]
fn adding_a_plain_box_uses_a_fresh_id_and_transfers_no_effect() {
    let original = deck(&[complex_slide_document()], &[Some("Speaker note keep")]);
    let before = source_of(&original);
    let original_xml = part(&original, "ppt/slides/slide1.xml");
    let original_ids = shape_ids(&original_xml);
    let timing_xml = element(&original_xml, "<p:timing", "</p:timing>");
    let transforms = group_transforms(&original_xml);

    let mut model = model_from(&original);
    model[0].shapes.push(ModelShape {
        paragraphs: vec!["Adjacent box".to_string()],
        run_selection: None,
        rect: GeometryPx {
            x: 10.0,
            y: 300.0,
            width: 300.0,
            height: 80.0,
        },
        format: TextFormat::default(),
        rotation: 0.0,
        fill: None,
        fill_opacity: None,
        fill_change: None,
    });
    let patched = match preserve_pptx(&original, &before, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("adding a plain text box must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:t>Adjacent box</a:t>"), "{xml}");
    let ids = shape_ids(&xml);
    let unique: BTreeSet<u32> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "no shape id may be reused: {xml}");
    let added: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|id| !original_ids.contains(id))
        .collect();
    assert_eq!(added.len(), 1, "exactly one fresh id: {ids:?}");
    let new_id = added[0];
    assert!(
        new_id > *original_ids.iter().max().expect("original max id"),
        "the new id is above every existing and timing-referenced id"
    );
    assert_eq!(shape_ids(&original_xml), original_ids);
    assert_eq!(element(&xml, "<p:timing", "</p:timing>"), timing_xml);
    assert_eq!(group_transforms(&xml), transforms);

    let reopened = load_pptx_preserving(&patched).expect("reopen patched deck");
    let timing = &reopened.slides[0].timing;
    assert_timing_references_equal(&before.slides[0].timing, timing);
    assert!(!timing.referenced_shape_ids().contains(&new_id));
    assert!(
        timing.effect_targets.iter().all(|target| target.shape_id != new_id),
        "no effect transferred to the new box"
    );
    let new_entry = timing.shape_index.get(&new_id).expect("new box indexed");
    assert_eq!(new_entry.object_type, "sp");
    assert_eq!(new_entry.parent_groups, Vec::<u32>::new());
    assert!(new_entry.content_signature.ends_with("|Adjacent box"));
    assert_eq!(
        timing.shape_index.get(&12).map(|entry| entry.parent_groups.clone()),
        Some(vec![10, 11])
    );
    assert_eq!(
        timing.shape_index.get(&13).map(|entry| entry.parent_groups.clone()),
        Some(vec![10])
    );
    let new_pos = xml.find("Adjacent box").expect("new box text");
    let group_close = xml.find("</p:grpSp>").expect("group close");
    assert!(new_pos > group_close, "the new box stays top-level");
}

#[test]
fn unrelated_removal_is_allowed_but_target_removal_and_range_split_are_refused() {
    let original = deck(&[complex_slide_document()], &[Some("Speaker note keep")]);
    let before = source_of(&original);
    let original_xml = part(&original, "ppt/slides/slide1.xml");
    let timing_xml = element(&original_xml, "<p:timing", "</p:timing>");
    let transforms = group_transforms(&original_xml);

    let mut unrelated = model_from(&original);
    let footer = shape_with_exact(&unrelated[0], &["Unrelated footer"]);
    unrelated[0].shapes.remove(footer);
    let patched = match preserve_pptx(&original, &before, &unrelated).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("removing an unrelated shape must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(!xml.contains("Unrelated footer"), "{xml}");
    assert_eq!(element(&xml, "<p:timing", "</p:timing>"), timing_xml);
    assert_eq!(group_transforms(&xml), transforms);
    let reopened = load_pptx_preserving(&patched).expect("reopen patched deck");
    assert_timing_references_equal(&before.slides[0].timing, &reopened.slides[0].timing);
    assert!(!reopened.slides[0].timing.shape_index.contains_key(&25));
    assert!(reopened.slides[0].timing.shape_index.contains_key(&12));
    assert!(reopened.slides[0].timing.shape_index.contains_key(&13));

    let original_bytes = original.clone();
    let mut removing_target = model_from(&original);
    let target = shape_with_exact(&removing_target[0], &["Same", "Second"]);
    removing_target[0].shapes.remove(target);
    match preserve_pptx(&original, &before, &removing_target).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "animation_dependency_unsupported");
            assert_eq!(report.slides_patched, 0);
            assert_eq!(report.preserved, 0);
            assert_eq!(report.re_emitted, 0);
        }
        other => panic!("removing an animation target must be refused: {other:?}"),
    }
    assert_eq!(original, original_bytes);

    let mut splitting_range = model_from(&original);
    let timed = shape_with_exact(&splitting_range[0], &["Same", "Second"]);
    splitting_range[0].shapes[timed]
        .paragraphs
        .push("Split paragraph".to_string());
    match preserve_pptx(&original, &before, &splitting_range).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "animation_dependency_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("splitting an animated paragraph range must be refused: {other:?}"),
    }
    assert_eq!(original, original_bytes);

    let target_index = before.slides[0]
        .shapes
        .iter()
        .position(|shape| shape.id == Some(12))
        .expect("shape id 12 index");
    let structure = SlideStructure {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: ShapeStructure {
            inserted: Vec::new(),
            removed: vec![ShapeRemoval {
                shape: target_index,
                shape_id: Some(12),
            }],
        },
        tables: Vec::new(),
        groups: Vec::new(),
    };
    let error = match update_pptx_parts_and_structure(&original, &[], &[structure]) {
        Ok(_) => panic!("structural removal of an animation target must fail"),
        Err(error) => error,
    };
    assert!(
        error.contains("referenced by slide timing or connector dependencies"),
        "{error}"
    );
    let patch = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: target_index,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Insert {
                anchor: 0,
                after: true,
                text: "Split paragraph".to_string(),
            }],
            geometry: None,
            format: None,
            fill: None,
        }],
        tables: Vec::new(),
    };
    let error = match update_pptx_parts_and_structure(&original, &[patch], &[]) {
        Ok(_) => panic!("paragraph-count edit on an animated range must fail"),
        Err(error) => error,
    };
    assert!(
        error.contains("animated paragraph target and cannot split its paragraph range"),
        "{error}"
    );
    assert_eq!(original, original_bytes);
}
