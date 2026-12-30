//! #4186 — adding/editing speaker notes in a deck without a notes master.
//!
//! A deck exported without speaker notes ships no `ppt/notesMasters` part.
//! Adding notes must synthesize the minimal valid notes graph instead of
//! refusing the export, while keeping every untouched original part
//! byte-identical and keeping truly broken master references refused.

use crate::ooxml::package::part_names;
use crate::ooxml::xml::Document;

use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    add_part, full_deck, full_deck_with_notes_master, has_part, model, model_with, part,
    raw_entry, rewrite_part, shape, source_of, text_box,
};

const BODY: &str = "Body";
const SLIDE1: &str = "ppt/slides/slide1.xml";
const SLIDE1_RELS: &str = "ppt/slides/_rels/slide1.xml.rels";
const NOTES1: &str = "ppt/notesSlides/notesSlide1.xml";
const NOTES1_RELS: &str = "ppt/notesSlides/_rels/notesSlide1.xml.rels";
const MASTER: &str = "ppt/notesMasters/notesMaster1.xml";
const MASTER_RELS: &str = "ppt/notesMasters/_rels/notesMaster1.xml.rels";
const THEME: &str = "ppt/theme/theme1.xml";

fn rect() -> (f64, f64, f64, f64) {
    (10.0, 20.0, 400.0, 100.0)
}

fn valid_xml(bytes: &[u8], name: &str, root_local: &str) -> String {
    let xml = part(bytes, name);
    let document = Document::parse(&xml).unwrap_or_else(|error| panic!("{name}: {error}\n{xml}"));
    assert_eq!(
        document.root().map(|root| root.local.as_str()),
        Some(root_local),
        "{name} root"
    );
    xml
}

fn changed_parts(before: &[u8], after: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let before_names: Vec<String> = part_names(before).expect("before parts");
    let after_names: Vec<String> = part_names(after).expect("after parts");
    for name in &before_names {
        if !after_names.contains(name) || raw_entry(before, name) != raw_entry(after, name) {
            out.push(name.clone());
        }
    }
    for name in &after_names {
        if !before_names.contains(name) {
            out.push(name.clone());
        }
    }
    out.sort();
    out
}

fn with_theme_and_media() -> Vec<u8> {
    let base = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let base = add_part(
        &base,
        THEME,
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Original\"/>",
    );
    let base = add_part(&base, "ppt/media/image1.png", "png-bytes-unchanged");
    let base = add_part(
        &base,
        "ppt/charts/chart1.xml",
        "<c:chartSpace marker=\"keep\"/>",
    );
    let base = add_part(
        &base,
        SLIDE1_RELS,
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://example.invalid/keep\" TargetMode=\"External\"/>\
         </Relationships>",
    );
    let base = rewrite_part(&base, "ppt/_rels/presentation.xml.rels", |rels| {
        rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/></Relationships>",
        )
    });
    rewrite_part(&base, "[Content_Types].xml", |types| {
        types.replace(
            "</Types>",
            "<Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>",
        )
    })
}

#[test]
fn deck_without_notes_master_exports_with_valid_synthesized_master_and_notes() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let model = [model_with(vec![shape(&[BODY], rect())], &["Speaker line one", "Line two"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "no refusal warning: {report:?}");
            assert_eq!(report.slides_patched, 1, "the notes page is the change");
            bytes
        }
        other => panic!("adding notes must export rather than refuse: {other:?}"),
    };

    valid_xml(&patched, MASTER, "notesMaster");
    let master_rels = valid_xml(&patched, MASTER_RELS, "Relationships");
    assert!(
        master_rels.contains("Target=\"../theme/theme1.xml\""),
        "notes master links its theme: {master_rels}"
    );
    valid_xml(&patched, THEME, "theme");
    let presentation = valid_xml(&patched, "ppt/presentation.xml", "presentation");
    assert!(presentation.contains("<p:notesMasterIdLst>"), "{presentation}");
    let presentation_rels = valid_xml(&patched, "ppt/_rels/presentation.xml.rels", "Relationships");
    assert!(
        presentation_rels.contains("relationships/notesMaster")
            && presentation_rels.contains(MASTER.trim_start_matches("ppt/")),
        "{presentation_rels}"
    );
    assert!(
        presentation_rels.contains("relationships/theme")
            && presentation_rels.contains("theme/theme1.xml"),
        "a synthesized theme is also linked from the presentation: {presentation_rels}"
    );
    let types = valid_xml(&patched, "[Content_Types].xml", "Types");
    for marker in [
        "/ppt/notesMasters/notesMaster1.xml",
        "notesMaster+xml",
        "/ppt/notesSlides/notesSlide1.xml",
        "notesSlide+xml",
        "/ppt/theme/theme1.xml",
        "theme+xml",
    ] {
        assert!(types.contains(marker), "content types carry {marker}: {types}");
    }
    let notes = valid_xml(&patched, NOTES1, "notes");
    assert!(notes.contains("<a:t>Speaker line one</a:t>"), "{notes}");
    assert!(notes.contains("<a:t>Line two</a:t>"), "{notes}");
    let notes_rels = valid_xml(&patched, NOTES1_RELS, "Relationships");
    assert!(notes_rels.contains("notesMasters/notesMaster1.xml"), "{notes_rels}");
    assert!(notes_rels.contains("slides/slide1.xml"), "{notes_rels}");
    let slide_rels = valid_xml(&patched, SLIDE1_RELS, "Relationships");
    assert!(slide_rels.contains("notesSlides/notesSlide1.xml"), "{slide_rels}");

    assert_eq!(
        raw_entry(&patched, SLIDE1),
        raw_entry(&original, SLIDE1),
        "the slide part keeps its bytes"
    );
    assert_eq!(
        raw_entry(&patched, "ppt/slideMasters/slideMaster1.xml"),
        raw_entry(&original, "ppt/slideMasters/slideMaster1.xml"),
        "the slide master keeps its bytes"
    );
    let original_types = part(&original, "[Content_Types].xml");
    let original_prefix = &original_types[..original_types.find("</Types>").expect("close")];
    assert!(
        types.starts_with(original_prefix),
        "existing content-type entries stay verbatim"
    );
    let original_rels = part(&original, "ppt/_rels/presentation.xml.rels");
    let original_rels_prefix = &original_rels[..original_rels.find("</Relationships>").expect("close")];
    assert!(
        presentation_rels.starts_with(original_rels_prefix),
        "existing presentation relationships stay verbatim"
    );

    let reopened = crate::pptx::load_pptx(&patched).expect("reopened package");
    assert_eq!(
        reopened.slides.first().and_then(|slide| slide.notes.clone()),
        Some("Speaker line one\nLine two".to_string())
    );
}

#[test]
fn existing_theme_and_unrelated_parts_are_preserved_on_notes_export() {
    let original = with_theme_and_media();
    let model = [model_with(vec![shape(&[BODY], rect())], &["Talk about the chart"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("notes add must patch: {other:?}"),
    };

    let master_rels = part(&patched, MASTER_RELS);
    assert!(
        master_rels.contains("Target=\"../theme/theme1.xml\""),
        "an existing theme is reused: {master_rels}"
    );
    let presentation_rels = part(&patched, "ppt/_rels/presentation.xml.rels");
    assert_eq!(
        presentation_rels.matches("theme/theme1.xml").count(),
        1,
        "no duplicate presentation theme relationship: {presentation_rels}"
    );
    for untouched in [
        THEME,
        "ppt/media/image1.png",
        "ppt/charts/chart1.xml",
        SLIDE1,
    ] {
        assert_eq!(
            raw_entry(&patched, untouched),
            raw_entry(&original, untouched),
            "{untouched} must keep its exact bytes"
        );
    }
    let slide_rels = part(&patched, SLIDE1_RELS);
    assert!(slide_rels.contains("https://example.invalid/keep"), "{slide_rels}");
    assert!(slide_rels.contains("notesSlides/notesSlide1.xml"), "{slide_rels}");
    let original_slide_rels = part(&original, SLIDE1_RELS);
    let original_slide_prefix =
        &original_slide_rels[..original_slide_rels.find("</Relationships>").expect("close")];
    assert!(
        slide_rels.starts_with(original_slide_prefix),
        "existing slide relationships stay verbatim"
    );
    assert!(!has_part(&patched, "ppt/theme/theme2.xml"), "no extra theme was created");
}

#[test]
fn synthesized_notes_export_is_deterministic_and_second_save_is_unchanged() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let source = source_of(&original);
    let model = [model_with(vec![shape(&[BODY], rect())], &["Repeatable note"])];
    let first = match preserve_pptx(&original, &source, &model).expect("first save") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("first save must patch: {other:?}"),
    };
    let second = match preserve_pptx(&original, &source, &model).expect("second save") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("second save must patch: {other:?}"),
    };
    assert_eq!(first, second, "same input writes the same package bytes");
    match preserve_pptx(&first, &source_of(&first), &model).expect("reopen preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, first, "a no-op save keeps the package byte for byte");
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("saved notes must round-trip unchanged: {other:?}"),
    }
}

#[test]
fn existing_notes_edit_stays_minimal_and_no_notes_deck_is_untouched() {
    let no_notes = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let untouched_model = [model(vec![shape(&[BODY], rect())])];
    match preserve_pptx(&no_notes, &source_of(&no_notes), &untouched_model)
        .expect("untouched no-notes preserve")
    {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, no_notes, "no-notes export is unchanged byte for byte");
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("no notes edit must keep the original package: {other:?}"),
    }

    let original = full_deck_with_notes_master(
        &[&text_box(10, 20, 400, 100, &[BODY], true)],
        &[Some("Talk about rice")],
    );
    let model = [model_with(vec![shape(&[BODY], rect())], &["Talk about beans"])];
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("notes edit must patch: {other:?}"),
    };
    assert_eq!(
        changed_parts(&original, &patched),
        vec![NOTES1.to_string()],
        "only the edited notes body changes"
    );
    assert!(part(&patched, NOTES1).contains("Talk about beans"));
}

#[test]
fn export_wrapper_does_not_refuse_synthesized_notes() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let mut presentation = crate::pptx::load_pptx(&original).expect("import");
    presentation.slides[0].notes = Some("Exported speaker note".to_string());
    let exported = crate::pptx::export_pptx_with_original(&presentation, Some(&original))
        .expect("export wrapper");
    assert!(!exported.refused, "notes export must not return a 409 refusal");
    assert_eq!(exported.fidelity, "preserved");
    assert!(exported.reason.is_none(), "{:?}", exported.reason);
    assert!(exported.in_place);
    assert!(exported.patch.warnings.is_empty(), "{:?}", exported.patch.warnings);
    assert!(part(&exported.bytes, MASTER).contains("<p:notesMaster"));
    let reopened = crate::pptx::load_pptx(&exported.bytes).expect("reopen exported");
    assert_eq!(
        reopened.slides[0].notes.as_deref(),
        Some("Exported speaker note")
    );
}

#[test]
fn dangling_notes_master_reference_is_still_refused_honestly() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &[BODY], true)], &[None]);
    let dangling = rewrite_part(&original, "ppt/_rels/presentation.xml.rels", |rels| {
        rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rId99\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/></Relationships>",
        )
    });
    let model = [model_with(vec![shape(&[BODY], rect())], &["Note"])];
    match preserve_pptx(&dangling, &source_of(&dangling), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_master_missing");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a dangling master reference must stay refused: {other:?}"),
    }
}
