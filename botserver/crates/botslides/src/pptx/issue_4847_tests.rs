//! #4847 — whole-group translation preserves child positions, connector
//! endpoints and timing targets, and shares one checked transform with WASM.

use botooxml::slide_group::{
    project_group_child_bounds, translate_slide_group, GroupBoxEmu, SlideEndpoint,
    SlideGroupChild, SlideGroupConnectorLink, SlideGroupMoveInput,
};
use botooxml::slide_group_codec::{
    encode_slide_group_output, encode_slide_group_request, translate_slide_group_text,
};
use botooxml::units::Unit;

use super::load_pptx;
use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, part, rewrite_part, source_of};
use crate::ooxml::load_pptx_preserving;

const SLIDE1: &str = "ppt/slides/slide1.xml";
const PX: i64 = 12_700;

fn element(xml: &str, open: &str, close: &str) -> String {
    let start = xml.find(open).unwrap_or_else(|| panic!("missing {open}"));
    let end = xml[start..]
        .find(close)
        .map(|offset| start + offset + close.len())
        .unwrap_or_else(|| panic!("missing {close}"));
    xml[start..end].to_string()
}

fn group_shape_xml(id: u32, name: &str, x: i64, y: i64, w: i64, h: i64, text: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>",
        x * PX,
        y * PX,
        w * PX,
        h * PX
    )
}

fn connector_xml(id: u32, start: u32, end: u32) -> String {
    format!(
        "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"Connector {id}\"/>\
         <p:cNvCxnSpPr><a:stCxn id=\"{start}\" idx=\"0\"/><a:endCxn id=\"{end}\" idx=\"0\"/></p:cNvCxnSpPr>\
         <p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/>\
         <a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr></p:cxnSp>",
        30 * PX,
        35 * PX,
        20 * PX,
        10 * PX
    )
}

fn group_xml(extra_connector: bool) -> String {
    let alpha = group_shape_xml(11, "Alpha", 20, 30, 30, 10, "Alpha");
    let beta = group_shape_xml(12, "Beta", 50, 40, 20, 10, "Beta");
    let connector = connector_xml(13, 11, 12);
    let external = if extra_connector {
        connector_xml(14, 11, 20)
    } else {
        String::new()
    };
    format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"10\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>\
         <a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></p:grpSpPr>\
         {alpha}{beta}{connector}</p:grpSp>{external}{}",
        20 * PX,
        10 * PX,
        200 * PX,
        120 * PX,
        10 * PX,
        20 * PX,
        100 * PX,
        60 * PX,
        group_shape_xml(20, "Control", 300, 20, 100, 40, "Control")
    )
}

fn slide_xml(extra_connector: bool) -> String {
    let timing = concat!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>",
        "<p:animEffect transition=\"in\" filter=\"fade\"><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/>",
        "<p:tgtEl><p:spTgt spid=\"11\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst>",
        "<p:bldLst><p:bldP spid=\"11\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing>"
    );
    format!(
        "<p:sld><p:cSld><p:spTree>{}</p:spTree></p:cSld>{timing}</p:sld>",
        group_xml(extra_connector)
    )
}

fn fixture_deck(extra_connector: bool) -> Vec<u8> {
    let base = full_deck(&[&group_shape_xml(99, "Seed", 0, 0, 10, 10, "Seed")], &[None]);
    rewrite_part(&base, SLIDE1, |_| slide_xml(extra_connector))
}

fn move_group_model(original: &[u8], dx: f64, dy: f64) -> Vec<super::ModelSlide> {
    let mut model = model_slides(&load_pptx(original).expect("import grouped deck"));
    for shape in &mut model[0].shapes {
        if shape.paragraphs == vec!["Alpha".to_string()] || shape.paragraphs == vec!["Beta".to_string()] {
            shape.rect.x += dx;
            shape.rect.y += dy;
        }
    }
    model
}

fn group_emu_input() -> SlideGroupMoveInput {
    SlideGroupMoveInput {
        group_id: 10,
        source_revision: 7,
        group_present: true,
        group_duplicate: false,
        group_top_level: true,
        group_nested: false,
        group_rotated: false,
        group_flipped: false,
        parent_origin_emu: (20 * PX, 10 * PX),
        parent_extent_emu: (200 * PX, 120 * PX),
        child_origin_emu: (10 * PX, 20 * PX),
        child_extent_emu: (100 * PX, 60 * PX),
        delta: (12.0, -4.0),
        delta_unit: Unit::Point,
        children: vec![
            SlideGroupChild {
                id: 11,
                local_bounds_emu: GroupBoxEmu {
                    x: 20 * PX,
                    y: 30 * PX,
                    width: 30 * PX,
                    height: 10 * PX,
                },
            },
            SlideGroupChild {
                id: 12,
                local_bounds_emu: GroupBoxEmu {
                    x: 50 * PX,
                    y: 40 * PX,
                    width: 20 * PX,
                    height: 10 * PX,
                },
            },
        ],
        connectors: vec![
            SlideGroupConnectorLink {
                connector_id: 13,
                endpoint: SlideEndpoint::Start,
                target_id: 11,
                connector_in_group: true,
                target_in_group: true,
            },
            SlideGroupConnectorLink {
                connector_id: 13,
                endpoint: SlideEndpoint::End,
                target_id: 12,
                connector_in_group: true,
                target_in_group: true,
            },
        ],
    }
}

#[test]
fn group_translation_moves_only_parent_offset_and_preserves_children_and_timing() {
    let original = fixture_deck(false);
    let original_before = original.clone();
    let source = source_of(&original);
    let original_xml = part(&original, SLIDE1);
    let timing_xml = element(&original_xml, "<p:timing", "</p:timing>");
    let before_imported = load_pptx(&original).expect("import fixture");
    let before_centers: Vec<(f64, f64)> = before_imported.slides[0]
        .elements
        .iter()
        .filter(|element| element.content.text.as_deref() == Some("Alpha")
            || element.content.text.as_deref() == Some("Beta"))
        .map(|element| (element.x + element.width / 2.0, element.y + element.height / 2.0))
        .collect();
    let model = move_group_model(&original, 12.0, -4.0);

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("group translation must patch: {other:?}"),
    };
    assert_eq!(original, original_before, "preserve must not mutate input");

    let patched_xml = part(&patched, SLIDE1);
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:off x=\"254000\" y=\"127000\"/>",
            "<a:off x=\"406400\" y=\"76200\"/>"
        ),
        "only the parent group offset may change"
    );
    assert!(patched_xml.contains("<a:chOff x=\"127000\" y=\"254000\"/>"));
    assert!(patched_xml.contains("<a:chExt cx=\"1270000\" cy=\"762000\"/>"));
    assert!(patched_xml.contains("<a:stCxn id=\"11\" idx=\"0\"/>"));
    assert!(patched_xml.contains("<a:endCxn id=\"12\" idx=\"0\"/>"));
    assert_eq!(
        element(&patched_xml, "<p:timing", "</p:timing>"),
        timing_xml,
        "timing targets stay byte-identical"
    );

    let reopened = load_pptx_preserving(&patched).expect("reopen preserving");
    assert_eq!(
        reopened.slides[0].timing.referenced_shape_ids(),
        source.slides[0].timing.referenced_shape_ids()
    );
    assert_eq!(reopened.slides[0].timing.connectors, source.slides[0].timing.connectors);
    let edits = model_slides(&load_pptx(&patched).expect("reopen editor"));
    let after_centers: Vec<(f64, f64)> = load_pptx(&patched)
        .expect("reopen")
        .slides[0]
        .elements
        .iter()
        .filter(|element| element.content.text.as_deref() == Some("Alpha")
            || element.content.text.as_deref() == Some("Beta"))
        .map(|element| (element.x + element.width / 2.0, element.y + element.height / 2.0))
        .collect();
    assert_eq!(before_centers.len(), 2);
    for (before, after) in before_centers.iter().zip(after_centers.iter()) {
        assert!((after.0 - before.0 - 12.0).abs() < 1e-4, "{before:?} -> {after:?}");
        assert!((after.1 - before.1 + 4.0).abs() < 1e-4, "{before:?} -> {after:?}");
    }
    let control = edits[0]
        .shapes
        .iter()
        .find(|shape| shape.paragraphs == vec!["Control".to_string()])
        .expect("ungrouped control shape");
    assert_eq!((control.rect.x, control.rect.y), (300.0, 20.0));
}

#[test]
fn arbitrary_child_move_and_external_connector_stay_refused() {
    let original = fixture_deck(false);
    let mut model = model_slides(&load_pptx(&original).expect("import"));
    let alpha = model[0]
        .shapes
        .iter_mut()
        .find(|shape| shape.paragraphs == vec!["Alpha".to_string()])
        .expect("alpha");
    alpha.rect.x += 12.0;
    alpha.rect.y -= 4.0;
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "grouped_shape_geometry");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a single child move must be refused: {other:?}"),
    }

    let external = fixture_deck(true);
    let model = move_group_model(&external, 12.0, -4.0);
    match preserve_pptx(&external, &source_of(&external), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "grouped_shape_geometry");
        }
        other => panic!("an external connector must be refused: {other:?}"),
    }
}

#[test]
fn group_overflow_and_duplicate_ids_are_refused() {
    let original = fixture_deck(false);
    let mut overflow = move_group_model(&original, 12.0, -4.0);
    for shape in &mut overflow[0].shapes {
        if shape.paragraphs == vec!["Alpha".to_string()]
            || shape.paragraphs == vec!["Beta".to_string()]
        {
            shape.rect.x = 1.0e30;
            shape.rect.y = 1.0e30;
        }
    }
    match preserve_pptx(&original, &source_of(&original), &overflow).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "geometry_out_of_range");
        }
        other => panic!("overflow must be refused: {other:?}"),
    }
    let mut input = group_emu_input();
    input.delta = (1.0e30, 0.0);
    assert_eq!(translate_slide_group(&input).expect_err("overflow").code(), "overflow");
    input = group_emu_input();
    input.children[1].id = input.children[0].id;
    assert_eq!(translate_slide_group(&input).expect_err("duplicate").code(), "duplicate-id");
    input = group_emu_input();
    input.group_duplicate = true;
    assert_eq!(translate_slide_group(&input).expect_err("duplicate group").code(), "duplicate-id");
    input = group_emu_input();
    input.group_rotated = true;
    assert_eq!(
        translate_slide_group(&input).expect_err("rotated group").code(),
        "rotated-transform-unsupported"
    );
    input = group_emu_input();
    input.group_nested = true;
    assert_eq!(
        translate_slide_group(&input).expect_err("nested group").code(),
        "nested-transform-unsupported"
    );
}

#[test]
fn duplicate_shape_ids_refuse_a_group_move_without_touching_the_package() {
    let duplicate = slide_xml(false).replace("id=\"12\" name=\"Beta\"", "id=\"11\" name=\"Beta\"");
    let original = rewrite_part(&fixture_deck(false), SLIDE1, |_| duplicate);
    let model = move_group_model(&original, 12.0, -4.0);
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_identity_ambiguous");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("duplicate ids must be refused: {other:?}"),
    }
}

#[test]
fn shared_transform_matches_text_protocol_and_projects_children_scaled_once() {
    let input = group_emu_input();
    let output = translate_slide_group(&input).expect("valid group");
    assert_eq!(output.new_parent_off_emu, (406_400, 76_200));
    let zero = {
        let mut zero = input.clone();
        zero.delta = (0.0, 0.0);
        translate_slide_group(&zero).expect("zero delta")
    };
    for (before, after) in zero.projected_children.iter().zip(output.projected_children.iter()) {
        assert!((after.center.x_css_px - before.center.x_css_px - 12.0).abs() < 1e-6);
        assert!((after.center.y_css_px - before.center.y_css_px + 4.0).abs() < 1e-6);
    }
    assert_eq!(output.endpoint_ids, vec![11, 12]);
    let encoded = encode_slide_group_request(&input);
    let text_output = translate_slide_group_text(&encoded);
    assert_eq!(text_output, encode_slide_group_output(&output));
    assert_eq!(translate_slide_group_text(&encoded), text_output);
    assert_eq!(translate_slide_group_text("bad\n"), "refused\tmalformed-encoding\n");
    let mut duplicate = input.clone();
    duplicate.children[0].id = 99;
    duplicate.children[1].id = 99;
    assert_eq!(
        translate_slide_group_text(&encode_slide_group_request(&duplicate)).lines().next(),
        Some("refused\tduplicate-id")
    );
    let bounds = project_group_child_bounds(
        (254_000, 127_000),
        (2_540_000, 1_524_000),
        (127_000, 254_000),
        (1_270_000, 762_000),
        GroupBoxEmu {
            x: 254_000,
            y: 381_000,
            width: 381_000,
            height: 127_000,
        },
    )
    .expect("projection");
    assert_eq!(bounds.0.x_css_px, 70.0);
    assert_eq!(bounds.0.y_css_px, 40.0);
    assert_eq!(translate_slide_group(&input).expect("repeat"), output);
}
