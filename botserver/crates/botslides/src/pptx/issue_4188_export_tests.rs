//! #4188 — offline regressions for chart theme colors and missing chart graphs.

use super::issue_4842_fixture::{deck, sheet_xml, ChartSpec, WORKBOOK_PART};
use super::load_pptx;
use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, package, source_of, text_box};
use super::ModelSlide;
use crate::ooxml::package::read_part_bytes;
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
fn series_label_text_color_never_overrides_theme_accent_fill() {
    let theme = "<a:theme><a:themeElements><a:clrScheme>\
        <a:accent1><a:srgbClr val=\"25599A\"/></a:accent1>\
        <a:accent2><a:srgbClr val=\"D55728\"/></a:accent2>\
        </a:clrScheme></a:themeElements></a:theme>";
    let labels = "<c:dLbls>\
        <c:spPr><a:solidFill><a:srgbClr val=\"26314D\"/></a:solidFill></c:spPr>\
        <c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr>\
        <a:solidFill><a:srgbClr val=\"26314D\"/></a:solidFill>\
        </a:defRPr></a:pPr></a:p></c:txPr></c:dLbls>";
    let chart = format!(
        "<c:chartSpace><c:chart><c:plotArea>\
        <c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
        <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        {labels}\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:ser><c:idx val=\"1\"/><c:order val=\"1\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Costs</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        {labels}\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>2</c:v></c:pt><c:pt idx=\"1\"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart>\
        <c:catAx><c:axId val=\"111\"/><c:axPos val=\"b\"/></c:catAx>\
        <c:valAx><c:axId val=\"222\"/><c:axPos val=\"l\"/></c:valAx>\
        </c:plotArea></c:chart></c:chartSpace>"
    );
    let imported = load_pptx(&chart_deck(&chart, theme)).expect("theme label chart");
    let data = imported.slides[0].elements[0]
        .content
        .chart_data
        .as_ref()
        .expect("chart data");
    assert_eq!(data.datasets[0].color, "#25599a");
    assert_eq!(data.datasets[1].color, "#d55728");
    assert!(
        data.datasets.iter().all(|dataset| dataset.color != "#26314d"),
        "label text color must never become a series fill"
    );
    let html = render_chart_html("", data);
    assert!(html.contains("#25599a") && html.contains("#d55728"));
    assert!(!html.contains("#26314d"));
}

fn formula_sheet(b3: &str) -> String {
    sheet_xml("10", "4", "100", "200").replace(
        "<c r=\"B3\" s=\"1\"><v>4</v></c>",
        b3,
    )
}

fn part_text(package: &[u8], part: &str) -> String {
    String::from_utf8(
        read_part_bytes(package, part)
            .expect("read part")
            .expect("part present"),
    )
    .expect("utf-8 part")
}

fn refusal_code(original: &[u8], model: &[ModelSlide]) -> String {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Refused(report) => report.warning_codes(),
        other => panic!("expected refusal, got {other:?}"),
    }
}

#[test]
fn edited_chart_with_formula_cached_workbook_cell_exports_and_keeps_formula() {
    let sheet = formula_sheet("<c r=\"B3\" s=\"1\"><f>SUM(1,4)</f><v>4</v></c>");
    let original = deck(
        &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 4.0])]],
        &sheet,
        true,
    );
    let imported = load_pptx(&original).expect("import formula chart fixture");
    let mut model = model_slides(&imported);
    model[0].chart_data[0].datasets[0].data[1] = 7.0;
    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "unexpected refusal: {report:?}");
            bytes
        }
        other => panic!("expected a patched package, got {other:?}"),
    };
    let chart_xml = part_text(&patched, "ppt/charts/chart1.xml");
    assert!(chart_xml.contains("<c:v>7</c:v>"), "{chart_xml}");
    assert!(!chart_xml.contains("<c:v>4</c:v>"), "{chart_xml}");
    let embedded = read_part_bytes(&patched, WORKBOOK_PART)
        .expect("read workbook")
        .expect("workbook present");
    let updated = part_text(&embedded, "xl/worksheets/sheet1.xml");
    assert!(
        updated.contains("<c r=\"B3\" s=\"1\"><f>SUM(1,4)</f><v>7</v></c>"),
        "formula preserved with updated cached value: {updated}"
    );
    assert!(
        updated.contains("<c r=\"D4\" s=\"1\"><f>SUM(B2:B3)</f><v>30</v></c>"),
        "unrelated formula untouched: {updated}"
    );
    let reopened = load_pptx(&patched).expect("reopen patched formula deck");
    let reopened_chart = reopened.slides[0]
        .elements
        .iter()
        .find_map(|element| element.content.chart_data.as_ref())
        .expect("reopened chart");
    assert_eq!(reopened_chart.datasets[0].data, vec![10.0, 7.0]);
    match preserve_pptx(&patched, &source_of(&patched), &model_slides(&reopened))
        .expect("untouched reopen preserve")
    {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, patched);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("a reopened saved deck must be a no-op: {other:?}"),
    }
}

#[test]
fn formula_workbook_cell_without_numeric_cache_still_refuses_chart_edit() {
    for formula_cell in [
        "<c r=\"B3\" s=\"1\"><f>SUM(1,4)</f></c>",
        "<c r=\"B3\" s=\"1\"><f>SUM(1,4)</f><v>not-a-number</v></c>",
        "<c r=\"B3\" s=\"1\" t=\"str\"><f>\"4\"</f><v>4</v></c>",
        "<c r=\"B3\" s=\"1\"><f>SUM(1,4)</f><v>99</v></c>",
    ] {
        let sheet = formula_sheet(formula_cell);
        let original = deck(
            &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 4.0])]],
            &sheet,
            true,
        );
        let mut model = model_slides(&load_pptx(&original).expect("import formula fixture"));
        model[0].chart_data[0].datasets[0].data[1] = 7.0;
        assert_eq!(
            refusal_code(&original, &model),
            "chart_cell_mismatch",
            "cell {formula_cell} must stay refused"
        );
    }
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
