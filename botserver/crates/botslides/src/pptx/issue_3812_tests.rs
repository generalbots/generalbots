//! #3812 — a thin themed divider keeps its authored extent, rotation, preset,
//! theme colour and transparency through import.
//!
//! The bug was four overrides in one place: `rotation: 0.0`, a forced
//! `rectangle`, a gray fill and no alpha. The extent regression already lives in
//! `import_tests.rs`; this file pins the remaining three, including the theme
//! part resolution that makes `a:schemeClr` a real colour.
//!
//! The theme is read from the real `Rice_and_Beans_Nutrition.pptx` fixture, so
//! the expected values are the deck's own: accent1 is `#4F81BD` there. Rotation
//! and alpha do not occur in that deck, so a fixture package built from its
//! theme carries them explicitly.

use std::io::{Cursor, Read};

use zip::ZipArchive;

use super::source::SourceTexts;
use super::test_support::{full_deck, package, part, slide_xml};
use super::{export_to_pptx, load_pptx};
use crate::ooxml::plan::EMU_PER_PX;
use crate::ooxml::load_pptx_preserving;
use crate::types::SlideElement;

/// 4.8 CSS px at 9 525 EMU per CSS px, the divider height from the issue.
const DIVIDER_CY_EMU: i64 = 45_720;
/// Half an editor pixel, the same tolerance `GeometryPx::differs_from` uses.
const TOLERANCE_PX: f64 = 0.5;

fn fixture_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx",
    )
}

fn fixture() -> Option<Vec<u8>> {
    std::fs::read(fixture_path()).ok()
}

/// The deck's own colour scheme, copied out of the real fixture.
fn fixture_theme() -> Option<String> {
    let bytes = fixture()?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut file = archive.by_name("ppt/theme/theme1.xml").ok()?;
    let mut xml = String::new();
    file.read_to_string(&mut xml).ok()?;
    Some(xml)
}

/// One-slide package with the supplied theme part.
fn deck_with_theme(theme: &str, body: &str) -> Vec<u8> {
    let presentation = "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/></p:presentation>";
    let relationships = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>\
         <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/></Relationships>";
    let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\
         <Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\
         <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>";
    package(&[
        ("[Content_Types].xml".to_string(), types.to_string()),
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            relationships.to_string(),
        ),
        ("ppt/theme/theme1.xml".to_string(), theme.to_string()),
        ("ppt/slides/slide1.xml".to_string(), slide_xml(body)),
    ])
}

/// A 4.8 px accent rule: rotated 90°, rounded, theme accent1 at 50 % alpha.
fn themed_accent() -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Accent\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm rot=\"5400000\"><a:off x=\"952500\" y=\"1905000\"/>\
         <a:ext cx=\"4572000\" cy=\"{DIVIDER_CY_EMU}\"/></a:xfrm>\
         <a:prstGeom prst=\"roundRect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:schemeClr val=\"accent1\"><a:alpha val=\"50000\"/></a:schemeClr></a:solidFill>\
         </p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>"
    )
}

#[test]
fn a_themed_divider_keeps_rotation_preset_colour_and_alpha() {
    let Some(theme) = fixture_theme() else {
        return;
    };
    let deck = deck_with_theme(&theme, &themed_accent());
    let imported = load_pptx(&deck).expect("import must parse");
    let element = imported.slides[0]
        .elements
        .first()
        .expect("the slide holds its accent");

    assert_eq!(element.element_type, "shape");
    assert_eq!(
        element.content.shape_type.as_deref(),
        Some("rounded"),
        "roundRect must not be flattened to a rectangle"
    );
    let expected_px = DIVIDER_CY_EMU as f64 / EMU_PER_PX;
    assert!(
        (element.height - expected_px).abs() <= TOLERANCE_PX,
        "the 4.8 px accent must keep its extent, got {} px (expected {expected_px} px)",
        element.height
    );
    assert!(
        element.height < 20.0,
        "the accent must stay thin, got {} px",
        element.height
    );
    assert!(
        (element.rotation - 90.0).abs() < 0.001,
        "the authored 5 400 000 must be 90 degrees, got {}",
        element.rotation
    );
    assert_eq!(
        element.style.fill.as_deref(),
        Some("#4f81bd"),
        "a:schemeClr accent1 must resolve through the deck theme"
    );
    assert_eq!(
        element.style.opacity,
        Some(0.5),
        "a:alpha val=50000 must be 50 % opacity"
    );

    let exported = export_to_pptx(&imported).expect("export must build a package");
    let slide = part(&exported, "ppt/slides/slide1.xml");
    assert!(
        slide.contains(format!("cy=\"{DIVIDER_CY_EMU}\"").as_str()),
        "the rebuilt rule must keep its authored height, got: {slide}"
    );
    assert!(
        slide.contains("rot=\"5400000\""),
        "the rebuilt rule must keep its rotation, got: {slide}"
    );
    assert!(
        slide.contains("prst=\"roundRect\""),
        "the rebuilt rule must keep its preset, got: {slide}"
    );
    assert!(
        slide.contains("<a:srgbClr val=\"4f81bd\">"),
        "the rebuilt rule must keep the resolved theme colour, got: {slide}"
    );
    assert!(
        slide.contains("<a:alpha val=\"50000\"/>"),
        "the rebuilt rule must keep its transparency, got: {slide}"
    );
}

#[test]
fn a_themed_style_fill_reference_resolves_to_the_theme_colour() {
    let Some(theme) = fixture_theme() else {
        return;
    };
    let body = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Themed\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"952500\" y=\"1905000\"/><a:ext cx=\"4572000\" cy=\"457200\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:style><a:lnRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:lnRef>\
         <a:fillRef idx=\"3\"><a:schemeClr val=\"accent2\"/></a:fillRef>\
         <a:effectRef idx=\"2\"><a:schemeClr val=\"accent1\"/></a:effectRef></p:style>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>";
    let deck = deck_with_theme(&theme, body);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = &imported.slides[0].elements[0];
    assert_eq!(
        element.style.fill.as_deref(),
        Some("#c0504d"),
        "p:style/a:fillRef accent2 must resolve, not the gray fallback"
    );
}

#[test]
fn a_negative_authored_rotation_is_imported_and_exported() {
    let body = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Tilted\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm rot=\"-2700000\"><a:off x=\"952500\" y=\"1905000\"/>\
         <a:ext cx=\"4572000\" cy=\"457200\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"C75B2A\"/></a:solidFill></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>";
    let deck = full_deck(&[body], &[None]);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = &imported.slides[0].elements[0];
    assert!(
        (element.rotation + 45.0).abs() < 0.001,
        "a negative rotation must stay -45 degrees, got {}",
        element.rotation
    );
    let exported = export_to_pptx(&imported).expect("export must build a package");
    let slide = part(&exported, "ppt/slides/slide1.xml");
    assert!(
        slide.contains("rot=\"-2700000\""),
        "the rebuilt shape must keep its negative rotation, got: {slide}"
    );
}

#[test]
fn an_authored_no_fill_is_not_replaced_with_gray_or_the_line_colour() {
    let body = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Hollow\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"952500\" y=\"1905000\"/><a:ext cx=\"4572000\" cy=\"457200\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/>\
         <a:ln><a:solidFill><a:srgbClr val=\"C75B2A\"/></a:solidFill></a:ln></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>";
    let deck = full_deck(&[body], &[None]);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = &imported.slides[0].elements[0];
    assert_eq!(
        element.style.fill, None,
        "an authored a:noFill must stay unfilled"
    );
    assert_eq!(
        element.style.opacity, None,
        "the line colour must not become a fill alpha"
    );
}

#[test]
fn real_deck_accent_rules_stay_thin_and_rounded() {
    let Some(bytes) = fixture() else {
        return;
    };
    let imported = load_pptx(&bytes).expect("import must parse the fixture");
    let divider_width = 566_928.0 / EMU_PER_PX;
    let mut found = false;
    for slide in &imported.slides {
        let thin: Vec<&SlideElement> = slide
            .elements
            .iter()
            .filter(|element| {
                element.element_type == "shape"
                    && (element.height - DIVIDER_CY_EMU as f64 / EMU_PER_PX).abs() <= TOLERANCE_PX
                    && (element.width - divider_width).abs() <= TOLERANCE_PX
            })
            .collect();
        if thin.len() != 4 {
            continue;
        }
        found = true;
        let mut orange = 0;
        let mut green = 0;
        for element in thin {
            assert!(
                element.height < 20.0,
                "the 4.8 px accent must not be floored to 20 px, got {} px",
                element.height
            );
            match element.style.fill.as_deref() {
                Some("#c75b2a") => orange += 1,
                Some("#2e6b4f") => green += 1,
                other => panic!("unexpected authored accent colour: {other:?}"),
            }
        }
        assert_eq!(
            (orange, green),
            (2, 2),
            "both authored accent colours must survive import"
        );
        assert!(
            slide
                .elements
                .iter()
                .any(|element| element.content.shape_type.as_deref() == Some("rounded")),
            "the deck's Rounded Rectangles must import as rounded, not rectangle"
        );
    }
    assert!(
        found,
        "the deck must keep one slide with four 4.8 px accent rules"
    );

    // Untouched: the preserve path must still hand the package back.
    let parsed = load_pptx_preserving(&bytes).expect("preserve scan");
    let source = SourceTexts::of(&parsed);
    let model = super::model_slides(&imported);
    match super::preserve_pptx(&bytes, &source, &model).expect("preserve") {
        super::PreservedPptx::Unchanged(saved, report) => {
            assert_eq!(saved, bytes, "an untouched fixture keeps its bytes");
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("an untouched fixture must not be rewritten: {other:?}"),
    }
}
