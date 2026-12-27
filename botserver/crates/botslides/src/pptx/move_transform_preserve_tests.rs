//! #4698 S03 — a pure geometry move keeps authored rotation/flip attributes
//! and animation target relationships byte-identical in the slide part.

use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    full_deck, part, raw_entry, rewrite_part, source_of, text_box,
};
use super::load_pptx;
use crate::ooxml::load_pptx_preserving;

const OLD_OFF: &str = "<a:off x=\"127000\" y=\"254000\"/>";
const NEW_OFF: &str = "<a:off x=\"762000\" y=\"381000\"/>";
const XFRM_OPEN: &str = "<a:xfrm rot=\"5400000\" flipH=\"1\" flipV=\"1\">";

fn animated_slide_xml() -> String {
    let shape = format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Animated move shape\"/>\
         <p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr>{XFRM_OPEN}{OLD_OFF}\
         <a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>Moved shape</a:t></a:r></a:p></p:txBody></p:sp>"
    );
    let timing = concat!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\">",
        "<p:childTnLst><p:par><p:cTn id=\"2\" dur=\"500\" fill=\"hold\">",
        "<p:childTnLst><p:animEffect transition=\"in\" filter=\"fade\">",
        "<p:cBhvr><p:cTn id=\"3\" dur=\"500\"/><p:tgtEl>",
        "<p:spTgt spid=\"2\"><p:txEl><p:pRg st=\"0\" end=\"0\"/></p:txEl></p:spTgt>",
        "</p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par>",
        "<p:cond evt=\"onClick\" delay=\"100\"><p:tn val=\"2\"/>",
        "<p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl></p:cond>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst>",
        "<p:bldLst><p:bldP spid=\"2\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing>"
    );
    format!(
        "<p:sld><p:cSld><p:spTree>{shape}</p:spTree></p:cSld>{timing}</p:sld>"
    )
}

fn element(xml: &str, open: &str, close: &str) -> String {
    let start = xml.find(open).unwrap_or_else(|| panic!("missing {open}"));
    let end = xml[start..]
        .find(close)
        .map(|offset| start + offset + close.len())
        .unwrap_or_else(|| panic!("missing {close}"));
    xml[start..end].to_string()
}

#[test]
fn moving_a_rotated_flipped_animated_shape_preserves_every_other_byte() {
    let base = full_deck(
        &[&text_box(10, 20, 400, 100, &["seed"], true)],
        &[None],
    );
    let original = rewrite_part(&base, "ppt/slides/slide1.xml", |_| animated_slide_xml());
    let original_before = original.clone();
    let source = source_of(&original);
    let before_timing = source.slides[0].timing.clone();
    assert_eq!(before_timing.referenced_shape_ids().into_iter().collect::<Vec<_>>(), vec![2]);

    let original_xml = part(&original, "ppt/slides/slide1.xml");
    let timing_xml = element(&original_xml, "<p:timing", "</p:timing>");
    assert!(original_xml.contains(XFRM_OPEN), "{original_xml}");
    assert!(original_xml.contains(OLD_OFF), "{original_xml}");

    let mut model = model_slides(&load_pptx(&original).expect("import animated deck"));
    assert_eq!(model.len(), 1);
    let shape = model[0]
        .shapes
        .iter_mut()
        .find(|shape| shape.paragraphs == vec!["Moved shape".to_string()])
        .expect("moved shape in model");
    assert_eq!(shape.rotation, 90.0);
    shape.rect.x = 60.0;
    shape.rect.y = 30.0;

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.preserved, 1, "the shape text was not edited");
            assert_eq!(report.re_emitted, 0);
            bytes
        }
        other => panic!("a geometry move must patch the slide: {other:?}"),
    };
    assert_eq!(original, original_before, "preserve must not mutate its input");

    let patched_xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(
        patched_xml,
        original_xml.replace(OLD_OFF, NEW_OFF),
        "only the moved offset numbers may change (rotation, flips and timing stay)"
    );
    assert!(patched_xml.contains(XFRM_OPEN), "{patched_xml}");
    assert_eq!(
        element(&patched_xml, "<p:timing", "</p:timing>"),
        timing_xml,
        "animation targets and build list stay byte-identical"
    );
    assert_eq!(
        raw_entry(&patched, "ppt/_rels/presentation.xml.rels"),
        raw_entry(&original, "ppt/_rels/presentation.xml.rels"),
        "the presentation relationships stay byte-identical"
    );

    let reopened = load_pptx_preserving(&patched).expect("reopen preserving");
    assert_eq!(reopened.slides[0].timing, before_timing);
    assert_eq!(
        reopened.slides[0].timing.referenced_shape_ids().into_iter().collect::<Vec<_>>(),
        vec![2],
        "the animation still points at the moved shape id"
    );
    assert!(reopened.slides[0].shapes[0]
        .geometry
        .as_ref()
        .is_some_and(|geometry| geometry.emu == (762_000, 381_000, 5_080_000, 1_270_000)));

    let editor = load_pptx(&patched).expect("reopen editor model");
    let moved = editor.slides[0]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Moved shape"))
        .expect("moved shape after reopen");
    assert_eq!((moved.x, moved.y, moved.width, moved.height), (60.0, 30.0, 400.0, 100.0));
    assert_eq!(moved.rotation, 90.0);
}

#[test]
fn moving_a_scaled_group_patches_only_parent_offset_and_keeps_children() {
    let alpha = text_box(20, 30, 30, 10, &["Alpha"], true).replace(
        "<p:sp><p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"11\" name=\"Alpha\"/>",
    );
    let beta = text_box(50, 40, 20, 10, &["Beta"], true).replace(
        "<p:sp><p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"12\" name=\"Beta\"/>",
    );
    let connector = "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"13\" name=\"Connector\"/>\
        <p:cNvCxnSpPr><a:stCxn id=\"11\" idx=\"0\"/><a:endCxn id=\"12\" idx=\"0\"/></p:cNvCxnSpPr>\
        <p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x=\"381000\" y=\"444500\"/>\
        <a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm></p:spPr></p:cxnSp>";
    let group = format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"10\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"254000\" y=\"127000\"/><a:ext cx=\"2540000\" cy=\"1524000\"/>\
         <a:chOff x=\"127000\" y=\"254000\"/><a:chExt cx=\"1270000\" cy=\"762000\"/></a:xfrm></p:grpSpPr>\
         {alpha}{beta}{connector}</p:grpSp>"
    );
    let base = full_deck(&[&text_box(0, 0, 10, 10, &["Seed"], true)], &[None]);
    let timing = "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>\
        <p:animEffect transition=\"in\" filter=\"fade\"><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/>\
        <p:tgtEl><p:spTgt spid=\"11\"/></p:tgtEl></p:cBhvr></p:animEffect>\
        </p:childTnLst></p:cTn></p:par></p:tnLst>\
        <p:bldLst><p:bldP spid=\"11\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing>";
    let original = rewrite_part(&base, "ppt/slides/slide1.xml", |_| {
        format!("<p:sld><p:cSld><p:spTree>{group}</p:spTree></p:cSld>{timing}</p:sld>")
    });
    let original_xml = part(&original, "ppt/slides/slide1.xml");
    let mut model = model_slides(&load_pptx(&original).expect("import grouped deck"));
    for shape in &mut model[0].shapes {
        if shape.paragraphs == vec!["Alpha".to_string()] || shape.paragraphs == vec!["Beta".to_string()] {
            shape.rect.x += 12.0;
            shape.rect.y -= 4.0;
        }
    }
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("a scaled group move must patch: {other:?}"),
    };
    let patched_xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(
        patched_xml,
        original_xml.replace(
            "<a:off x=\"254000\" y=\"127000\"/>",
            "<a:off x=\"406400\" y=\"76200\"/>"
        ),
        "only parent a:off moves; child coordinates and timing stay byte-identical"
    );
    let reopened = load_pptx_preserving(&patched).expect("reopen preserving");
    assert_eq!(reopened.slides[0].timing.referenced_shape_ids().into_iter().collect::<Vec<_>>(), vec![11]);
    let editor = load_pptx(&patched).expect("reopen editor");
    let alpha = editor.slides[0]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Alpha"))
        .expect("alpha");
    let beta = editor.slides[0]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Beta"))
        .expect("beta");
    assert!((alpha.x + alpha.width / 2.0 - 82.0).abs() < 1e-4);
    assert!((alpha.y + alpha.height / 2.0 - 36.0).abs() < 1e-4);
    assert!((beta.x + beta.width / 2.0 - 132.0).abs() < 1e-4);
    assert!((beta.y + beta.height / 2.0 - 56.0).abs() < 1e-4);
}
