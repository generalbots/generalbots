//! #3268 — the preserve path must cover every edit the UI offers: retyped
//! text, paragraph insert/delete, a moved or resized text box, a table cell and
//! speaker notes. Structural and unmodelled edits live in `structure_tests`;
//! everything the patch cannot express is refused with a typed warning and the
//! source package is left untouched — never a silent regeneration.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    add_part, full_deck, full_deck_with_notes_master, model, model_with, part, raw_entry,
    remove_part, rewrite_part, shape, source_of, table, text_box,
};
use crate::types::PptxPatchReport;

fn untouched_report(original: &[u8], model: &[super::model::ModelSlide]) -> PptxPatchReport {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original, "an untouched deck keeps its bytes");
            report
        }
        other => panic!("an untouched deck must not be rewritten: {other:?}"),
    }
}

#[test]
fn an_untouched_import_saves_the_source_bytes() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Title", "Body"], true)],
        &[Some("Speaker note")],
    );
    let report = untouched_report(
        &original,
        &[model_with(
            vec![shape(&["Title", "Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Speaker note"],
        )],
    );
    assert!(report.warnings.is_empty(), "{report:?}");
    assert_eq!(report.preserved, 3, "two paragraphs and one note");
    assert_eq!(report.re_emitted, 0);
}

#[test]
fn one_edited_paragraph_rewrites_only_that_paragraph() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Title", "Body"], true)], &[None]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["Title", "Body edited"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1);
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a text edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("Body edited"), "{xml}");
    assert!(xml.contains("<a:t>Title</a:t>"), "the other paragraph stays");
}

#[test]
fn an_edited_multi_run_paragraph_is_refused_to_protect_run_formatting() {
    let body = text_box(10, 20, 400, 100, &["Bold plain"], true)
        .replace(
            "<a:p><a:r><a:t>Bold plain</a:t></a:r></a:p>",
            "<a:p><a:r><a:rPr b=\"1\"/><a:t>Bold</a:t></a:r><a:r><a:t> plain</a:t></a:r></a:p>",
        );
    let original = full_deck(&[&body], &[None]);
    let original_before = original.clone();
    let result = preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["Changed text"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve");
    match result {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
            assert_eq!(report.preserved, 0, "a refused edit preserves no model fields");
            assert_eq!(report.re_emitted, 0);
            assert_eq!(report.slides_patched, 0, "a refused edit writes no slide parts");
        }
        other => panic!("a multi-run edit must not flatten formatting: {other:?}"),
    }
    // The preserve API borrows the source and must fail closed: callers can
    // safely leave the original package in place when the model cannot retain
    // run-level formatting.
    assert_eq!(original, original_before, "the source package remains untouched");
}

#[test]
fn editing_one_run_of_a_multi_run_paragraph_preserves_the_others() {
    let body = text_box(10, 20, 400, 100, &["Bold Q1"], true).replace(
        "<a:p><a:r><a:t>Bold Q1</a:t></a:r></a:p>",
        "<a:p><a:r><a:rPr b=\"1\" lang=\"en-US\"/><a:t>Bold </a:t></a:r>\
         <a:r><a:rPr i=\"1\"/><a:t>Q1</a:t></a:r></a:p>",
    );
    let original = full_deck(&[&body], &[None]);
    let source = source_of(&original);
    let mut imported = super::load_pptx(&original).expect("import");
    imported.slides[0].elements[0].content.text = Some("Bold Q2".to_string());
    let imported = super::model_slides(&imported);
    let patched = match preserve_pptx(&original, &source, &imported)
        .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 0);
            assert_eq!(report.re_emitted, 1);
            bytes
        }
        other => panic!("a single-run span edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:t>Bold </a:t>"), "{xml}");
    assert!(xml.contains("<a:t>Q2</a:t>"), "{xml}");
    assert!(xml.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{xml}");
    assert!(xml.contains("<a:rPr i=\"1\"/>"), "{xml}");
    assert_eq!(xml.matches("<a:r>").count(), 2, "{xml}");
}

#[test]
fn an_added_paragraph_is_inserted_next_to_its_neighbour() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["One", "Three"], true)], &[None]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["One", "Two", "Three"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 2);
            assert_eq!(report.re_emitted, 1);
            bytes
        }
        other => panic!("an added paragraph must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    let order: Vec<usize> = ["One", "Two", "Three"]
        .iter()
        .map(|text| xml.find(text).expect("text present"))
        .collect();
    assert!(order[0] < order[1] && order[1] < order[2], "{xml}");
    assert_eq!(xml.matches("<a:p>").count(), 3, "{xml}");
}

#[test]
fn a_removed_paragraph_is_deleted_from_the_shape() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["One", "Two", "Three"], true)],
        &[None],
    );
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["One", "Three"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 2);
            assert_eq!(report.re_emitted, 0);
            bytes
        }
        other => panic!("a deleted paragraph must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(!xml.contains(">Two<"), "{xml}");
    assert!(xml.contains(">One<") && xml.contains(">Three<"), "{xml}");
}

#[test]
fn a_moved_text_box_rewrites_only_its_rectangle() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(&["Body"], (50.0, 20.0, 200.0, 120.0))])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1, "the text was not edited");
            assert_eq!(report.re_emitted, 0);
            bytes
        }
        other => panic!("a moved text box must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:off x=\"635000\" y=\"254000\"/>"), "{xml}");
    assert!(xml.contains("<a:ext cx=\"2540000\" cy=\"1524000\"/>"), "{xml}");
    assert!(xml.contains("<a:t>Body</a:t>"), "text untouched");
}

#[test]
fn a_table_cell_edit_is_patched_in_place() {
    let original = full_deck(&[&table(&[&["Name", "Total"], &["Rice", "10"]])], &[None]);
    let mut slide = model(Vec::new());
    slide.tables = vec![super::model::ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string()],
            vec!["Rice".to_string(), "12".to_string()],
        ],
    }];
    let patched = match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 3);
            assert_eq!(report.re_emitted, 1);
            bytes
        }
        other => panic!("a table cell edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:t>12</a:t>"), "{xml}");
    assert!(xml.contains("<a:t>Rice</a:t>"), "the other cells stay");
}

#[test]
fn a_notes_edit_patches_only_the_notes_body() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[Some("Talk about rice")],
    );
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1, "the slide text is untouched");
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a notes edit must patch: {other:?}"),
    };
    let notes = part(&patched, "ppt/notesSlides/notesSlide1.xml");
    assert!(notes.contains("<a:t>Talk about beans</a:t>"), "{notes}");
    assert!(!notes.contains("Talk about rice"), "{notes}");
    assert!(
        notes.contains("<p:ph type=\"sldImg\"/>"),
        "the generated placeholders stay: {notes}"
    );
    assert!(notes.contains("<a:t>Slide image</a:t>"), "{notes}");
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Body</a:t>"), "the slide text stays");
}

#[test]
fn adding_notes_to_a_slide_without_a_page_synthesizes_the_master() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["New note"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.re_emitted, 1);
            bytes
        }
        other => panic!("a deck without a notes master must synthesize one: {other:?}"),
    };
    assert!(
        crate::ooxml::package::part_names(&patched)
            .expect("parts")
            .iter()
            .any(|name| name == "ppt/notesMasters/notesMaster1.xml"),
        "the notes master was created"
    );
}

#[test]
fn an_added_picture_is_refused() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let mut slide = model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]);
    slide.pictures = 1;
    match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "element_added");
        }
        other => panic!("an added picture cannot stay in a preserved package: {other:?}"),
    }
}

#[test]
fn the_patch_never_touches_an_unrelated_part() {
    let original = full_deck(
        &[
            &text_box(10, 20, 400, 100, &["Body"], true),
            &text_box(10, 20, 400, 100, &["Other"], true),
        ],
        &[None, None],
    );
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[
            model(vec![shape(&["Body edited"], (10.0, 20.0, 400.0, 100.0))]),
            model(vec![shape(&["Other"], (10.0, 20.0, 400.0, 100.0))]),
        ],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("one edited slide must patch: {other:?}"),
    };
    assert_eq!(
        super::test_support::raw_entry(&patched, "ppt/slides/slide2.xml"),
        super::test_support::raw_entry(&original, "ppt/slides/slide2.xml"),
        "the untouched slide keeps its bytes"
    );
}

#[test]
fn the_report_counts_what_the_patch_did() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["One", "Two"], true)], &[None]);
    let report = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["One edited", "Two", "Three"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(_, report) => report,
        other => panic!("one rewrite and one insert must patch: {other:?}"),
    };
    assert_eq!(report.preserved, 1);
    assert_eq!(report.re_emitted, 2);
    assert_eq!(report.slides_patched, 1);
    assert!(report.summary().contains("1 paragraph(s) preserved"));
}

#[path = "preserve_refusal_tests.rs"]
mod refusal_tests;
