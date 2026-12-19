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
