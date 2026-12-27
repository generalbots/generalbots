//! #4194 — shape recolour must reach the preserved PPTX instead of being
//! reported as preserved with byte-identical slide XML, and shapes that cannot
//! receive a fill edit must be refused with a typed warning.

use super::load_pptx;
use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{add_part, full_deck, part, raw_entry, source_of};
use crate::types::PptxPatchWarning;

const SLIDE1: &str = "ppt/slides/slide1.xml";

fn solid_shape(fill: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Box\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"{fill}\"/></a:solidFill>\
         <a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:ln></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>Box label</a:t></a:r></a:p></p:txBody></p:sp>"
    )
}

#[test]
fn shape_recolor_patches_only_the_fill_and_keeps_siblings_and_outline_byte_identical() {
    let original = full_deck(&[&solid_shape("1F4E79")], &[None]);
    let imported = load_pptx(&original).expect("import fill deck");
    let mut model = model_slides(&imported);
    assert_eq!(model[0].shapes[0].fill.as_deref(), Some("1f4e79"));
    assert_eq!(model[0].shapes[0].fill_opacity, None);
    model[0].shapes[0].fill = Some("ff0000".to_string());

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.slides_patched, 1);
            assert_eq!(report.preserved, 1, "unchanged shape text stays preserved");
            bytes
        }
        other => panic!("recolor must patch instead of reporting preserved: {other:?}"),
    };
    let original_xml = part(&original, SLIDE1);
    let patched_xml = part(&patched, SLIDE1);
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:solidFill><a:srgbClr val=\"1F4E79\"/></a:solidFill>",
            "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>"
        ),
        "only the shape fill colour may change; the outline fill and every other byte stay"
    );
    assert!(
        patched_xml.contains("<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:ln>"),
        "the stroke fill must not be mistaken for the shape fill: {patched_xml}"
    );
    let reopened = load_pptx(&patched).expect("reopen recolored deck");
    assert_eq!(
        reopened.slides[0].elements[0].style.fill.as_deref(),
        Some("#ff0000")
    );
}

#[test]
fn clearing_a_shape_fill_writes_no_fill_without_touching_the_outline() {
    let original = full_deck(&[&solid_shape("1F4E79")], &[None]);
    let mut model = model_slides(&load_pptx(&original).expect("import"));
    model[0].shapes[0].fill = None;

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("clearing a fill must patch: {other:?}"),
    };
    let original_xml = part(&original, SLIDE1);
    let patched_xml = part(&patched, SLIDE1);
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:solidFill><a:srgbClr val=\"1F4E79\"/></a:solidFill>",
            "<a:noFill/>"
        )
    );
    let reopened = load_pptx(&patched).expect("reopen cleared fill");
    assert_eq!(reopened.slides[0].elements[0].style.fill, None);
}

#[test]
fn a_theme_referenced_fill_is_overridden_in_sp_pr_before_the_outline() {
    let shape = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Themed\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
        <p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
        <a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:ln></p:spPr>\
        <p:style><a:fillRef idx=\"3\"><a:schemeClr val=\"accent1\"/></a:fillRef></p:style>\
        <p:txBody><a:bodyPr/><a:p><a:r><a:t>Themed label</a:t></a:r></a:p></p:txBody></p:sp>";
    let original = full_deck(&[shape], &[None]);
    let mut model = model_slides(&load_pptx(&original).expect("import themed fill"));
    model[0].shapes[0].fill = Some("ff0000".to_string());

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("overriding a theme fill must patch: {other:?}"),
    };
    let original_xml = part(&original, SLIDE1);
    let patched_xml = part(&patched, SLIDE1);
    let original_insert = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:ln";
    let patched_insert = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
        <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:ln";
    assert_eq!(patched_xml, original_xml.replace(original_insert, patched_insert));
    assert!(
        patched_xml.contains("<p:style><a:fillRef idx=\"3\"><a:schemeClr val=\"accent1\"/></a:fillRef></p:style>"),
        "the p:style reference stays byte-identical: {patched_xml}"
    );
    let reopened = load_pptx(&patched).expect("reopen themed fill");
    assert_eq!(reopened.slides[0].elements[0].style.fill.as_deref(), Some("#ff0000"));
}

#[test]
fn recoloring_keeps_authored_fill_transparency() {
    let shape = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Alpha\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
        <p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
        <a:solidFill><a:srgbClr val=\"1F4E79\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill></p:spPr>\
        <p:txBody><a:bodyPr/><a:p><a:r><a:t>Alpha label</a:t></a:r></a:p></p:txBody></p:sp>";
    let original = full_deck(&[shape], &[None]);
    let mut model = model_slides(&load_pptx(&original).expect("import alpha fill"));
    assert_eq!(model[0].shapes[0].fill_opacity, Some(0.5));
    model[0].shapes[0].fill = Some("ff0000".to_string());

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("recolor with alpha must patch: {other:?}"),
    };
    let original_xml = part(&original, SLIDE1);
    let patched_xml = part(&patched, SLIDE1);
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:solidFill><a:srgbClr val=\"1F4E79\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill>",
            "<a:solidFill><a:srgbClr val=\"FF0000\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill>"
        )
    );
    let reopened = load_pptx(&patched).expect("reopen alpha fill");
    assert_eq!(reopened.slides[0].elements[0].style.fill.as_deref(), Some("#ff0000"));
    assert_eq!(reopened.slides[0].elements[0].style.opacity, Some(0.5));
}

#[test]
fn a_shape_without_writable_properties_refuses_recolor_with_shape_fill_unsupported() {
    let shape = "<p:sp><p:txBody><a:bodyPr/><a:p><a:r><a:t>No props</a:t></a:r></a:p></p:txBody></p:sp>";
    let original = full_deck(&[shape], &[None]);
    let original_before = original.clone();
    let mut model = model_slides(&load_pptx(&original).expect("import shape without spPr"));
    model[0].shapes[0].fill = Some("ff0000".to_string());

    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_fill_unsupported");
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::ShapeFillUnsupported { slide: 0, shape: 0 }]
            );
            assert_eq!(report.slides_patched, 0, "a refused fill writes nothing");
        }
        other => panic!("an unrepresentable fill must refuse, not report preserved: {other:?}"),
    }
    assert_eq!(original, original_before, "the source package stays untouched");
}

#[test]
fn unsupported_objects_and_media_stay_intact_after_an_unrelated_shape_recolor() {
    let picture = concat!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"8\" name=\"Picture\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>",
        "<p:blipFill><a:blip r:embed=\"rIdImg\"/></p:blipFill>",
        "<p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/>",
        "<a:ext cx=\"381000\" cy=\"254000\"/></a:xfrm></p:spPr></p:pic>"
    );
    let body = format!("{}{}", solid_shape("1F4E79"), picture);
    let base = full_deck(&[&body], &[None]);
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rIdImg\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/>\
        </Relationships>";
    let original = add_part(&base, "ppt/slides/_rels/slide1.xml.rels", rels);
    let original = add_part(&original, "ppt/media/image1.png", "not-a-real-png");
    let imported = load_pptx(&original).expect("import picture deck");
    assert!(
        imported.slides[0]
            .elements
            .iter()
            .any(|element| element.element_type == "image"),
        "the fixture must contain an unmodelled picture object"
    );
    let mut model = model_slides(&imported);
    model[0].shapes[0].fill = Some("ff0000".to_string());

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("recolor next to an unsupported object must patch: {other:?}"),
    };
    let original_xml = part(&original, SLIDE1);
    let patched_xml = part(&patched, SLIDE1);
    assert!(patched_xml.contains(picture), "the picture XML must stay intact: {patched_xml}");
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:solidFill><a:srgbClr val=\"1F4E79\"/></a:solidFill>",
            "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>"
        )
    );
    assert_eq!(part(&patched, "ppt/media/image1.png"), "not-a-real-png");
    for protected in ["ppt/media/image1.png", "ppt/slides/_rels/slide1.xml.rels"] {
        assert_eq!(
            raw_entry(&patched, protected),
            raw_entry(&original, protected),
            "{protected} must stay a raw-copied entry"
        );
    }
    let reopened = load_pptx(&patched).expect("reopen deck with picture");
    assert!(reopened.slides[0]
        .elements
        .iter()
        .any(|element| element.element_type == "image"));
}
