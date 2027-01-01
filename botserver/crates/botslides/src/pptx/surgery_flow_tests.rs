//! Slide add/delete/reorder through the preserve path (#3268): the package is
//! patched by part surgery and every other part keeps its bytes.

use super::duplicate_title_fixture::duplicate_title_deck;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    full_deck, has_part, model, model_with, part, raw_entry, shape, source_of, text_box,
};
use super::{load_pptx, model_slides};

const SLIDE1: &str = "ppt/slides/slide1.xml";
const SLIDE2: &str = "ppt/slides/slide2.xml";

fn preserved(original: &[u8], model: &[super::model::ModelSlide]) -> Vec<u8> {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("the structural edit must patch: {other:?}"),
    }
}

#[test]
fn adding_a_slide_writes_a_fresh_part_and_keeps_the_others() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let added = model(vec![shape(&["Second"], (10.0, 20.0, 400.0, 100.0))]);
    let added_xml = added.part_xml.clone();
    let model = vec![
        model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]),
        added,
    ];
    let patched = preserved(&original, &model);

    assert_eq!(part(&patched, SLIDE2), added_xml, "the new part is the model's XML");
    assert_eq!(
        raw_entry(&patched, SLIDE1),
        raw_entry(&original, SLIDE1),
        "the existing slide keeps its bytes"
    );
    let presentation = part(&patched, "ppt/presentation.xml");
    assert_eq!(presentation.matches("<p:sldId ").count(), 2, "{presentation}");
    let types = part(&patched, "[Content_Types].xml");
    assert!(types.contains("/ppt/slides/slide2.xml"), "{types}");
}

#[test]
fn deleting_a_slide_removes_its_parts_and_leaves_the_rest() {
    let original = full_deck(
        &[
            &text_box(10, 20, 400, 100, &["Body"], true),
            &text_box(10, 20, 400, 100, &["Gone"], true),
        ],
        &[None, Some("Note on the deleted slide")],
    );
    let patched = preserved(
        &original,
        &[model(vec![shape(
            &["Body"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    );

    assert!(has_part(&patched, SLIDE1));
    assert!(!has_part(&patched, SLIDE2), "the slide part is gone");
    assert!(
        !has_part(&patched, "ppt/slides/_rels/slide2.xml.rels"),
        "its relationship part is gone"
    );
    assert!(
        !has_part(&patched, "ppt/notesSlides/notesSlide2.xml"),
        "its notes page is gone"
    );
    assert_eq!(
        raw_entry(&patched, SLIDE1),
        raw_entry(&original, SLIDE1),
        "the kept slide keeps its bytes"
    );
    let presentation = part(&patched, "ppt/presentation.xml");
    assert_eq!(presentation.matches("<p:sldId ").count(), 1, "{presentation}");
    let types = part(&patched, "[Content_Types].xml");
    assert!(!types.contains("/ppt/slides/slide2.xml"), "{types}");
    assert!(
        !types.contains("/ppt/notesSlides/notesSlide2.xml"),
        "{types}"
    );
}

#[test]
fn reordering_slides_rewrites_only_the_slide_list() {
    let original = full_deck(
        &[
            &text_box(10, 20, 400, 100, &["First"], true),
            &text_box(10, 20, 400, 100, &["Second"], true),
        ],
        &[None, None],
    );
    let patched = preserved(
        &original,
        &[
            model(vec![shape(&["Second"], (10.0, 20.0, 400.0, 100.0))]),
            model(vec![shape(&["First"], (10.0, 20.0, 400.0, 100.0))]),
        ],
    );

    let presentation = part(&patched, "ppt/presentation.xml");
    let second_first = presentation.find("id=\"257\"").expect("second slide id");
    let first_second = presentation.find("id=\"256\"").expect("first slide id");
    assert!(second_first < first_second, "{presentation}");
    for name in [SLIDE1, SLIDE2] {
        assert_eq!(raw_entry(&patched, name), raw_entry(&original, name), "{name}");
    }
}

#[test]
fn deleting_every_slide_is_refused() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    match preserve_pptx(&original, &source_of(&original), &[]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "empty_presentation");
        }
        other => panic!("an empty deck cannot be written: {other:?}"),
    }
}

#[test]
fn a_new_slide_with_notes_synthesizes_a_missing_notes_master() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let with_notes = model_with(
        vec![shape(&["Second"], (10.0, 20.0, 400.0, 100.0))],
        &["A note"],
    );
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[
            model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]),
            with_notes,
        ],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a notes page must synthesize its master: {other:?}"),
    };
    assert!(has_part(&patched, "ppt/notesMasters/notesMaster1.xml"));
    assert!(has_part(&patched, "ppt/notesSlides/notesSlide1.xml"));
    assert!(part(&patched, "ppt/notesSlides/notesSlide1.xml").contains("<a:t>A note</a:t>"));
}

#[test]
fn a_new_slide_with_embedded_media_is_refused() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let mut second = model(vec![shape(&["Second"], (10.0, 20.0, 400.0, 100.0))]);
    second.needs_media = true;
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[
            model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]),
            second,
        ],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "slide_add_unsupported");
        }
        other => panic!("a new slide cannot carry media parts here: {other:?}"),
    }
}

#[test]
fn duplicate_review_slides_keep_comment_custom_show_shared_media_and_hyperlink_on_survivor() {
    let original = duplicate_title_deck();
    let source = source_of(&original);
    let mut model = model_slides(&load_pptx(&original).expect("import"));
    model.remove(0);
    let patched = preserved(&original, &model);

    assert_eq!(source.slides[0].texts, vec!["Review".to_string()]);
    assert!(part(&patched, "ppt/slides/slide2.xml").contains("Review"));
    assert!(part(&patched, "ppt/comments/comment2.xml").contains("B comment"));
    let slide_rels = part(&patched, "ppt/slides/_rels/slide2.xml.rels");
    assert!(slide_rels.contains("https://example.invalid/slide-b"));
    assert!(slide_rels.contains("imageShared.png"));
    assert!(has_part(&patched, "ppt/media/imageShared.png"));
    assert!(!has_part(&patched, "ppt/media/imageA.png"));
    let presentation = part(&patched, "ppt/presentation.xml");
    assert!(presentation.contains("custShow") && presentation.contains("Review Show"));
    assert!(!presentation.contains("r:id=\"rId2\""));
}
