//! PPTX half of the fidelity contract (#2041/#2044): the attached deck carries
//! theme, masters, layouts, notes, charts and media the canvas model cannot
//! re-emit, so an untouched save must return it verbatim and an edit must touch
//! exactly one slide part.

use botslides::ooxml::{load_pptx_preserving, paragraph_texts};
use botslides::pptx::{load_pptx, model_slides, preserve_pptx, PreservedPptx, SourceTexts};

use crate::{changed_parts, fixture, part, part_hashes, PPTX_FIXTURE};

/// Rule 1+2: importing the real deck and saving it untouched returns the source
/// package byte for byte, so every part hash matches the original.
#[test]
fn pptx_untouched_save_returns_the_source_package() {
    let original = fixture(PPTX_FIXTURE);
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse the deck"));
    let imported = load_pptx(&original).expect("import the deck");
    let model = model_slides(&imported);

    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(
                bytes, original,
                "an untouched save must not rewrite the deck"
            );
            assert_eq!(
                part_hashes(&bytes),
                part_hashes(&original),
                "every part must hash identically"
            );
        }
        other => panic!("an untouched import must save the source, got {other:?}"),
    }
}

/// Rule 2: editing one text run rewrites only the slide part that owns it.
#[test]
fn pptx_single_text_edit_changes_only_the_edited_slide() {
    let original = fixture(PPTX_FIXTURE);
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse the deck"));
    let imported = load_pptx(&original).expect("import the deck");
    let mut model = model_slides(&imported);

    let (index, edited) = model
        .iter_mut()
        .enumerate()
        .find_map(|(index, slide)| {
            let paragraph = slide
                .shapes
                .iter_mut()
                .flat_map(|shape| shape.paragraphs.iter_mut())
                .find(|line| !line.trim().is_empty())?;
            paragraph.push_str(" (edited)");
            Some((index, paragraph.clone()))
        })
        .expect("fixture must contain an editable paragraph");

    let patched = match preserve_pptx(&original, &source, &model).expect("patch") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a text edit must patch the source, got {other:?}"),
    };

    assert_eq!(
        changed_parts(&original, &patched),
        vec![source.parts[index].clone()],
        "only the edited slide part may change"
    );
    // A paragraph can be split across several runs, so the patch is verified on
    // the scanned paragraph text rather than on a raw substring of the XML.
    let texts = paragraph_texts(&part(&patched, &source.parts[index]));
    assert!(
        texts.contains(&edited),
        "the edit must reach the slide XML, got {texts:?}"
    );
}

/// Rule 4: adding a slide with unsupported media is refused explicitly.
#[test]
fn pptx_structural_and_corrupt_sources_are_explicit() {
    let original = fixture(PPTX_FIXTURE);
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse the deck"));
    let mut model = model_slides(&load_pptx(&original).expect("import the deck"));
    let mut added = model.first().expect("fixture must have slides").clone();
    added.source_id = None;
    added.needs_media = true;
    model.push(added);
    match preserve_pptx(&original, &source, &model).expect("decision") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "slide_add_unsupported")
        }
        other => panic!("a new slide requiring media must be refused, got {other:?}"),
    }

    assert!(
        load_pptx_preserving(b"not a zip package").is_err(),
        "a corrupt source must be reported, not replaced by a fresh deck"
    );
}

/// Q03 rule: one allowed edit, cold reopen, a second edit on the reopened deck
/// and undo back to the original text. Every step must touch only the edited
/// slide part and the untouched reopen save must return the patched package.
#[test]
fn pptx_edit_cold_reopen_second_edit_and_undo_preserve_unrelated_slides() {
    let original = fixture(PPTX_FIXTURE);
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse the deck"));
    let imported = load_pptx(&original).expect("import the deck");
    let mut model = model_slides(&imported);

    let mut original_paragraph = String::new();
    let (index, edited) = model
        .iter_mut()
        .enumerate()
        .find_map(|(index, slide)| {
            let paragraph = slide
                .shapes
                .iter_mut()
                .flat_map(|shape| shape.paragraphs.iter_mut())
                .find(|line| !line.trim().is_empty())?;
            let before = paragraph.clone();
            paragraph.push_str(" (edit one)");
            original_paragraph = before;
            Some((index, paragraph.clone()))
        })
        .expect("fixture must contain an editable paragraph");
    let first = match preserve_pptx(&original, &source, &model).expect("first patch") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a text edit must patch the source, got {other:?}"),
    };
    assert_eq!(
        changed_parts(&original, &first),
        vec![source.parts[index].clone()]
    );

    let reopened_source =
        SourceTexts::of(&load_pptx_preserving(&first).expect("cold reopen the patched deck"));
    let reopened_model = model_slides(&load_pptx(&first).expect("import the patched deck"));
    match preserve_pptx(&first, &reopened_source, &reopened_model).expect("untouched reopen") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(bytes, first, "cold reopen untouched save must be stable");
        }
        other => panic!("an untouched reopened deck must save its source, got {other:?}"),
    }
    let texts = paragraph_texts(&part(&first, &source.parts[index]));
    assert!(
        texts.contains(&edited) && texts.iter().any(|text| text.ends_with(" (edit one)")),
        "fresh parser must see the first edit, got {texts:?}"
    );

    let mut second_model = reopened_model;
    let (second_index, second_edited) = second_model
        .iter_mut()
        .enumerate()
        .find_map(|(index, slide)| {
            let paragraph = slide
                .shapes
                .iter_mut()
                .flat_map(|shape| shape.paragraphs.iter_mut())
                .find(|line| line.ends_with(" (edit one)"))?;
            paragraph.push_str(" (edit two)");
            Some((index, paragraph.clone()))
        })
        .expect("reopened deck must contain the first edit");
    assert_eq!(second_index, index, "the second edit must target the same slide");
    let second = match preserve_pptx(&first, &reopened_source, &second_model).expect("second patch")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a second text edit must patch the source, got {other:?}"),
    };
    assert_eq!(
        changed_parts(&first, &second),
        vec![source.parts[index].clone()]
    );
    let second_texts = paragraph_texts(&part(&second, &source.parts[index]));
    assert!(
        second_texts.iter().any(|text| text == &second_edited),
        "fresh parser must see the second edit, got {second_texts:?}"
    );

    let source2 = SourceTexts::of(&load_pptx_preserving(&second).expect("reopen second edit"));
    let mut undo_model = model_slides(&load_pptx(&second).expect("import second edit"));
    let mut undone = false;
    for slide in &mut undo_model {
        for shape in &mut slide.shapes {
            for paragraph in &mut shape.paragraphs {
                if paragraph.ends_with(" (edit one) (edit two)") {
                    *paragraph = original_paragraph.clone();
                    undone = true;
                }
            }
        }
    }
    assert!(undone, "undo must find the edited paragraph");
    let undo = match preserve_pptx(&second, &source2, &undo_model).expect("undo patch") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("undo must patch the source, got {other:?}"),
    };
    assert_eq!(
        changed_parts(&second, &undo),
        vec![source.parts[index].clone()]
    );
    let undo_texts = paragraph_texts(&part(&undo, &source.parts[index]));
    assert!(
        undo_texts.contains(&original_paragraph),
        "fresh parser must see the original paragraph after undo, got {undo_texts:?}"
    );
    assert_eq!(
        fixture(PPTX_FIXTURE),
        original,
        "the original fixture must stay untouched"
    );
}
