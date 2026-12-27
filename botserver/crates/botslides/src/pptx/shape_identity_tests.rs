//! S01 #4695 — persisted drawing-object identity guards across planner, index
//! and patch paths. Duplicate or malformed `p:cNvPr/@id` values must refuse
//! shape/structural addressing instead of falling back to sibling position.

use super::planning::plan_slide;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{add_part, full_deck, model, part, shape, source_of, text_box};
use crate::ooxml::{
    update_pptx_parts_and_structure, ParagraphOp, ShapePatch, SlidePatch,
};
use crate::types::PptxPatchReport;

const SLIDE1: &str = "ppt/slides/slide1.xml";

fn body_shape(id: &str) -> String {
    text_box(10, 20, 400, 100, &["Original"], true).replace(
        "<p:sp><p:nvSpPr>",
        &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Box\"/>"),
    )
}

fn picture(id: &str) -> String {
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
         <p:blipFill><a:blip r:embed=\"rIdImg\"/></p:blipFill>\
         <p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr></p:pic>"
    )
}

fn group(id: &str) -> String {
    format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"{id}\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:grpSpPr></p:grpSp>"
    )
}

fn chart(id: &str) -> String {
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Chart\"/>\
         <p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>\
         <p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></p:xfrm>\
         <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
         <c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

fn connector(id: &str) -> String {
    format!(
        "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"Connector\"/>\
         <p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr></p:cxnSp>"
    )
}

fn chart_deck(body: &str) -> Vec<u8> {
    let base = full_deck(&[body], &[None]);
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rIdChart\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart1.xml\"/>\
        </Relationships>";
    let base = add_part(&base, "ppt/slides/_rels/slide1.xml.rels", rels);
    let chart_xml = "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
        <c:chart><c:plotArea><c:barChart><c:ser><c:tx><c:v>Sales</c:v></c:tx>\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val>\
        </c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>";
    add_part(&base, "ppt/charts/chart1.xml", chart_xml)
}

fn edit_model(pictures: usize, charts: usize) -> super::model::ModelSlide {
    let mut slide = model(vec![shape(
        &["Edited"],
        (10.0, 20.0, 400.0, 100.0),
    )]);
    slide.pictures = pictures;
    slide.charts = charts;
    slide
}

fn rewrite_patch(shape_id: Option<u32>) -> SlidePatch {
    SlidePatch {
        part: SLIDE1.to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                run: None,
                text: "Edited".to_string(),
            }],
            geometry: None,
            format: None,
            fill: None,
        }],
        tables: Vec::new(),
    }
}

#[test]
fn preserve_refuses_duplicate_ids_across_picture_group_chart_and_connector() {
    let cases = [
        ("picture", picture("7"), 1, 0),
        ("group", group("7"), 0, 0),
        ("chart", chart("7"), 0, 1),
        ("connector", connector("7"), 0, 0),
    ];
    for (label, extra, pictures, charts) in cases {
        let body = format!("{}{}", body_shape("7"), extra);
        let original = if label == "chart" {
            chart_deck(&body)
        } else {
            full_deck(&[&body], &[None])
        };
        match preserve_pptx(
            &original,
            &source_of(&original),
            &[edit_model(pictures, charts)],
        )
        .expect("preserve")
        {
            PreservedPptx::Refused(report) => {
                assert_eq!(
                    report.warning_codes(),
                    "shape_identity_ambiguous",
                    "{label}"
                );
                assert_eq!(report.slides_patched, 0, "{label}");
            }
            other => panic!("{label}: duplicate persisted id must refuse: {other:?}"),
        }
    }
}

#[test]
fn preserve_refuses_malformed_ids_instead_of_falling_back_positionally() {
    for bad in ["bad", "", "-1", "4294967296"] {
        let body = body_shape(bad);
        let original = full_deck(&[&body], &[None]);
        match preserve_pptx(
            &original,
            &source_of(&original),
            &[edit_model(0, 0)],
        )
        .expect("preserve")
        {
            PreservedPptx::Refused(report) => {
                assert_eq!(
                    report.warning_codes(),
                    "shape_identity_ambiguous",
                    "{bad:?}"
                );
            }
            other => panic!("malformed id {bad:?} must refuse: {other:?}"),
        }
    }
    let body = format!("{}{}", body_shape("7"), picture("not-a-number"));
    let original = full_deck(&[&body], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[edit_model(1, 0)],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_identity_ambiguous");
        }
        other => panic!("malformed picture id must refuse: {other:?}"),
    }
}

#[test]
fn planner_refuses_duplicate_drawing_identity_directly() {
    let body = format!("{}{}", body_shape("7"), picture("7"));
    let original = full_deck(&[&body], &[None]);
    let parsed = crate::ooxml::load_pptx_preserving(&original).expect("load source");
    let source = crate::pptx::SourceTexts::of(&parsed);
    let mut report = PptxPatchReport::new();
    let planned = plan_slide(0, &source.slides[0], &edit_model(1, 0), &mut report);
    assert!(planned.is_none(), "planner must not address an ambiguous id");
    assert_eq!(report.warning_codes(), "shape_identity_ambiguous");
}

#[test]
fn patch_refuses_duplicate_and_malformed_ids_for_positional_or_id_addressing() {
    for extra in [picture("7"), group("7"), chart("7"), connector("7")] {
        let body = format!("{}{}", body_shape("7"), extra);
        let original = full_deck(&[&body], &[None]);
        for shape_id in [Some(7), None] {
            let error = match update_pptx_parts_and_structure(
                &original,
                &[rewrite_patch(shape_id)],
                &[],
            ) {
                Ok(_) => panic!("duplicate id must refuse patch"),
                Err(error) => error,
            };
            assert!(
                error.contains("duplicate p:cNvPr/@id 7")
                    && error.contains("ambiguous because it appears more than once"),
                "{shape_id:?}: {error}"
            );
        }
    }
    let malformed_bodies = [
        body_shape("bad"),
        format!("{}{}", body_shape("7"), picture("bad")),
    ];
    for body in malformed_bodies {
        let original = full_deck(&[&body], &[None]);
        let error = match update_pptx_parts_and_structure(
            &original,
            &[rewrite_patch(None)],
            &[],
        ) {
            Ok(_) => panic!("malformed id must refuse patch"),
            Err(error) => error,
        };
        assert!(
            error.contains("malformed p:cNvPr/@id"),
            "malformed persisted id must fail closed: {error}"
        );
    }
}

#[test]
fn unique_ids_across_drawing_objects_still_allow_patch() {
    let body = format!(
        "{}{}{}{}{}",
        body_shape("7"),
        picture("8"),
        group("9"),
        chart("10"),
        connector("11")
    );
    let original = full_deck(&[&body], &[None]);
    let patched = update_pptx_parts_and_structure(
        &original,
        &[rewrite_patch(Some(7))],
        &[],
    )
    .expect("unique persisted ids must patch");
    let xml = part(&patched.bytes, SLIDE1);
    assert!(xml.contains("Edited"), "{xml}");
}
