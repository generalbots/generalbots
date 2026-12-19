//! #3812 — a thin divider keeps the extent the deck author set. Import used to
//! floor every non-text frame to 20×20 px, so the 4.8 px accent rules of the
//! nutrition deck became 20 px blocks and every hairline rule grew into a bar.
//!
//! The fixtures state their height in the deck's own unit: 9 525 EMU per CSS
//! pixel is what the issue reports. The model converts the same EMU at 12 700
//! EMU per editor pixel, so the assertion compares the imported extent against
//! `source_emu / 12 700` within half an editor pixel.

use super::test_support::{full_deck, package, part, table, text_box};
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

#[test]
fn a_model_picture_rotation_is_refused_instead_of_labeled_preserved() {
    let pic = "<p:pic><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>\
        <p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill></p:pic>";
    let slide = format!("<p:sld><p:cSld><p:spTree>{pic}</p:spTree></p:cSld></p:sld>");
    let presentation =
        "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels =
        "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let slide_rels =
        "<Relationships><Relationship Id=\"rId2\" Type=\"image\" Target=\"../media/image1.png\"/></Relationships>";
    let deck = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            pres_rels.to_string(),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            slide_rels.to_string(),
        ),
        (
            "ppt/media/image1.png".to_string(),
            "not-a-real-png".to_string(),
        ),
    ]);
    let source = load_pptx_preserving(&deck).expect("source must parse");
    let imported = load_pptx(&deck).expect("import must parse");
    let mut model = model_slides(&imported);
    model[0].picture_rotations[0] = 20.0;
    match preserve_pptx(&deck, &SourceTexts::of(&source), &model).expect("preserve") {
        PreservedPptx::Refused(report) => assert!(
            report
                .warning_codes()
                .contains("picture_transform_unsupported"),
            "picture rotation must be refused, got {}",
            report.warning_codes()
        ),
        other => panic!("a rotated picture must not be reported preserved: {other:?}"),
    }
}

#[test]
fn a_model_table_rotation_is_refused_instead_of_labeled_preserved() {
    let deck = full_deck(&[&table(&[&["Name", "Total"], &["Rice", "10"]])], &[None]);
    let source = load_pptx_preserving(&deck).expect("source must parse");
    let imported = load_pptx(&deck).expect("import must parse");
    let mut model = model_slides(&imported);
    model[0].table_rotations[0] = 30.0;
    match preserve_pptx(&deck, &SourceTexts::of(&source), &model).expect("preserve") {
        PreservedPptx::Refused(report) => assert!(
            report.warning_codes().contains("shape_rotation_unsupported"),
            "table rotation must be refused, got {}",
            report.warning_codes()
        ),
        other => panic!("a rotated table must not be reported preserved: {other:?}"),
    }
}

#[test]
fn pptx_tables_and_charts_import_as_selectable_elements() {
    let body = table(&[&["Sales", "4"], &["Region", "Qty"]]);
    let deck = full_deck(&[body.as_str()], &[None]);
    let imported = load_pptx(&deck).expect("import must parse");
    let element = imported.slides[0].elements.first().expect("table element");
    assert_eq!(element.element_type, "table");
    let data = element.content.table_data.as_ref().expect("table_data");
    assert_eq!(data.cells[0][0].content, "Sales");
    assert_eq!(data.cells[0][1].content, "4");

    let chart_frame = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>\
        <a:graphic><a:graphicData uri=\"chart\"><c:chart r:id=\"rId2\"/></a:graphicData></a:graphic></p:graphicFrame>";
    let slide = format!(
        "<p:sld><p:cSld><p:spTree>{chart_frame}</p:spTree></p:cSld></p:sld>"
    );
    let presentation = "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let slide_rels = "<Relationships><Relationship Id=\"rId2\" Type=\"chart\" Target=\"../charts/chart1.xml\"/></Relationships>";
    let chart = "<c:chartSpace><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Quarterly</a:t></a:r></a:p></c:rich></c:tx></c:title>\
        <c:plotArea><c:barChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val>\
        </c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>";
    let package_bytes = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        ("ppt/_rels/presentation.xml.rels".to_string(), pres_rels.to_string()),
        ("ppt/slides/slide1.xml".to_string(), slide),
        ("ppt/slides/_rels/slide1.xml.rels".to_string(), slide_rels.to_string()),
        ("ppt/charts/chart1.xml".to_string(), chart.to_string()),
    ]);
    let imported = load_pptx(&package_bytes).expect("chart package must parse");
    let element = imported.slides[0].elements.first().expect("chart element");
    assert_eq!(element.element_type, "chart");
    let chart = element.content.chart_data.as_ref().expect("chart_data");
    assert_eq!(chart.chart_type, "bar");
    assert_eq!(chart.labels, vec!["Jan".to_string(), "Feb".to_string()]);
    assert_eq!(chart.datasets[0].data, vec![1.0, 4.0]);
    assert_eq!(element.content.text.as_deref(), Some("Quarterly"));
}

#[test]
fn imported_slides_inherit_layout_and_master_background() {
    let body = text_box(0, 0, 200, 40, &["Inherited"], false);
    let slide = format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>");
    let presentation = "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let slide_rels = "<Relationships><Relationship Id=\"rId2\" Type=\"slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/></Relationships>";
    let layout = "<p:sldLayout><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"102030\"/></a:solidFill></p:bgPr></p:bg></p:cSld></p:sldLayout>";
    let bytes = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        ("ppt/_rels/presentation.xml.rels".to_string(), pres_rels.to_string()),
        ("ppt/slides/slide1.xml".to_string(), slide.clone()),
        ("ppt/slides/_rels/slide1.xml.rels".to_string(), slide_rels.to_string()),
        ("ppt/slideLayouts/slideLayout1.xml".to_string(), layout.to_string()),
    ]);
    let imported = load_pptx(&bytes).expect("layout background must parse");
    assert_eq!(
        imported.slides[0].background.color.as_deref(),
        Some("#102030"),
        "a slide without a background inherits its layout background"
    );

    let override_slide = slide.replace(
        "<p:spTree>",
        "<p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></p:bgPr></p:bg><p:spTree>",
    );
    let bytes = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        ("ppt/_rels/presentation.xml.rels".to_string(), pres_rels.to_string()),
        ("ppt/slides/slide1.xml".to_string(), override_slide),
        ("ppt/slides/_rels/slide1.xml.rels".to_string(), slide_rels.to_string()),
        ("ppt/slideLayouts/slideLayout1.xml".to_string(), layout.to_string()),
    ]);
    let imported = load_pptx(&bytes).expect("slide override must parse");
    assert_eq!(
        imported.slides[0].background.color.as_deref(),
        Some("#ffffff"),
        "a slide-level background overrides the layout"
    );
}

#[test]
fn pictures_keep_their_authored_paint_order() {
    let first = text_box(0, 0, 100, 40, &["Before"], false);
    let third = text_box(0, 100, 100, 40, &[], false);
    let pic = "<p:pic><p:spPr><a:xfrm><a:off x=\"0\" y=\"50\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>\
        <p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill></p:pic>";
    let body = format!("{first}{pic}{third}");
    let slide = format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>");
    let presentation = "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let slide_rels = "<Relationships><Relationship Id=\"rId2\" Type=\"image\" Target=\"../media/image1.png\"/></Relationships>";
    let bytes = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        ("ppt/_rels/presentation.xml.rels".to_string(), pres_rels.to_string()),
        ("ppt/slides/slide1.xml".to_string(), slide),
        ("ppt/slides/_rels/slide1.xml.rels".to_string(), slide_rels.to_string()),
        ("ppt/media/image1.png".to_string(), "not-a-real-png".to_string()),
    ]);
    let imported = load_pptx(&bytes).expect("picture package must parse");
    let slides = &imported.slides[0];
    let types: Vec<&str> = slides.elements.iter().map(|e| e.element_type.as_str()).collect();
    assert_eq!(types, vec!["text", "image", "shape"]);
    let z: Vec<i32> = slides.elements.iter().map(|e| e.z_index).collect();
    assert_eq!(z, vec![0, 1, 2]);
}

#[test]
fn fixture_a_keeps_every_picture_and_slide_six_independent_crops() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx");
    let bytes = std::fs::read(&root).expect("fixture A must exist");
    let imported = load_pptx(&bytes).expect("fixture A must parse");
    assert_eq!(imported.slides.len(), 11, "fixture A has 11 slides");

    let pictures: Vec<_> = imported
        .slides
        .iter()
        .flat_map(|slide| slide.elements.iter())
        .filter(|element| element.element_type == "image")
        .collect();
    assert_eq!(pictures.len(), 12, "all 12 imported pictures stay elements");
    assert!(
        pictures.iter().all(|picture| picture
            .content
            .src
            .as_deref()
            .is_some_and(|src| src.starts_with("data:image/"))),
        "every imported picture carries its decoded image source"
    );

    let crops: Vec<_> = imported.slides[5]
        .elements
        .iter()
        .filter(|element| element.element_type == "image")
        .map(|element| {
            element
                .content
                .crop
                .expect("both slide-6 pictures carry an authored crop")
        })
        .collect();
    assert_eq!(crops.len(), 2, "slide 6 has two cropped pictures");
    assert!(
        (crops[0].top - 0.25758).abs() < 1e-9
            && (crops[0].bottom - 0.25758).abs() < 1e-9
            && crops[0].left == 0.0
            && crops[0].right == 0.0,
        "first slide-6 crop is the 25.758% vertical band: {:?}",
        crops[0]
    );
    assert!(
        (crops[1].top - 0.37090).abs() < 1e-9
            && (crops[1].bottom - 0.37090).abs() < 1e-9
            && crops[1].left == 0.0
            && crops[1].right == 0.0,
        "second slide-6 crop stays independent at 37.09%: {:?}",
        crops[1]
    );
    assert_ne!(crops[0], crops[1], "the two crops are not shared");

    // The actual user-facing print HTML and the server PDF must both paint
    // every fixture picture and shape instead of empty boxes (#4193).
    let html = crate::ui::export_to_html(&imported);
    assert_eq!(
        html.matches("<img").count(),
        12,
        "all 12 fixture pictures must become real image tags"
    );
    assert_eq!(
        html.matches("class=\"picture-crop\"").count(),
        11,
        "every non-empty srcRect becomes an independent crop wrapper"
    );
    assert!(
        !html.contains("element-image\"></div>"),
        "no fixture picture may collapse to an empty image div"
    );
    let slide_six_svg = crate::ui::export_to_svg(&imported.slides[5], 960, 540);
    assert_eq!(
        slide_six_svg.matches("<clipPath id=\"picture-crop-").count(),
        2,
        "slide 6 keeps two independent SVG crops"
    );

    let pdf = crate::ui::export_to_pdf(&imported).expect("fixture A must export as PDF");
    let pdf_text = String::from_utf8_lossy(&pdf);
    assert_eq!(
        pdf_text.matches("/MediaBox [0 0 ").count(),
        11,
        "fixture A prints as 11 correctly sized pages"
    );
    assert!(
        pdf_text.matches("/Subtype /Image").count() >= 12,
        "the server PDF embeds all 12 fixture pictures plus PNG soft masks"
    );
    assert!(
        pdf_text.matches(" re W n ").count() >= 11,
        "the server PDF clips every authored picture crop"
    );
    assert!(
        pdf_text.matches(" rg ").count() > 0 && pdf_text.contains(" cm "),
        "the server PDF paints fixture shape fills and transforms"
    );
}
