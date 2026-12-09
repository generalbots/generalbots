//! #3268 — a slide without a notes page gets one *into* the original package.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    full_deck, full_deck_with_notes_master, has_part, model, model_with, part, shape, source_of,
    text_box,
};

const BODY: &str = "Body";
const SLIDE1: &str = "ppt/slides/slide1.xml";
const NOTES1: &str = "ppt/notesSlides/notesSlide1.xml";

fn rect() -> (f64, f64, f64, f64) {
    (10.0, 20.0, 400.0, 100.0)
}

fn deck_with_master() -> Vec<u8> {
    full_deck_with_notes_master(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None])
}

#[test]
fn speaker_notes_on_a_slide_without_a_page_create_the_part() {
    let original = deck_with_master();
    let model = [model_with(vec![shape(&[BODY], rect())], &["One", "Two"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.slides_patched, 1, "the notes page is the change");
            bytes
        }
        other => panic!("adding speaker notes must patch: {other:?}"),
    };

    assert!(has_part(&patched, NOTES1), "the notes page exists");
    let notes = part(&patched, NOTES1);
    assert!(notes.contains("<a:t>One</a:t>"), "{notes}");
    assert!(notes.contains("<a:t>Two</a:t>"), "{notes}");
    assert!(
        notes.contains("<p:ph type=\"body\""),
        "the text sits in the notes body placeholder: {notes}"
    );
    let notes_rels = part(&patched, "ppt/notesSlides/_rels/notesSlide1.xml.rels");
    assert!(notes_rels.contains("notesMasters/notesMaster1.xml"), "{notes_rels}");
    assert!(notes_rels.contains("slides/slide1.xml"), "{notes_rels}");
    let slide_rels = part(&patched, "ppt/slides/_rels/slide1.xml.rels");
    assert!(slide_rels.contains("notesSlides/notesSlide1.xml"), "{slide_rels}");
    let types = part(&patched, "[Content_Types].xml");
    assert!(
        types.contains("PartName=\"/ppt/notesSlides/notesSlide1.xml\""),
        "{types}"
    );
    assert!(
        types.contains("presentationml.notesSlide+xml"),
        "the override carries the notes content type: {types}"
    );
    assert_eq!(
        part(&patched, SLIDE1),
        part(&original, SLIDE1),
        "the slide itself is untouched by a notes edit"
    );
    assert_eq!(
        part(&patched, "ppt/slideMasters/slideMaster1.xml"),
        part(&original, "ppt/slideMasters/slideMaster1.xml"),
        "the master keeps its bytes"
    );
}

#[test]
fn the_created_notes_page_saves_unchanged_the_second_time() {
    let original = deck_with_master();
    let model = [model_with(vec![shape(&[BODY], rect())], &["One", "Two"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("first save")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("the first save must create the page: {other:?}"),
    };
    match preserve_pptx(&patched, &source_of(&patched), &model).expect("second save") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, patched, "a second save rewrites nothing");
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("the created page must round-trip: {other:?}"),
    }
}

#[test]
fn the_created_page_is_read_back_by_the_importer() {
    let original = deck_with_master();
    let model = [model_with(vec![shape(&[BODY], rect())], &["One", "Two"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("adding speaker notes must patch: {other:?}"),
    };
    let imported = crate::pptx::load_pptx(&patched).expect("the patched deck must import");
    assert_eq!(
        imported.slides.first().and_then(|slide| slide.notes.clone()),
        Some("One\nTwo".to_string()),
        "the importer sees the created notes page its relationship names"
    );
}

#[test]
fn a_deck_without_a_notes_master_is_refused_with_a_typed_code() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let model = [model_with(vec![shape(&[BODY], rect())], &["Note"])];
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_master_missing");
            assert_eq!(report.slides_patched, 0, "a refusal writes nothing");
        }
        other => panic!("without a notes master the page cannot be created: {other:?}"),
    }
}

#[test]
fn a_new_page_takes_the_next_free_notes_number() {
    let original = full_deck_with_notes_master(
        &[
            &text_box(10, 20, 400, 100, &["First"], true),
            &text_box(10, 20, 400, 100, &["Second"], true),
        ],
        &[Some("Existing"), None],
    );
    let model = [
        model_with(vec![shape(&["First"], rect())], &["Existing"]),
        model_with(vec![shape(&["Second"], rect())], &["Fresh"]),
    ];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("the second slide needs a page: {other:?}"),
    };
    let created = "ppt/notesSlides/notesSlide2.xml";
    assert!(has_part(&patched, created), "a second page is added");
    assert!(
        part(&patched, created).contains("<a:t>Fresh</a:t>"),
        "the new page carries the note"
    );
    assert_eq!(
        part(&patched, NOTES1),
        part(&original, NOTES1),
        "the existing notes page keeps its bytes"
    );
    let slide_rels = part(&patched, "ppt/slides/_rels/slide2.xml.rels");
    assert!(
        slide_rels.contains("notesSlides/notesSlide2.xml"),
        "the second slide references its page: {slide_rels}"
    );
}

#[test]
fn a_slide_added_with_notes_gets_a_page_of_its_own() {
    let original = full_deck_with_notes_master(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let added = model_with(vec![shape(&["Second"], rect())], &["Talk about the second slide"]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[
            model(vec![shape(&[BODY], rect())]),
            added,
        ],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a new slide may carry notes now: {other:?}"),
    };

    assert!(has_part(&patched, "ppt/slides/slide2.xml"), "the slide exists");
    assert!(has_part(&patched, NOTES1), "its notes page exists");
    assert!(
        part(&patched, NOTES1).contains("Talk about the second slide"),
        "the note is in the page"
    );
    let slide_rels = part(&patched, "ppt/slides/_rels/slide2.xml.rels");
    assert!(slide_rels.contains("notesSlides/notesSlide1.xml"), "{slide_rels}");
    let notes_rels = part(&patched, "ppt/notesSlides/_rels/notesSlide1.xml.rels");
    assert!(notes_rels.contains("slides/slide2.xml"), "{notes_rels}");
}

#[test]
fn a_deck_without_a_notes_master_refuses_a_new_slide_with_notes() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let added = model_with(vec![shape(&["Second"], rect())], &["Note"]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(&[BODY], rect())]), added],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_master_missing");
        }
        other => panic!("a notes page needs a master to attach to: {other:?}"),
    }
}
