//! #4188 — offline regressions for chart theme colors and missing chart graphs.

use super::load_pptx;
use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, package, source_of, text_box};
use crate::ui_fragments::sidebars::render_chart_html;

const CHART_FRAME: &str = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>\
    <a:graphic><a:graphicData uri=\"chart\"><c:chart r:id=\"rId2\"/></a:graphicData></a:graphic></p:graphicFrame>";

fn chart_deck(chart_xml: &str, theme_xml: &str) -> Vec<u8> {
    let slide = format!("<p:sld><p:cSld><p:spTree>{CHART_FRAME}</p:spTree></p:cSld></p:sld>");
    let presentation = "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let slide_rels = "<Relationships><Relationship Id=\"rId2\" Type=\"chart\" Target=\"../charts/chart1.xml\"/></Relationships>";
    package(&[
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
        ("ppt/charts/chart1.xml".to_string(), chart_xml.to_string()),
        ("ppt/theme/theme1.xml".to_string(), theme_xml.to_string()),
    ])
}

#[test]
fn imported_chart_series_without_fills_use_distinct_theme_accents() {
    let theme = "<a:theme><a:themeElements><a:clrScheme>\
        <a:accent1><a:srgbClr val=\"112233\"/></a:accent1>\
        <a:accent2><a:srgbClr val=\"445566\"/></a:accent2>\
        </a:clrScheme></a:themeElements></a:theme>";
    let chart = "<c:chartSpace><c:chart><c:plotArea>\
        <c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
        <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:ser><c:idx val=\"1\"/><c:order val=\"1\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Costs</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>2</c:v></c:pt><c:pt idx=\"1\"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart>\
        <c:catAx><c:axId val=\"111\"/><c:axPos val=\"b\"/></c:catAx>\
        <c:valAx><c:axId val=\"222\"/><c:axPos val=\"l\"/></c:valAx>\
        </c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(chart, theme)).expect("multi-series chart");
    let data = imported.slides[0].elements[0]
        .content
        .chart_data
        .as_ref()
        .expect("chart data");
    assert_eq!(data.datasets[0].color, "#112233");
    assert_eq!(data.datasets[1].color, "#445566");
    assert_ne!(
        data.datasets[0].color, data.datasets[1].color,
        "series without an explicit fill must not collapse to one accent"
    );
    let html = render_chart_html("", data);
    assert!(html.contains("#112233") && html.contains("#445566"));
}

#[test]
fn missing_chart_relationship_is_preserved_not_reported_as_removed() {
    let body = format!(
        "{}{}",
        text_box(10, 20, 400, 100, &["Title"], true),
        CHART_FRAME
    );
    let original = full_deck(&[body.as_str()], &[None]);
    let imported = load_pptx(&original).expect("missing relationship package must parse");
    assert!(
        imported.slides[0]
            .elements
            .iter()
            .any(|element| element.element_type == "unsupported"),
        "the dangling chart frame becomes a read-only placeholder"
    );
    match preserve_pptx(&original, &source_of(&original), &model_slides(&imported))
        .expect("untouched preserve")
    {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert!(
                report.warnings.is_empty(),
                "an untouched missing-relationship deck has no element_removed warning: {report:?}"
            );
        }
        other => panic!("untouched missing chart must stay preserved: {other:?}"),
    }

    let mut edited = imported.clone();
    if let Some(title) = edited.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "text")
    {
        title.content.text = Some("Title edited".to_string());
    }
    match preserve_pptx(&original, &source_of(&original), &model_slides(&edited))
        .expect("edited preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "native_graph_incomplete");
            assert!(!report.warning_codes().contains("element_removed"));
        }
        other => panic!("an edit beside a missing chart graph must refuse: {other:?}"),
    }
}
