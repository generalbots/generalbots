//! Preserve-path refusal tests for protected, grouped, ambiguous and notes content.

use super::super::preserve::{preserve_pptx, PreservedPptx};
use super::super::test_support::{
    add_part, full_deck, full_deck_with_notes_master, has_part, model, model_with, remove_part,
    rewrite_part, shape, source_of, text_box,
};

#[test]
fn an_edited_field_paragraph_is_refused() {
    let body = text_box(10, 20, 400, 100, &["1"], true).replace(
        "<a:p><a:r><a:t>1</a:t></a:r></a:p>",
        "<a:p><a:fld id=\"{GUID}\" type=\"slidenum\"><a:rPr/><a:t>1</a:t></a:fld></a:p>",
    );
    let original = full_deck(&[&body], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["2"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "paragraph_field_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a field paragraph must not be rewritten: {other:?}"),
    }
}

#[test]
fn an_edited_grouped_shape_text_preserves_the_group() {
    let box_xml = text_box(10, 20, 400, 100, &["Grouped text"], true);
    let body = format!(
        "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"100\" cy=\"100\"/></a:xfrm></p:grpSpPr>{box_xml}</p:grpSp>"
    );
    let original = full_deck(&[&body], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["Changed grouped"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            let xml = super::super::test_support::part(&bytes, "ppt/slides/slide1.xml");
            assert!(xml.contains("<a:t>Changed grouped</a:t>"), "{xml}");
            assert!(xml.contains("<p:grpSp>"), "group structure survives: {xml}");
            assert!(
                xml.contains("<a:ext cx=\"100\" cy=\"100\"/>"),
                "group transform survives: {xml}"
            );
        }
        other => panic!("grouped text edits must preserve the group: {other:?}"),
    }
}

#[test]
fn moving_a_shape_without_an_authored_transform_is_refused() {
    let no_xfrm = text_box(10, 20, 400, 100, &["No transform"], true)
        .replace(
            "<a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>",
            "",
        );
    let original = full_deck(&[&no_xfrm], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["No transform"],
            (50.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_geometry_missing");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a missing transform must be refused when moved: {other:?}"),
    }
}

#[test]
fn out_of_range_geometry_is_refused_with_a_typed_code() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Text"], true)], &[None]);
    let source = source_of(&original);
    for value in [f64::NAN, f64::INFINITY, 1.0e30] {
        let mut edited = model(vec![shape(&["Text"], (10.0, 20.0, 400.0, 100.0))]);
        edited[0].shapes[0].rect.x = value;
        match preserve_pptx(&original, &source, &[edited]).expect("preserve") {
            PreservedPptx::Refused(report) => {
                assert_eq!(report.warning_codes(), "geometry_out_of_range", "{value}");
                assert_eq!(report.slides_patched, 0, "{value}");
            }
            other => panic!("out-of-range geometry {value} must refuse: {other:?}"),
        }
    }
}

#[test]
fn duplicate_shape_identity_blocks_an_edit_on_that_slide() {
    let first = text_box(10, 20, 400, 100, &["Same"], true).replace(
        "<p:sp><p:nvSpPr><p:cNvSpPr txBox=\"1\"/></p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"First\"/><p:cNvSpPr txBox=\"1\"/></p:nvSpPr>",
    );
    let second = text_box(10, 120, 400, 100, &["Other"], true).replace(
        "<p:sp><p:nvSpPr><p:cNvSpPr txBox=\"1\"/></p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"Second\"/><p:cNvSpPr txBox=\"1\"/></p:nvSpPr>",
    );
    let original = full_deck(&[&format!("{first}{second}")], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![
            shape(&["Same"], (10.0, 20.0, 400.0, 100.0)),
            shape(&["Other edited"], (10.0, 120.0, 400.0, 100.0)),
        ])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_identity_ambiguous");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("duplicate shape ids must refuse the edit: {other:?}"),
    }
}

#[test]
fn malformed_group_nesting_blocks_an_edit_on_that_slide() {
    // Well-formed XML whose group close tag has legal XML whitespace; the
    // scanner cannot match it literally and must fail closed on the grouping.
    let body = format!(
        "<p:grpSp><p:grpSpPr/>{}</p:grpSp >",
        text_box(10, 20, 400, 100, &["Inside"], true)
    );
    let original = full_deck(&[&body], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(
            &["Inside"],
            (10.0, 20.0, 400.0, 100.0),
        )])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "group_structure_unresolved");
        }
        other => panic!("malformed grouping must refuse: {other:?}"),
    }
}

#[test]
fn a_notes_edit_with_an_unexpected_placeholder_is_refused() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[Some("Talk about rice")],
    );
    let broken = rewrite_part(&original, "ppt/notesSlides/notesSlide1.xml", |xml| {
        xml.replace("<p:ph type=\"body\"/>", "<p:ph type=\"title\"/>")
    });
    match preserve_pptx(
        &broken,
        &source_of(&broken),
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_target_invalid");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("unexpected notes placeholder must refuse: {other:?}"),
    }
}

#[test]
fn a_missing_notes_target_is_refused_instead_of_creating_a_guessed_page() {
    let original = full_deck_with_notes_master(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[Some("Talk about rice")],
    );
    let broken = remove_part(&original, "ppt/notesSlides/notesSlide1.xml");
    match preserve_pptx(
        &broken,
        &source_of(&broken),
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_target_invalid");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a dangling notes target must refuse: {other:?}"),
    }
}

#[test]
fn a_broken_notes_backlink_is_refused_without_creating_a_page() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[Some("Talk about rice")],
    );
    let broken = rewrite_part(
        &original,
        "ppt/notesSlides/_rels/notesSlide1.xml.rels",
        |rels| rels.replace("slides/slide1.xml", "slides/slide2.xml"),
    );
    match preserve_pptx(
        &broken,
        &source_of(&broken),
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_target_invalid");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a notes page with a broken backlink must refuse: {other:?}"),
    }
    assert!(
        !has_part(&broken, "ppt/notesSlides/notesSlide2.xml"),
        "refusal must not create a guessed replacement notes part"
    );
    assert!(has_part(&broken, "ppt/notesSlides/notesSlide1.xml"));
}

#[test]
fn a_shared_notes_target_is_refused() {
    let original = full_deck(
        &[
            &text_box(10, 20, 400, 100, &["One"], true),
            &text_box(10, 20, 400, 100, &["Two"], true),
        ],
        &[Some("Shared note"), None],
    );
    // Give slide2 a relationship to slide1's notes page: two slides then share
    // one notes target, which must refuse instead of guessing an owner.
    let second_rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/></Relationships>";
    let shared = add_part(&original, "ppt/slides/_rels/slide2.xml.rels", second_rels);
    match preserve_pptx(
        &shared,
        &source_of(&shared),
        &[
            model_with(
                vec![shape(&["One"], (10.0, 20.0, 400.0, 100.0))],
                &["Shared note edited"],
            ),
            model_with(vec![shape(&["Two"], (10.0, 20.0, 400.0, 100.0))], &[]),
        ],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "notes_target_invalid");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a shared notes target must refuse: {other:?}"),
    }
}
