//! #3812 — a thin divider keeps the extent the deck author set. Import used to
//! floor every non-text frame to 20×20 px, so the 4.8 px accent rules of the
//! nutrition deck became 20 px blocks and every hairline rule grew into a bar.
//!
//! The fixtures state their height in the deck's own unit: 9 525 EMU per CSS
//! pixel is what the issue reports. The model converts the same EMU at 12 700
//! EMU per editor pixel, so the assertion compares the imported extent against
//! `source_emu / 12 700` within half an editor pixel.

use super::test_support::{full_deck, package, part, text_box};
use super::{
    export_to_pptx, load_pptx, model_slides, preserve_pptx, read_pptx_slide_size, PreservedPptx,
    SourceTexts,
};
use crate::types::SlideSize;
use crate::ooxml::plan::{EMU_PER_PX, MIN_EXTENT_PX};
use crate::ooxml::load_pptx_preserving;

/// 914 400 EMU per inch / 96 CSS px — the scale the issue measures at.
const EMU_PER_CSS_PX: f64 = 9_525.0;
/// The import compared against the source: half an editor pixel (the same
/// tolerance `GeometryPx::differs_from` uses).
const TOLERANCE_PX: f64 = 0.5;
/// Width of every fixture rule, 360 editor px.
const RULE_WIDTH_EMU: i64 = 4_572_000;

/// One flat rule — a rectangle with no text, which is what the accent bars of
/// the report are. A zero `cy` is authored by decks that draw a line with a
/// filled frame instead of a connector.
fn rule(cy_emu: i64) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Divider\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"952500\" y=\"1905000\"/><a:ext cx=\"{RULE_WIDTH_EMU}\" cy=\"{cy_emu}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"cccccc\"/></a:solidFill></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>"
    )
}

fn emu_of(css_px: f64) -> i64 {
    (css_px * EMU_PER_CSS_PX).round() as i64
}

#[test]
fn thin_rules_keep_their_authored_emu() {
    let cases = [
        ("4.8px accent", 4.8_f64),
        ("1px rule", 1.0),
        ("0px rule", 0.0),
    ];
    let bodies: Vec<String> = cases.iter().map(|(_, px)| rule(emu_of(*px))).collect();
    let body_refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
    let deck = full_deck(&body_refs, &[None, None, None]);

    let imported = load_pptx(&deck).expect("import must parse");
    assert_eq!(imported.slides.len(), 3, "one rule per slide");

    for ((label, css_px), slide) in cases.iter().zip(imported.slides.iter()) {
        let element = slide.elements.first().expect("each slide holds its rule");
        assert_eq!(element.element_type, "shape");

        let source_emu = emu_of(*css_px);
        let expected_px = source_emu as f64 / EMU_PER_PX;
        assert!(
            (element.height - expected_px).abs() <= TOLERANCE_PX,
            "the {label} ({css_px} px = {source_emu} EMU) must keep its extent: \
             imported {} px, expected {expected_px} px",
            element.height
        );
        assert!(
            (element.height * EMU_PER_PX - source_emu as f64).abs()
                <= TOLERANCE_PX * EMU_PER_PX,
            "the {label} must preserve its source EMU within half an editor pixel"
        );
        assert!(
            element.height < 20.0,
            "the {label} must not be floored to the old 20 px minimum, got {} px",
            element.height
        );
        assert!(
            (element.width - RULE_WIDTH_EMU as f64 / EMU_PER_PX).abs() <= TOLERANCE_PX,
            "the width must stay the authored width, got {} px",
            element.width
        );
    }
}

#[test]
fn a_zero_height_rule_still_exports_a_paintable_line() {
    let deck = full_deck(&[rule(0).as_str()], &[None]);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = imported.slides[0]
        .elements
        .first()
        .expect("the slide holds its rule");
    assert!(
        element.height > 0.0,
        "a zero-area rule must stay paintable as a line"
    );
    assert!(
        element.height <= MIN_EXTENT_PX,
        "the lift is the hairline minimum, got {} px",
        element.height
    );

    let exported = export_to_pptx(&imported).expect("export must build a package");
    let slide = part(&exported, "ppt/slides/slide1.xml");
    let cy = (MIN_EXTENT_PX * EMU_PER_PX).round() as i64;
    let needle = format!("cy=\"{cy}\"");
    assert!(
        slide.contains(needle.as_str()),
        "the exported zero-area rule must carry a nonzero extent, got: {slide}"
    );
}

/// The preserve path projects the same rectangle the importer reports, so an
/// untouched deck with a thin (or zero-height) rule must never be seen as
/// resized and rewritten.
#[test]
fn an_untouched_thin_rule_saves_without_a_rebuild() {
    let body = format!("{}{}", rule(emu_of(4.8)), rule(0));
    let original = full_deck(&[body.as_str()], &[None]);
    let parsed = load_pptx_preserving(&original).expect("fixture must parse");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&original).expect("import must parse");
    let model = model_slides(&imported);
    assert_eq!(model[0].shapes.len(), 2, "both rules reach the model");

    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original, "an untouched rule keeps its bytes");
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("an untouched thin rule must not be rewritten: {other:?}"),
    }
}

/// #3812 — a 4.8 px accent with a brand color: import keeps the authored
/// extent, its inset and its fill, and a rebuild writes the color back instead
/// of the old gray override. This is the divider regression as reported.
#[test]
fn a_thin_colored_divider_round_trips_extent_and_fill() {
    let height = emu_of(4.8);
    let body = rule(height).replace("cccccc", "4F81BD");
    let deck = full_deck(&[body.as_str()], &[None]);

    let imported = load_pptx(&deck).expect("import must parse");
    let element = imported.slides[0]
        .elements
        .first()
        .expect("the slide holds its rule");
    assert_eq!(element.element_type, "shape");
    assert_eq!(
        element.style.fill.as_deref(),
        Some("#4f81bd"),
        "the authored fill must survive import, never become the gray override"
    );
    let expected_px = height as f64 / EMU_PER_PX;
    assert!(
        (element.height - expected_px).abs() <= TOLERANCE_PX,
        "the 4.8 px accent must keep its extent, got {} px (expected {expected_px} px)",
        element.height
    );
    assert!(
        element.height < 20.0,
        "the accent must not be floored to the old 20 px minimum, got {} px",
        element.height
    );
    assert!(
        (element.y - 1_905_000.0 / EMU_PER_PX).abs() <= TOLERANCE_PX,
        "the authored inset must survive, got y={} px",
        element.y
    );

    let exported = export_to_pptx(&imported).expect("export must build a package");
    let slide = part(&exported, "ppt/slides/slide1.xml");
    assert!(
        slide.contains(format!("cy=\"{height}\"").as_str()),
        "the rebuilt rule must carry the authored height, got: {slide}"
    );
    assert!(
        slide.contains("<a:srgbClr val=\"4f81bd\"/>"),
        "the rebuilt rule must keep its fill color, got: {slide}"
    );
}

#[test]
fn authored_text_frames_keep_their_size_without_inflation() {
    let body = text_box(0, 0, 200, 30, &["A tight frame"], false);
    let deck = full_deck(&[body.as_str()], &[None]);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = imported.slides[0].elements.first().expect("text element");
    assert_eq!(element.element_type, "text");
    assert!(
        (element.height - 30.0).abs() < 0.01,
        "authored 30 px frame must not be inflated to 40 px, got {}",
        element.height
    );
    let source = load_pptx_preserving(&deck).expect("source must parse");
    let model = model_slides(&imported);
    match preserve_pptx(&deck, &SourceTexts::of(&source), &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, deck, "an untouched tight frame keeps its bytes");
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("an untouched tight frame must not be rewritten: {other:?}"),
    }
}

#[test]
fn pptx_slide_size_follows_sld_sz() {
    let wide = full_deck(&[text_box(0, 0, 100, 40, &["A"], false).as_str()], &[None]);
    assert_eq!(
        read_pptx_slide_size(&wide),
        Some((960.0, 540.0)),
        "a wide deck carries its authored 16:9 size"
    );
    let imported = load_pptx(&wide).expect("import must parse");
    assert_eq!(
        imported.slide_size,
        Some(SlideSize::new(960.0, 540.0))
    );
    let four_three = package(&[(
        "ppt/presentation.xml".to_string(),
        "<p:presentation><p:sldSz cx=\"9144000\" cy=\"6858000\"/></p:presentation>".to_string(),
    )]);
    assert_eq!(
        read_pptx_slide_size(&four_three),
        Some((720.0, 540.0)),
        "4:3 keeps its authored page instead of becoming 16:9"
    );
}

#[test]
fn a_model_shape_rotation_is_refused_instead_of_labeled_preserved() {
    let deck = full_deck(&[text_box(0, 0, 100, 40, &["Rotate me"], false).as_str()], &[None]);
    let source = load_pptx_preserving(&deck).expect("source must parse");
    let imported = load_pptx(&deck).expect("import must parse");
    let mut model = model_slides(&imported);
    model[0].shapes[0].rotation = 15.0;
    match preserve_pptx(&deck, &SourceTexts::of(&source), &model).expect("preserve") {
        PreservedPptx::Refused(report) => assert!(
            report.warning_codes().contains("shape_rotation_unsupported"),
            "rotation change must be reported, got {}",
            report.warning_codes()
        ),
        other => panic!("a rotated shape must not be reported preserved: {other:?}"),
    }
}
