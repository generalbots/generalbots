//! #4259: duplicate-title slide identity, swap/delete ownership and shared
//! package resource coverage for the preserve path.

use super::duplicate_title_fixture::{
    duplicate_title_deck, duplicate_title_deck_b_linking_to_a, picture_only_deck,
};
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{has_part, part, raw_entry, source_of};
use super::{align_slides, load_pptx, model_slides};
use crate::pptx::model::ModelSlide;

fn preserved(original: &[u8], model: &[ModelSlide]) -> Vec<u8> {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("the structural edit must patch: {other:?}"),
    }
}

fn imported_model(original: &[u8]) -> Vec<ModelSlide> {
    let presentation = load_pptx(original).expect("import");
    model_slides(&presentation)
}

fn xml_and_rels(bytes: &[u8]) -> Vec<(String, String)> {
    use std::io::Read;
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(std::borrow::Cow::into_owned).unwrap_or_default();
        if !(name.ends_with(".xml") || name.ends_with(".rels")) {
            continue;
        }
        let mut content = String::new();
        file.read_to_string(&mut content).expect("read");
        out.push((name, content));
    }
    out
}

fn assert_no_dangling_references(bytes: &[u8], dropped_parts: &[&str]) {
    for (name, content) in xml_and_rels(bytes) {
        for dropped in dropped_parts {
            assert!(
                !content.contains(dropped),
                "{name} still mentions dropped part {dropped}: {content}"
            );
        }
    }
}

fn assert_raw_unchanged(original: &[u8], patched: &[u8], parts: &[&str]) {
    for name in parts {
        assert_eq!(
            raw_entry(patched, name),
            raw_entry(original, name),
            "{name} must keep its bytes"
        );
    }
}

#[test]
fn deleting_the_first_duplicate_title_slide_keeps_second_slides_notes_comments_media_and_hyperlinks() {
    let original = duplicate_title_deck();
    let source = source_of(&original);
    assert_eq!(source.slides.len(), 2);
    assert_eq!(source.slides[0].texts, vec!["Review".to_string()]);
    assert_eq!(source.slides[1].texts, vec!["Review".to_string()]);
    assert_eq!(
        source.slides[0].source_id,
        "pptx:256:ppt/slides/slide1.xml"
    );
    assert_eq!(
        source.slides[1].source_id,
        "pptx:257:ppt/slides/slide2.xml"
    );

    let mut model = imported_model(&original);
    assert_eq!(
        model[0].source_id.as_deref(),
        Some("pptx:256:ppt/slides/slide1.xml")
    );
    assert_eq!(
        model[1].source_id.as_deref(),
        Some("pptx:257:ppt/slides/slide2.xml")
    );
    model.remove(0);
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1)]);
    assert_eq!(alignment.removed, vec![0]);

    let patched = preserved(&original, &model);
    for dropped in [
        "ppt/slides/slide1.xml",
        "ppt/slides/_rels/slide1.xml.rels",
        "ppt/notesSlides/notesSlide1.xml",
        "ppt/notesSlides/_rels/notesSlide1.xml.rels",
        "ppt/comments/comment1.xml",
        "ppt/media/imageA.png",
    ] {
        assert!(!has_part(&patched, dropped), "{dropped} was owned by A");
    }
    assert_raw_unchanged(
        &original,
        &patched,
        &[
            "ppt/slides/slide2.xml",
            "ppt/slides/_rels/slide2.xml.rels",
            "ppt/notesSlides/notesSlide2.xml",
            "ppt/notesSlides/_rels/notesSlide2.xml.rels",
            "ppt/comments/comment2.xml",
            "ppt/commentAuthors.xml",
            "ppt/media/imageB.png",
            "ppt/media/imageShared.png",
            "ppt/notesMasters/notesMaster1.xml",
        ],
    );
    assert!(part(&patched, "ppt/notesSlides/notesSlide2.xml").contains("B-only"));
    let comment = part(&patched, "ppt/comments/comment2.xml");
    assert!(comment.contains("B comment") && comment.contains("authorId=\"1\""));
    let authors = part(&patched, "ppt/commentAuthors.xml");
    assert!(authors.contains("Alice") && authors.contains("Bob"));
    let slide2_rels = part(&patched, "ppt/slides/_rels/slide2.xml.rels");
    for kept in [
        "notesSlide2.xml",
        "comment2.xml",
        "imageB.png",
        "imageShared.png",
        "https://example.invalid/slide-b",
        "../slides/slide2.xml",
    ] {
        assert!(slide2_rels.contains(kept), "missing {kept}: {slide2_rels}");
    }
    for lost in [
        "notesSlide1.xml",
        "comment1.xml",
        "imageA.png",
        "https://example.invalid/slide-a",
    ] {
        assert!(
            !slide2_rels.contains(lost),
            "slide2 must not inherit {lost}: {slide2_rels}"
        );
    }
    let presentation = part(&patched, "ppt/presentation.xml");
    assert!(presentation.contains("id=\"257\"") && presentation.contains("r:id=\"rId3\""));
    assert!(!presentation.contains("id=\"256\""));
    assert!(presentation.contains("Review Show") && presentation.contains("B Only"));
    assert!(!presentation.contains("<p:sld r:id=\"rId2\"/>"));
    let pres_rels = part(&patched, "ppt/_rels/presentation.xml.rels");
    assert!(!pres_rels.contains("slides/slide1.xml"));
    assert!(pres_rels.contains("slides/slide2.xml"));
    assert!(pres_rels.contains("commentAuthors.xml"));
    let types = part(&patched, "[Content_Types].xml");
    for gone in [
        "/ppt/slides/slide1.xml",
        "/ppt/notesSlides/notesSlide1.xml",
        "/ppt/comments/comment1.xml",
    ] {
        assert!(!types.contains(gone), "stale content type {gone}: {types}");
    }
    assert_no_dangling_references(
        &patched,
        &[
            "ppt/slides/slide1.xml",
            "ppt/notesSlides/notesSlide1.xml",
            "ppt/comments/comment1.xml",
            "ppt/media/imageA.png",
        ],
    );

    // Repeat deleting B on a fresh copy: A keeps its own owner resources too.
    let mut fresh = imported_model(&original);
    fresh.remove(1);
    let patched_b = preserved(&original, &fresh);
    for dropped in [
        "ppt/slides/slide2.xml",
        "ppt/notesSlides/notesSlide2.xml",
        "ppt/comments/comment2.xml",
        "ppt/media/imageB.png",
    ] {
        assert!(!has_part(&patched_b, dropped), "{dropped} was owned by B");
    }
    assert_raw_unchanged(
        &original,
        &patched_b,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/_rels/slide1.xml.rels",
            "ppt/notesSlides/notesSlide1.xml",
            "ppt/comments/comment1.xml",
            "ppt/media/imageA.png",
            "ppt/media/imageShared.png",
            "ppt/commentAuthors.xml",
        ],
    );
    let presentation_b = part(&patched_b, "ppt/presentation.xml");
    assert!(presentation_b.contains("id=\"256\"") && presentation_b.contains("Review Show"));
    assert!(!presentation_b.contains("id=\"257\""));
    assert!(
        !presentation_b.contains("B Only"),
        "a custom show losing every slide is removed: {presentation_b}"
    );
    assert!(part(&patched_b, "ppt/notesSlides/notesSlide1.xml").contains("A-only"));
    assert!(part(&patched_b, "ppt/comments/comment1.xml").contains("A comment"));
    let slide1_rels = part(&patched_b, "ppt/slides/_rels/slide1.xml.rels");
    assert!(slide1_rels.contains("https://example.invalid/slide-a"));
    assert!(slide1_rels.contains("imageShared.png"));
    assert_no_dangling_references(
        &patched_b,
        &[
            "ppt/slides/slide2.xml",
            "ppt/notesSlides/notesSlide2.xml",
            "ppt/comments/comment2.xml",
            "ppt/media/imageB.png",
        ],
    );
}

#[test]
fn swapping_duplicate_title_slides_then_editing_note_and_title_writes_to_the_right_owner() {
    let original = duplicate_title_deck();
    let source = source_of(&original);
    let mut model = imported_model(&original);
    model.swap(0, 1);
    assert_eq!(
        model[0].source_id.as_deref(),
        Some("pptx:257:ppt/slides/slide2.xml")
    );
    model[0].notes = vec!["B-only edited".to_string()];
    model[0].shapes[0].paragraphs = vec!["Review updated".to_string()];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1), (1, 0)]);
    assert!(!alignment.is_ambiguous());

    let patched = preserved(&original, &model);
    let presentation = part(&patched, "ppt/presentation.xml");
    let first_is_b = presentation.find("id=\"257\"").expect("B's persistent id");
    let second_is_a = presentation.find("id=\"256\"").expect("A's persistent id");
    assert!(first_is_b < second_is_a, "B moved first: {presentation}");
    let notes_b = part(&patched, "ppt/notesSlides/notesSlide2.xml");
    assert!(notes_b.contains("B-only edited"), "{notes_b}");
    assert_raw_unchanged(
        &original,
        &patched,
        &[
            "ppt/notesSlides/notesSlide1.xml",
            "ppt/comments/comment1.xml",
            "ppt/comments/comment2.xml",
            "ppt/media/imageA.png",
            "ppt/media/imageB.png",
            "ppt/media/imageShared.png",
            "ppt/slides/_rels/slide2.xml.rels",
        ],
    );
    assert!(part(&patched, "ppt/notesSlides/notesSlide1.xml").contains("A-only"));
    let slide2 = part(&patched, "ppt/slides/slide2.xml");
    assert!(slide2.contains("Review updated"), "{slide2}");
    assert_eq!(
        raw_entry(&patched, "ppt/slides/slide1.xml"),
        raw_entry(&original, "ppt/slides/slide1.xml"),
        "A's slide part is untouched"
    );

    // Cold reopen the saved package: the persisted source ids keep B first and
    // A untouched; a second save is a byte-for-byte no-op.
    let reopened_source = source_of(&patched);
    let reopened = imported_model(&patched);
    assert_eq!(
        reopened[0].source_id.as_deref(),
        Some("pptx:257:ppt/slides/slide2.xml")
    );
    assert_eq!(
        reopened[1].source_id.as_deref(),
        Some("pptx:256:ppt/slides/slide1.xml")
    );
    assert_eq!(reopened[0].notes, vec!["B-only edited".to_string()]);
    assert_eq!(reopened[1].notes, vec!["A-only".to_string()]);
    assert_eq!(reopened[0].shapes[0].paragraphs, vec!["Review updated".to_string()]);
    assert_eq!(reopened[1].shapes[0].paragraphs, vec!["Review".to_string()]);
    match preserve_pptx(&patched, &reopened_source, &reopened).expect("second save") {
        PreservedPptx::Unchanged(bytes, _) => assert_eq!(bytes, patched),
        other => panic!("cold reopen must keep the deck unchanged: {other:?}"),
    }
}

#[test]
fn picture_only_duplicate_slides_keep_owner_through_swap_and_delete() {
    let original = picture_only_deck();
    let source = source_of(&original);
    assert_eq!(source.slides.len(), 2);
    assert!(source.slides[0].texts.is_empty());
    assert!(source.slides[1].texts.is_empty());
    assert_eq!(
        source.slides[0].source_id,
        "pptx:300:ppt/slides/slide1.xml"
    );
    assert_eq!(
        source.slides[1].source_id,
        "pptx:301:ppt/slides/slide2.xml"
    );

    let mut swapped = imported_model(&original);
    swapped.swap(0, 1);
    let alignment = align_slides(&source, &swapped);
    assert_eq!(alignment.pairs, vec![(0, 1), (1, 0)]);
    assert!(!alignment.is_ambiguous());
    let patched = preserved(&original, &swapped);
    let presentation = part(&patched, "ppt/presentation.xml");
    let first = presentation.find("id=\"301\"").expect("second slide id");
    let second = presentation.find("id=\"300\"").expect("first slide id");
    assert!(first < second, "{presentation}");
    assert_raw_unchanged(
        &original,
        &patched,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/media/imageA.png",
            "ppt/media/imageB.png",
        ],
    );

    let mut deleted = imported_model(&original);
    deleted.remove(0);
    let delete_alignment = align_slides(&source, &deleted);
    assert_eq!(delete_alignment.pairs, vec![(0, 1)]);
    assert_eq!(delete_alignment.removed, vec![0]);
    let patched_delete = preserved(&original, &deleted);
    assert!(!has_part(&patched_delete, "ppt/slides/slide1.xml"));
    assert!(!has_part(&patched_delete, "ppt/media/imageA.png"));
    assert_raw_unchanged(
        &original,
        &patched_delete,
        &[
            "ppt/slides/slide2.xml",
            "ppt/slides/_rels/slide2.xml.rels",
            "ppt/media/imageB.png",
        ],
    );
    let types = part(&patched_delete, "[Content_Types].xml");
    assert!(!types.contains("/ppt/slides/slide1.xml"), "{types}");
}

#[test]
fn duplicate_picture_only_slides_without_ids_refuse_delete() {
    let original = picture_only_deck();
    let source = source_of(&original);
    let mut model = imported_model(&original);
    model.remove(0);
    if let Some(slide) = model.first_mut() {
        slide.source_id = None;
    }
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert!(
                report.warning_codes().contains("slide_identity_ambiguous"),
                "{}",
                report.warning_codes()
            );
        }
        other => panic!("ambiguous picture-only ownership must refuse: {other:?}"),
    }
}

#[test]
fn deleting_a_slide_that_a_survivor_links_to_is_refused_without_orphan_relationship() {
    let original = duplicate_title_deck_b_linking_to_a();
    let source = source_of(&original);
    let mut model = imported_model(&original);
    model.remove(0);
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1)]);
    assert_eq!(alignment.removed, vec![0]);
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert!(
                report.warning_codes().contains("slide_delete_blocked"),
                "{}",
                report.warning_codes()
            );
        }
        other => panic!("a surviving reference must block the delete: {other:?}"),
    }
}
