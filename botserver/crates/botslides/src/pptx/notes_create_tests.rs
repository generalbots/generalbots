//! #3268 — a slide without a notes page gets one *into* the original package.

use super::notes_create::{apply_notes_creations, notes_master, NewNotes};
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    add_part, full_deck, full_deck_with_notes_master, has_part, model, model_with, part,
    remove_part, rewrite_part, shape, source_of, text_box,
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
    assert!(
        notes_rels.contains(
            "Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\""
        ),
        "{notes_rels}"
    );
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
fn a_deck_without_a_notes_master_gets_a_minimal_master_and_notes_page() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let model = [model_with(vec![shape(&[BODY], rect())], &["Note"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("without a notes master the master must be synthesized: {other:?}"),
    };
    assert!(has_part(&patched, "ppt/notesMasters/notesMaster1.xml"));
    assert_eq!(
        notes_master(&patched).expect("notes master lookup"),
        Some("ppt/notesMasters/notesMaster1.xml".to_string())
    );
    let imported = crate::pptx::load_pptx(&patched).expect("the patched deck must import");
    assert_eq!(
        imported.slides.first().and_then(|slide| slide.notes.clone()),
        Some("Note".to_string())
    );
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
fn a_deck_without_a_notes_master_attaches_a_new_slide_with_notes() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let added = model_with(vec![shape(&["Second"], rect())], &["Note"]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(&[BODY], rect())]), added],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a notes master must be synthesized for the new slide: {other:?}"),
    };
    assert!(has_part(&patched, "ppt/notesMasters/notesMaster1.xml"));
    assert!(part(&patched, NOTES1).contains("<a:t>Note</a:t>"));
}

#[test]
fn created_notes_relationships_resolve_with_backlinks_and_valid_placeholder() {
    let original = deck_with_master();
    let model = [model_with(vec![shape(&[BODY], rect())], &["One", "Two"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("adding speaker notes must patch: {other:?}"),
    };
    let slide_rels = part(&patched, "ppt/slides/_rels/slide1.xml.rels");
    assert_eq!(
        crate::ooxml::notes::notes_part_checked(&slide_rels, SLIDE1).expect("slide rels"),
        Some(NOTES1.to_string())
    );
    let notes_rels = part(&patched, "ppt/notesSlides/_rels/notesSlide1.xml.rels");
    assert!(crate::ooxml::notes::notes_backlink(&notes_rels, NOTES1, SLIDE1));
    let notes = crate::ooxml::notes::parse_notes(NOTES1, &part(&patched, NOTES1));
    assert!(notes.invalid.is_none(), "{:?}", notes.invalid);
    assert_eq!(notes.paragraphs, vec!["One".to_string(), "Two".to_string()]);
    assert_eq!(
        notes.body.first().and_then(|(_, shape)| shape.placeholder.as_deref()),
        Some("body")
    );
    assert_eq!(
        notes_master(&patched).expect("notes master lookup"),
        Some("ppt/notesMasters/notesMaster1.xml".to_string())
    );
}

#[test]
fn an_orphan_notes_master_is_linked_into_presentation_and_content_types() {
    let original = deck_with_master();
    let original = rewrite_part(&original, "ppt/_rels/presentation.xml.rels", |rels| {
        rels.replace(
            "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>",
            "",
        )
    });
    let original = rewrite_part(&original, "[Content_Types].xml", |types| {
        types.replace(
            "<Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml\"/>",
            "",
        )
    });
    assert_eq!(
        notes_master(&original).expect("orphan master lookup"),
        Some("ppt/notesMasters/notesMaster1.xml".to_string())
    );
    let model = [model_with(vec![shape(&[BODY], rect())], &["Orphan master note"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("notes creation must complete the master link: {other:?}"),
    };
    let presentation = part(&patched, "ppt/presentation.xml");
    assert!(presentation.contains("notesMasterIdLst"), "{presentation}");
    assert!(presentation.contains("notesMasterId"), "{presentation}");
    let presentation_rels = part(&patched, "ppt/_rels/presentation.xml.rels");
    assert!(presentation_rels.contains("notesMasters/notesMaster1.xml"), "{presentation_rels}");
    assert!(
        presentation_rels.contains(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster"
        ),
        "{presentation_rels}"
    );
    let types = part(&patched, "[Content_Types].xml");
    assert!(types.contains("/ppt/notesMasters/notesMaster1.xml"), "{types}");
    assert!(types.contains("presentationml.notesMaster+xml"), "{types}");
    let notes_rels = part(&patched, "ppt/notesSlides/_rels/notesSlide1.xml.rels");
    assert!(notes_rels.contains("notesMasters/notesMaster1.xml"), "{notes_rels}");
    assert!(
        notes_rels.contains(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster"
        ),
        "{notes_rels}"
    );
    assert!(crate::ooxml::notes::notes_backlink(&notes_rels, NOTES1, SLIDE1));
}

#[test]
fn a_missing_or_malformed_notes_master_part_is_refused() {
    let original = deck_with_master();
    let missing = remove_part(&original, "ppt/notesMasters/notesMaster1.xml");
    let malformed = rewrite_part(&original, "ppt/notesMasters/notesMaster1.xml", |_| {
        "<not-a-notes-master".to_string()
    });
    let model = [model_with(vec![shape(&[BODY], rect())], &["Note"])];
    for (label, deck) in [("missing", &missing), ("malformed", &malformed)] {
        match preserve_pptx(deck, &source_of(deck), &model).expect("preserve") {
            PreservedPptx::Refused(report) => {
                assert_eq!(report.warning_codes(), "notes_master_missing", "{label}");
            }
            other => panic!("{label} notes master must be refused: {other:?}"),
        }
    }
}

#[test]
fn notes_creation_never_overwrites_or_shares_an_existing_notes_target() {
    let original = full_deck_with_notes_master(
        &[
            &text_box(10, 20, 400, 100, &["First"], true),
            &text_box(10, 20, 400, 100, &["Second"], true),
        ],
        &[Some("Existing"), None],
    );
    let existing_target = apply_notes_creations(
        &original,
        &[NewNotes {
            slide_part: SLIDE1.to_string(),
            lines: vec!["Overwrite".to_string()],
        }],
    )
    .expect_err("slide with notes target must be refused");
    assert!(existing_target.contains("already has notes target"), "{existing_target}");

    let empty = deck_with_master();
    let duplicate = apply_notes_creations(
        &empty,
        &[
            NewNotes {
                slide_part: SLIDE1.to_string(),
                lines: vec!["One".to_string()],
            },
            NewNotes {
                slide_part: SLIDE1.to_string(),
                lines: vec!["Two".to_string()],
            },
        ],
    )
    .expect_err("duplicate slide creation must be refused");
    assert!(duplicate.contains("duplicate notes creation"), "{duplicate}");
}

#[test]
fn notes_creation_skips_a_part_already_referenced_by_another_slide() {
    let original = full_deck_with_notes_master(
        &[
            &text_box(10, 20, 400, 100, &["First"], true),
            &text_box(10, 20, 400, 100, &["Second"], true),
        ],
        &[None, None],
    );
    let referenced = add_part(
        &original,
        "ppt/slides/_rels/slide2.xml.rels",
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/></Relationships>",
    );
    let patched = apply_notes_creations(
        &referenced,
        &[NewNotes {
            slide_part: SLIDE1.to_string(),
            lines: vec!["Fresh".to_string()],
        }],
    )
    .expect("creation must pick an unreferenced notes number");
    assert!(has_part(&patched, "ppt/notesSlides/notesSlide2.xml"));
    assert!(!has_part(&patched, "ppt/notesSlides/notesSlide1.xml"));
    assert_eq!(
        part(&patched, "ppt/slides/_rels/slide2.xml.rels"),
        part(&referenced, "ppt/slides/_rels/slide2.xml.rels"),
        "the other slide's notes reference is untouched"
    );
    assert!(
        part(&patched, "ppt/slides/_rels/slide1.xml.rels")
            .contains("notesSlides/notesSlide2.xml"),
        "the new slide relationship points at the new page"
    );
}

#[test]
fn created_notes_bytes_escape_text_and_round_trip_through_the_validator() {
    let original = deck_with_master();
    let lines = vec!["<Q1 & \"quoted\">".to_string(), "Second & more".to_string()];
    let patched = apply_notes_creations(
        &original,
        &[NewNotes {
            slide_part: SLIDE1.to_string(),
            lines: lines.clone(),
        }],
    )
    .expect("valid creation bytes");
    let xml = part(&patched, NOTES1);
    assert!(xml.contains("&lt;Q1 &amp; &quot;quoted&quot;&gt;"), "{xml}");
    let parsed = crate::ooxml::notes::parse_notes(NOTES1, &xml);
    assert!(parsed.invalid.is_none(), "{:?}", parsed.invalid);
    assert_eq!(parsed.paragraphs, lines);
    let imported = crate::pptx::load_pptx(&patched).expect("created package imports");
    assert_eq!(
        imported.slides.first().and_then(|slide| slide.notes.clone()),
        Some("<Q1 & \"quoted\">\nSecond & more".to_string())
    );
}
