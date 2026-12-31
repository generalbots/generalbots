//! #4188/#4189 — paint-order, table, chart, stroke and render fallback
//! regressions for the PPTX importer and slide HTML renderer.

use super::load_pptx;
use super::test_support::{full_deck, package, text_box};
use crate::types::{
    ChartData, ChartDataset, ElementContent, ElementStyle, GradientStop, GradientStyle, Slide,
    SlideBackground, SlideElement, TableCell, TableData,
};
use crate::ui_fragments::sidebars::{
    css_color, render_chart_html, render_slide_scene, slide_background_css,
};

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

fn empty_slide() -> Slide {
    Slide {
        id: "s1".to_string(),
        layout: "blank".to_string(),
        elements: Vec::new(),
        background: SlideBackground::default(),
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    }
}

fn element(element_type: &str, content: ElementContent) -> SlideElement {
    SlideElement {
        id: "e1".to_string(),
        element_type: element_type.to_string(),
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 50.0,
        rotation: 0.0,
        content,
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    }
}

#[test]
fn charts_read_cached_points_in_index_order_with_titles_and_theme_colors() {
    let theme = "<a:theme><a:themeElements><a:clrScheme>\
        <a:accent1> <a:srgbClr val=\"112233\"/></a:accent1>\
        </a:clrScheme></a:themeElements></a:theme>";
    let chart = "<c:chartSpace><c:chart>\
        <c:title><c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Quarterly</c:v></c:pt></c:strCache></c:strRef></c:tx></c:title>\
        <c:plotArea><c:barChart><c:barDir val=\"bar\"/>\
        <c:ser><c:idx val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:spPr><a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill></c:spPr>\
        <c:cat><c:strRef><c:strCache>\
        <c:pt idx=\"1\"><c:v>Feb</c:v></c:pt><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt>\
        </c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache>\
        <c:pt idx=\"1\"><c:v>4</c:v></c:pt><c:pt idx=\"0\"><c:v>1</c:v></c:pt>\
        </c:numCache></c:numRef></c:val>\
        </c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>";

    let imported = load_pptx(&chart_deck(chart, theme)).expect("chart package must parse");
    let chart = imported.slides[0].elements[0]
        .content
        .chart_data
        .as_ref()
        .expect("chart data");
    assert_eq!(chart.chart_type, "horizontal");
    assert_eq!(chart.labels, vec!["Jan".to_string(), "Feb".to_string()]);
    assert_eq!(chart.datasets[0].label, "Sales");
    assert_eq!(chart.datasets[0].data, vec![1.0, 4.0]);
    assert_eq!(chart.datasets[0].color, "#112233");
    assert_eq!(
        imported.slides[0].elements[0].content.text.as_deref(),
        Some("Quarterly")
    );
}

#[test]
fn pie3d_chart_ignores_axis_titles_and_defaults_labels_to_letters() {
    let chart = "<c:chartSpace><c:chart><c:plotArea><c:pie3DChart>\
        <c:ser><c:idx val=\"0\"/><c:spPr><a:solidFill><a:srgbClr val=\"ABCDEF\"/></a:solidFill></c:spPr>\
        <c:val><c:numRef><c:numCache>\
        <c:pt idx=\"0\"><c:v>10</c:v></c:pt><c:pt idx=\"1\"><c:v>20</c:v></c:pt>\
        </c:numCache></c:numRef></c:val></c:ser>\
        </c:pie3DChart>\
        <c:valAx><c:title><c:tx><c:rich><a:p><a:r><a:t>Axis title</a:t></a:r></a:p></c:rich></c:tx></c:title></c:valAx>\
        </c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(chart, "<a:theme/>")).expect("chart must parse");
    let element = &imported.slides[0].elements[0];
    let chart = element.content.chart_data.as_ref().expect("chart data");
    assert_eq!(chart.chart_type, "pie");
    assert_eq!(chart.labels, vec!["A".to_string(), "B".to_string()]);
    assert_eq!(chart.datasets[0].data, vec![10.0, 20.0]);
    assert_eq!(chart.datasets[0].color, "#abcdef");
    assert!(element.content.text.is_none(), "an axis title is not the chart title");
}

#[test]
fn chart_non_finite_cached_values_are_dropped() {
    let chart = "<c:chartSpace><c:chart><c:plotArea><c:barChart>\
        <c:ser><c:val><c:numRef><c:numCache>\
        <c:pt idx=\"0\"><c:v>NaN</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt>\
        </c:numCache></c:numRef></c:val></c:ser>\
        </c:barChart></c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(chart, "<a:theme/>")).expect("chart must parse");
    let data = imported.slides[0].elements[0]
        .content
        .chart_data
        .as_ref()
        .expect("chart data");
    assert_eq!(data.datasets[0].data, vec![2.0]);
    assert_eq!(data.labels, vec!["A".to_string()]);
}

#[test]
fn table_keeps_widths_heights_and_clamps_hostile_spans() {
    let frame = "<p:graphicFrame><p:xfrm rot=\"5400000\"><a:off x=\"127000\" y=\"254000\"/>\
        <a:ext cx=\"381000\" cy=\"254000\"/></p:xfrm>\
        <a:graphic><a:graphicData uri=\"table\"><a:tbl><a:tblGrid>\
        <a:gridCol w=\"127000\"/><a:gridCol w=\"NaN\"/><a:gridCol w=\"254000\"/></a:tblGrid>\
        <a:tr h=\"127000\">\
        <a:tc gridSpan=\"9\" rowSpan=\"9\"><a:txBody><a:p><a:r><a:t>Sales &amp; more</a:t></a:r></a:p>\
        <a:p><a:r><a:t>Q1</a:t></a:r></a:p></a:txBody></a:tc>\
        <a:tc hMerge=\"1\"><a:txBody><a:p/></a:txBody></a:tc>\
        <a:tc><a:txBody><a:p><a:r><a:t>Other</a:t></a:r></a:p></a:txBody></a:tc></a:tr>\
        <a:tr h=\"NaN\">\
        <a:tc vMerge=\"1\"><a:txBody><a:p/></a:txBody></a:tc>\
        <a:tc><a:txBody><a:p><a:r><a:t>2</a:t></a:r></a:p></a:txBody></a:tc>\
        <a:tc><a:txBody><a:p><a:r><a:t>4</a:t></a:r></a:p></a:txBody></a:tc></a:tr>\
        </a:tbl></a:graphicData></a:graphic></p:graphicFrame>";
    let deck = full_deck(&[frame], &[None]);
    let imported = load_pptx(&deck).expect("table package must parse");
    let element = &imported.slides[0].elements[0];
    assert_eq!(element.element_type, "table");
    assert_eq!((element.x, element.y), (10.0, 20.0));
    assert_eq!((element.width, element.height), (30.0, 20.0));
    assert_eq!(element.rotation, 90.0);
    let data = element.content.table_data.as_ref().expect("table data");
    assert_eq!(data.rows, 2);
    assert_eq!(data.cols, 3);
    assert_eq!(data.col_widths, vec![10.0, 0.0, 20.0]);
    assert_eq!(data.row_heights, vec![10.0, 0.0]);
    assert_eq!(data.cells[0][0].content, "Sales & more\nQ1");
    assert_eq!(data.cells[0][0].colspan, 3);
    assert_eq!(data.cells[0][0].rowspan, 2);
    assert_eq!(data.cells[1][1].content, "2");
}

#[test]
fn shape_strokes_read_only_sp_pr_and_ignore_self_closing_or_text_outlines() {
    let first = "<p:sp><p:spPr><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>\
        <a:ln w=\"127000\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:ln>\
        </p:spPr></p:sp>";
    let second = "<p:sp><p:spPr><a:ln w=\"63500\"/></p:spPr>\
        <p:txBody><a:p><a:r><a:rPr><a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill></a:rPr>\
        <a:t></a:t></a:r></a:p></p:txBody></p:sp>";
    let third = "<p:sp><p:spPr><a:ln w=\"127000\"><a:noFill/></a:ln></p:spPr></p:sp>";
    let fourth = "<p:sp><p:spPr/><p:style><a:lnRef idx=\"1\">\
        <a:srgbClr val=\"123456\"/></a:lnRef></p:style></p:sp>";
    let body = format!("{first}{second}{third}{fourth}");
    let deck = full_deck(&[body.as_str()], &[None]);
    let imported = load_pptx(&deck).expect("shape package must parse");
    let elements = &imported.slides[0].elements;
    assert_eq!(elements.len(), 4);
    assert_eq!(elements[0].style.fill.as_deref(), Some("#ff0000"));
    assert_eq!(elements[0].style.stroke.as_deref(), Some("#00ff00"));
    assert_eq!(elements[0].style.stroke_width, Some(10.0));
    assert!(elements[1].style.stroke.is_none(), "self-closing a:ln has no outline");
    assert!(elements[2].style.stroke.is_none(), "a:noFill clears the outline");
    assert_eq!(elements[3].style.stroke.as_deref(), Some("#123456"));
    assert_eq!(elements[3].style.stroke_width, Some(1.0));
}

#[test]
fn unsupported_graphics_are_ordered_placeholders_and_skipped_pictures_leave_no_gap() {
    let before = text_box(0, 0, 100, 40, &["Before"], false);
    let diagram = "<p:graphicFrame><p:xfrm rot=\"1800000\"><a:off x=\"0\" y=\"0\"/>\
        <a:ext cx=\"1270000\" cy=\"635000\"/></p:xfrm>\
        <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/presentationml/2006/diagram\">\
        <dgm:relIds/></a:graphicData></a:graphic></p:graphicFrame>";
    let missing_picture = "<p:pic><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
        <a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>\
        <p:blipFill><a:blip r:embed=\"rId9\"/></p:blipFill></p:pic>";
    let rect = "<p:sp><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
        <a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm>\
        <a:solidFill><a:srgbClr val=\"ABCDEF\"/></a:solidFill></p:spPr></p:sp>";
    let body = format!("{before}{diagram}{missing_picture}{rect}");
    let deck = full_deck(&[body.as_str()], &[None]);
    let imported = load_pptx(&deck).expect("graphic frame package must parse");
    let elements = &imported.slides[0].elements;
    let types: Vec<&str> = elements.iter().map(|e| e.element_type.as_str()).collect();
    assert_eq!(types, vec!["text", "unsupported", "shape"]);
    let z: Vec<i32> = elements.iter().map(|e| e.z_index).collect();
    assert_eq!(z, vec![0, 1, 2], "z-order stays contiguous after a skipped picture");
    let placeholder = &elements[1];
    assert_eq!(
        placeholder.content.text.as_deref(),
        Some("SmartArt diagram (preserved, read-only)")
    );
    assert!(placeholder.locked);
    assert_eq!(placeholder.rotation, 30.0);
    assert_eq!((placeholder.width, placeholder.height), (100.0, 50.0));
}

#[test]
fn a_self_closing_bg_does_not_become_the_first_shape_fill() {
    let slide = "<p:sld><p:cSld><p:bg/><p:spTree><p:sp><p:spPr>\
        <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm>\
        <a:solidFill><a:srgbClr val=\"112233\"/></a:solidFill>\
        </p:spPr></p:sp></p:spTree></p:cSld></p:sld>";
    let presentation = "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
    let bytes = package(&[
        ("ppt/presentation.xml".to_string(), presentation.to_string()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            pres_rels.to_string(),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide.to_string()),
    ]);
    let imported = load_pptx(&bytes).expect("empty background package must parse");
    assert_ne!(
        imported.slides[0].background.color.as_deref(),
        Some("#112233"),
        "an empty p:bg must not inherit the first shape's fill"
    );
    assert_eq!(
        imported.slides[0].elements[0].style.fill.as_deref(),
        Some("#112233")
    );
}

#[test]
fn rendered_tables_skip_merged_continuation_cells() {
    let mut slide = empty_slide();
    slide.elements = vec![element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 2,
                cols: 2,
                cells: vec![
                    vec![
                        TableCell {
                            content: "Merged".to_string(),
                            colspan: 2,
                            rowspan: 0,
                            style: None,
                        },
                        TableCell {
                            content: "stale".to_string(),
                            ..Default::default()
                        },
                    ],
                    vec![
                        TableCell {
                            content: "B".to_string(),
                            ..Default::default()
                        },
                        TableCell {
                            content: "C".to_string(),
                            ..Default::default()
                        },
                    ],
                ],
                col_widths: vec![10.0, 20.0],
                row_heights: vec![10.0, 20.0],
            }),
            ..Default::default()
        },
    )];
    let html = render_slide_scene(&slide);
    assert_eq!(html.matches("<th").count(), 1);
    assert_eq!(html.matches("<td").count(), 2);
    assert!(html.contains("colspan=\"2\""));
    assert!(!html.contains("stale"), "covered continuation cell must be skipped");

    let mut slide = empty_slide();
    slide.elements = vec![element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 2,
                cols: 2,
                cells: vec![
                    vec![
                        TableCell {
                            content: "Tall".to_string(),
                            colspan: 0,
                            rowspan: 2,
                            style: None,
                        },
                        TableCell {
                            content: "B".to_string(),
                            ..Default::default()
                        },
                    ],
                    vec![
                        TableCell {
                            content: "stale".to_string(),
                            ..Default::default()
                        },
                        TableCell {
                            content: "C".to_string(),
                            ..Default::default()
                        },
                    ],
                ],
                col_widths: Vec::new(),
                row_heights: Vec::new(),
            }),
            ..Default::default()
        },
    )];
    let html = render_slide_scene(&slide);
    assert_eq!(html.matches("<th").count(), 2);
    assert_eq!(html.matches("<td").count(), 1);
    assert!(html.contains("rowspan=\"2\""));
    assert!(!html.contains("stale"));
}

#[test]
fn css_and_chart_render_fallbacks_reject_invalid_values() {
    assert_eq!(css_color(Some("#gggggg"), "#123456"), "#123456");
    assert_eq!(css_color(Some("#AABBCC"), "#000000"), "#aabbcc");
    assert_eq!(css_color(Some("#abc"), "#000000"), "#abc");
    assert_eq!(
        css_color(Some("#fff; background:url(x)"), "#123456"),
        "#123456"
    );
    assert_eq!(
        css_color(Some("rgb(1, 2, 3)"), "#000000"),
        "rgb(1, 2, 3)"
    );

    let pie = ChartData {
        chart_type: "pie".to_string(),
        labels: vec!["A".to_string()],
        datasets: vec![ChartDataset {
            label: "S".to_string(),
            data: vec![0.0, f64::NAN],
            color: "#00ff00".to_string(),
            series_type: None,
            axis: None,
        }],
        boundary: None,
    };
    let html = render_chart_html("", &pie);
    assert!(!html.contains("NaN"));
    assert!(html.contains("conic-gradient(#e2e8f0 0% 100%)"));

    let bar = ChartData {
        chart_type: "bar".to_string(),
        labels: vec!["A".to_string(), "B".to_string()],
        datasets: vec![ChartDataset {
            label: "S".to_string(),
            data: vec![-5.0, 10.0],
            color: "red;\" onmouseover=\"x".to_string(),
            series_type: None,
            axis: None,
        }],
        boundary: None,
    };
    let html = render_chart_html("", &bar);
    assert!(html.contains("height:0%"));
    assert!(html.contains("height:100%"));
    assert!(html.contains("#3b82f6"));
    assert!(!html.contains("onmouseover"));

    let mut gradient_slide = empty_slide();
    gradient_slide.background = SlideBackground {
        bg_type: "gradient".to_string(),
        color: Some("#ffffff".to_string()),
        gradient: Some(GradientStyle {
            gradient_type: "linear".to_string(),
            angle: f64::NAN,
            stops: vec![GradientStop {
                color: "#000000".to_string(),
                position: f64::NAN,
            }],
        }),
        image_url: None,
        image_fit: None,
        inherited_elements: Vec::new(),
    };
    let css = slide_background_css(&gradient_slide, "#ffffff");
    assert!(!css.contains("NaN"));
    assert!(css.contains("180deg"));
    assert!(css.contains("#000000 0.0%"));

    let mut dark = empty_slide();
    dark.background.color = Some("#000".to_string());
    dark.elements = vec![element(
        "text",
        ElementContent {
            text: Some("Ink".to_string()),
            ..Default::default()
        },
    )];
    assert!(render_slide_scene(&dark).contains("color:#f8fafc;"));

    let mut placeholder = element(
        "unsupported",
        ElementContent {
            text: Some("<SmartArt>".to_string()),
            ..Default::default()
        },
    );
    placeholder.locked = true;
    placeholder.style.fill = Some("#f1f5f9".to_string());
    placeholder.style.color = Some("#475569".to_string());
    let mut slide = empty_slide();
    slide.elements = vec![placeholder];
    let html = render_slide_scene(&slide);
    assert!(html.contains("&lt;SmartArt&gt;"));
    assert!(html.contains("background:#f1f5f9;"));
    assert!(html.contains("pointer-events:none;"));
}


#[test]
fn multi_series_and_combo_charts_keep_every_series_type_and_axis() {
    let chart = "<c:chartSpace><c:chart><c:plotArea>\
        <c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
        <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:spPr><a:solidFill><a:srgbClr val=\"112233\"/></a:solidFill></c:spPr>\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt><c:pt idx=\"2\"><c:v>Mar</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>4</c:v></c:pt><c:pt idx=\"2\"><c:v>6</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:ser><c:idx val=\"1\"/><c:order val=\"1\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Costs</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:spPr><a:solidFill><a:srgbClr val=\"445566\"/></a:solidFill></c:spPr>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>2</c:v></c:pt><c:pt idx=\"1\"><c:v>3</c:v></c:pt><c:pt idx=\"2\"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart>\
        <c:catAx><c:axId val=\"111\"/><c:axPos val=\"b\"/></c:catAx>\
        <c:valAx><c:axId val=\"222\"/><c:axPos val=\"l\"/></c:valAx>\
        </c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(chart, "<a:theme/>")).expect("multi-series chart");
    let data = imported.slides[0].elements[0]
        .content
        .chart_data
        .as_ref()
        .expect("chart data");
    assert_eq!(data.chart_type, "column");
    assert_eq!(data.datasets.len(), 2);
    assert_eq!(data.datasets[0].label, "Sales");
    assert_eq!(data.datasets[0].data, vec![1.0, 4.0, 6.0]);
    assert_eq!(data.datasets[0].color, "#112233");
    assert_eq!(data.datasets[1].label, "Costs");
    assert_eq!(data.datasets[1].data, vec![2.0, 3.0, 5.0]);
    assert_eq!(data.datasets[1].color, "#445566");
    let html = render_chart_html("", data);
    assert!(html.contains("data-series=\"0\""));
    assert!(html.contains("data-series=\"1\""));
    assert!(html.contains("Costs"), "legend names the second series");
    assert!(html.contains("#445566"), "second series keeps its colour");

    let combo = "<c:chartSpace><c:chart><c:plotArea>\
        <c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
        <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>3</c:v></c:pt><c:pt idx=\"1\"><c:v>8</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart>\
        <c:lineChart><c:grouping val=\"standard\"/>\
        <c:ser><c:idx val=\"1\"/><c:order val=\"1\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Target</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>4</c:v></c:pt><c:pt idx=\"1\"><c:v>6</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        <c:axId val=\"111\"/><c:axId val=\"333\"/></c:lineChart>\
        <c:catAx><c:axId val=\"111\"/><c:axPos val=\"b\"/></c:catAx>\
        <c:valAx><c:axId val=\"222\"/><c:axPos val=\"l\"/></c:valAx>\
        <c:valAx><c:axId val=\"333\"/><c:axPos val=\"r\"/></c:valAx>\
        </c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(combo, "<a:theme/>")).expect("combo chart");
    let element = &imported.slides[0].elements[0];
    let data = element.content.chart_data.as_ref().expect("chart data");
    assert_eq!(data.chart_type, "combo");
    assert!(data.boundary.is_none());
    assert!(!element.locked);
    assert_eq!(data.datasets.len(), 2);
    assert_eq!(data.datasets[0].series_type.as_deref(), Some("column"));
    assert_eq!(data.datasets[0].axis.as_deref(), Some("primary"));
    assert_eq!(data.datasets[1].series_type.as_deref(), Some("line"));
    assert_eq!(data.datasets[1].axis.as_deref(), Some("secondary"));
    assert_eq!(data.datasets[1].data, vec![4.0, 6.0]);
    let html = render_chart_html("", data);
    assert!(html.contains("gbch-combo-bar"));
    assert!(html.contains("gbch-combo-line"));
    assert!(html.contains("Target"));
    assert!(html.contains("data-series=\"1\""));

    let unsupported = "<c:chartSpace><c:chart><c:plotArea>\
        <c:barChart><c:barDir val=\"col\"/>\
        <c:ser><c:tx><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:tx>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        </c:barChart><c:radarChart>\
        <c:ser><c:tx><c:strCache><c:pt idx=\"0\"><c:v>Other</c:v></c:pt></c:strCache></c:tx>\
        <c:val><c:numRef><c:numCache><c:pt idx=\"0\"><c:v>2</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>\
        </c:radarChart></c:plotArea></c:chart></c:chartSpace>";
    let imported = load_pptx(&chart_deck(unsupported, "<a:theme/>")).expect("unsupported combo");
    let element = &imported.slides[0].elements[0];
    let data = element.content.chart_data.as_ref().expect("chart data");
    assert_eq!(data.chart_type, "combo");
    assert!(data
        .boundary
        .as_deref()
        .is_some_and(|text| text.contains("Unsupported chart combination")));
    assert!(element.locked, "an unsupported combination stays read-only");
    let html = render_chart_html("", data);
    assert!(html.contains("Unsupported chart combination"));
}

#[test]
fn editing_a_chart_syncs_the_embedded_workbook_values() {
    use crate::ooxml::package::{read_part_bytes, read_part_text};

    let xlsx = package(&[
        (
            "[Content_Types].xml".to_string(),
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>".to_string(),
        ),
        (
            "xl/workbook.xml".to_string(),
            "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>".to_string(),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>".to_string(),
        ),
        (
            "xl/worksheets/sheet1.xml".to_string(),
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
             <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Label</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Sales</t></is></c></row>\
             <row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>Jan</t></is></c><c r=\"B2\" s=\"1\"><v>1</v></c></row>\
             <row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>Feb</t></is></c><c r=\"B3\" s=\"1\"><v>4</v></c></row>\
             </sheetData></worksheet>".to_string(),
        ),
    ]);
    let chart = "<c:chartSpace><c:chart><c:plotArea><c:barChart><c:barDir val=\"col\"/>\
        <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
        <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
        <c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
        <c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val>\
        </c:ser></c:barChart></c:plotArea>\
        <c:externalData r:id=\"rId1\"><c:autoUpdate val=\"0\"/></c:externalData>\
        </c:chart></c:chartSpace>";
    let deck = full_deck(&[CHART_FRAME], &[None]);
    let mut entries: Vec<(String, String)> = crate::ooxml::package::read_entries(&deck)
        .expect("deck entries")
        .into_iter()
        .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
        .collect();
    entries.push((
        "ppt/slides/_rels/slide1.xml.rels".to_string(),
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart1.xml\"/></Relationships>".to_string(),
    ));
    entries.push(("ppt/charts/chart1.xml".to_string(), chart.to_string()));
    entries.push((
        "ppt/charts/_rels/chart1.xml.rels".to_string(),
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"../embeddings/Microsoft_Excel_Sheet1.xlsx\"/></Relationships>".to_string(),
    ));
    entries.push((
        "ppt/embeddings/Microsoft_Excel_Sheet1.xlsx".to_string(),
        "placeholder".to_string(),
    ));
    let outer = package(&entries);
    let original = crate::ooxml::rewrite_package(
        &outer,
        &["ppt/embeddings/Microsoft_Excel_Sheet1.xlsx".to_string()],
        |_, _| Ok(Some(xlsx.clone())),
    )
    .expect("embed workbook");

    let imported = load_pptx(&original).expect("import chart deck");
    let mut model = crate::pptx::model_slides(&imported);
    model[0].chart_data[0].datasets[0].data[1] = 7.0;
    let source = super::test_support::source_of(&original);
    let patched = match crate::pptx::preserve_pptx(&original, &source, &model).expect("preserve") {
        crate::pptx::PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("expected a patched package, got {other:?}"),
    };
    let chart_xml = read_part_text(&patched, "ppt/charts/chart1.xml")
        .expect("chart read")
        .expect("chart part");
    assert!(chart_xml.contains("<c:v>7</c:v>"), "chart cache updated: {chart_xml}");
    let embedded = read_part_bytes(&patched, "ppt/embeddings/Microsoft_Excel_Sheet1.xlsx")
        .expect("embedding read")
        .expect("embedding part");
    let sheet = read_part_text(&embedded, "xl/worksheets/sheet1.xml")
        .expect("sheet read")
        .expect("sheet part");
    assert!(sheet.contains("<c r=\"B3\" s=\"1\"><v>7</v></c>"), "workbook cell updated: {sheet}");
    assert!(!sheet.contains("<v>4</v>"), "stale workbook cached value replaced");
}
