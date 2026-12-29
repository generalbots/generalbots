//! Native PowerPoint chart writer (#2457).
//!
//! A chart element becomes a `p:graphicFrame` pointing at a real chart part
//! (`ppt/charts/chartN.xml`) with cached categories and values. The values are
//! written into OOXML caches, not flattened into a slide text box. Bounds keep
//! a hostile payload from producing unbounded XML.

use super::export::{hex_color, xfrm_xml, xml_escape};
use crate::ooxml::GeometryPx;
use crate::types::{ChartData, SlideElement};

const MAX_SERIES: usize = 8;
const MAX_POINTS: usize = 100;
const MAX_TEXT_CHARS: usize = 200;
const MAX_VALUE: f64 = 1e12;
const CAT_AXIS_ID: i64 = 111_111_111;
const VAL_AXIS_ID: i64 = 222_222_222;

/// A chart part staged alongside the slide that references it. `file_name` is
/// assigned by the exporter once the global chart sequence is known.
#[derive(Debug, Clone)]
pub(super) struct ChartPart {
    pub(super) rel_id: String,
    pub(super) file_name: String,
    pub(super) xml: String,
}

pub(super) fn is_chart_element(element: &SlideElement) -> bool {
    element.element_type == "chart" && element.content.chart_data.is_some()
}

fn truncate(text: &str) -> String {
    text.chars().take(MAX_TEXT_CHARS).collect()
}

fn series_xml_for(data: &ChartData, indices: &[usize]) -> String {
    let mut series = String::new();
    for &index in indices {
        let Some(dataset) = data.datasets.get(index) else {
            continue;
        };
        let count = dataset.data.len().min(data.labels.len()).min(MAX_POINTS);
        let color = hex_color(Some(&dataset.color), "4F81BD");
        // Categories occupy column A; series values start at column B so the
        // chart formulas line up with the embedded worksheet written by the
        // shared column-chart builder (#4843).
        let series_letter = char::from(b'A' + (index + 1) as u8);
        let mut categories = String::new();
        let mut values = String::new();
        for point in 0..count {
            let label = data.labels.get(point).map(String::as_str).unwrap_or("");
            let value = dataset.data.get(point).copied().unwrap_or(0.0);
            let value = if value.is_finite() {
                value.clamp(-MAX_VALUE, MAX_VALUE)
            } else {
                0.0
            };
            categories.push_str(&format!(
                "<c:pt idx=\"{point}\"><c:v>{}</c:v></c:pt>",
                xml_escape(&truncate(label))
            ));
            values.push_str(&format!("<c:pt idx=\"{point}\"><c:v>{value}</c:v></c:pt>"));
        }
        series.push_str(&format!(
            "<c:ser><c:idx val=\"{index}\"/><c:order val=\"{index}\"/>\
             <c:tx><c:v>{}</c:v></c:tx>\
             <c:spPr><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>\
             <c:cat><c:strRef><c:f>Sheet1!$A$2:$A${}</c:f><c:strCache><c:ptCount val=\"{count}\"/>{categories}</c:strCache></c:strRef></c:cat>\
             <c:val><c:numRef><c:f>Sheet1!${series_letter}$2:${series_letter}${}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>{values}</c:numCache></c:numRef></c:val>\
             </c:ser>",
            xml_escape(&truncate(&dataset.label)),
            count + 1,
            count + 1
        ));
    }
    series
}

fn series_xml(data: &ChartData) -> String {
    let indices: Vec<usize> = (0..data.datasets.len().min(MAX_SERIES)).collect();
    series_xml_for(data, &indices)
}

/// Writes a combination chart as one OOXML chart group per family, keeping
/// each model series in its authored group (bars vs lines/areas) instead of
/// flattening the whole chart into the first family. Secondary-axis assignment
/// stays on the preserved source chart when exported through the preserve path.
fn combo_groups_xml(data: &ChartData) -> Option<String> {
    let limit = data.datasets.len().min(MAX_SERIES);
    if limit == 0 {
        return None;
    }
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for index in 0..limit {
        let dataset = &data.datasets[index];
        let kind = match dataset
            .series_type
            .as_deref()
            .map(|value| value.to_ascii_lowercase())
            .as_deref()
        {
            Some("line") => "line",
            Some("area") => "area",
            Some("bar" | "column" | "horizontal") => "bar",
            _ => {
                if dataset
                    .axis
                    .as_deref()
                    .is_some_and(|axis| axis.eq_ignore_ascii_case("secondary"))
                {
                    "line"
                } else {
                    "bar"
                }
            }
        };
        if let Some(group) = groups.iter_mut().find(|(existing, _)| existing == kind) {
            group.1.push(index);
        } else {
            groups.push((kind.to_string(), vec![index]));
        }
    }
    let mut out = String::new();
    for (kind, indices) in groups {
        let series = series_xml_for(data, &indices);
        match kind.as_str() {
            "line" => out.push_str(&format!(
                "<c:lineChart><c:grouping val=\"standard\"/>{series}<c:marker val=\"1\"/>\
                 <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:lineChart>"
            )),
            "area" => out.push_str(&format!(
                "<c:areaChart><c:grouping val=\"standard\"/>{series}\
                 <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:areaChart>"
            )),
            _ => {
                let bar_dir = data
                    .datasets
                    .get(indices.first().copied().unwrap_or(0))
                    .and_then(|dataset| dataset.series_type.as_deref())
                    .is_some_and(|value| value.eq_ignore_ascii_case("horizontal"));
                let bar_dir = if bar_dir { "bar" } else { "col" };
                out.push_str(&format!(
                    "<c:barChart><c:barDir val=\"{bar_dir}\"/><c:grouping val=\"clustered\"/>{series}\
                     <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:barChart>"
                ));
            }
        }
    }
    Some(out)
}

fn axes_xml(kind: &str) -> String {
    if kind == "pieChart" || kind == "doughnutChart" {
        return String::new();
    }
    format!(
        "<c:catAx><c:axId val=\"{CAT_AXIS_ID}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling>\
         <c:delete val=\"0\"/><c:axPos val=\"b\"/><c:numFmt formatCode=\"General\" sourceLinked=\"0\"/>\
         <c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>\
         <c:crossAx val=\"{VAL_AXIS_ID}\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/>\
         <c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/></c:catAx>\
         <c:valAx><c:axId val=\"{VAL_AXIS_ID}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling>\
         <c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/>\
         <c:numFmt formatCode=\"General\" sourceLinked=\"0\"/>\
         <c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>\
         <c:crossAx val=\"{CAT_AXIS_ID}\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"between\"/></c:valAx>"
    )
}

pub(super) fn chart_part_xml(data: &ChartData, title: Option<&str>) -> String {
    chart_part_xml_with_external(data, title, None)
}

/// Native chart XML for an inserted column chart whose cache/formulas point at
/// its own embedded workbook relationship (#4843).
pub(super) fn chart_part_xml_with_workbook(
    data: &ChartData,
    title: Option<&str>,
    workbook_rel_id: &str,
) -> String {
    chart_part_xml_with_external(data, title, Some(workbook_rel_id))
}

fn chart_part_xml_with_external(
    data: &ChartData,
    title: Option<&str>,
    workbook_rel_id: Option<&str>,
) -> String {
    let (kind, bar_dir) = match data.chart_type.as_str() {
        "line" => ("lineChart", "col"),
        "pie" => ("pieChart", "col"),
        "doughnut" => ("doughnutChart", "col"),
        "area" => ("areaChart", "col"),
        "horizontal" => ("barChart", "bar"),
        "bar" | "column" => ("barChart", "col"),
        "combo" => ("barChart", "col"),
        other => {
            log::warn!(
                "pptx export: unknown chart type '{other}' — using a clustered column chart"
            );
            ("barChart", "col")
        }
    };
    let series = series_xml(data);
    let group = if data.chart_type == "combo" {
        combo_groups_xml(data).unwrap_or_default()
    } else {
        match kind {
            "lineChart" => format!(
                "<c:lineChart><c:grouping val=\"standard\"/>{series}<c:marker val=\"1\"/>\
                 <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:lineChart>"
            ),
            "areaChart" => format!(
                "<c:areaChart><c:grouping val=\"standard\"/>{series}\
                 <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:areaChart>"
            ),
            "pieChart" => format!("<c:pieChart><c:varyColors val=\"1\"/>{series}</c:pieChart>"),
            "doughnutChart" => format!(
                "<c:doughnutChart><c:varyColors val=\"1\"/><c:holeSize val=\"50\"/>{series}</c:doughnutChart>"
            ),
            _ => format!(
                "<c:barChart><c:barDir val=\"{bar_dir}\"/><c:grouping val=\"clustered\"/>{series}\
                 <c:axId val=\"{CAT_AXIS_ID}\"/><c:axId val=\"{VAL_AXIS_ID}\"/></c:barChart>"
            ),
        }
    };

    let title_xml = match title.map(truncate).filter(|text| !text.trim().is_empty()) {
        Some(text) => format!(
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p>\
             <a:r><a:rPr lang=\"en-US\" sz=\"1400\"/><a:t>{}</a:t></a:r>\
             </a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>",
            xml_escape(&text)
        ),
        None => String::new(),
    };

    let external_data = match workbook_rel_id {
        Some(rel_id) => format!(
            "<c:externalData r:id=\"{}\"><c:autoUpdate val=\"0\"/></c:externalData>",
            xml_escape(rel_id)
        ),
        None => String::new(),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <c:chart>{title_xml}<c:autoTitleDeleted val=\"0\"/>\
         <c:plotArea><c:layout/>{group}{}</c:plotArea>\
         <c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend>\
         <c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>{external_data}</c:chartSpace>",
        axes_xml(kind)
    )
}

/// A `p:graphicFrame` transform: chart frames use the presentationml `p:xfrm`
/// wrapper, which is what PowerPoint writes and the importer reads back.
fn graphic_frame_xfrm(rect: GeometryPx, rotation: f64) -> String {
    xfrm_xml(rect.x, rect.y, rect.width, rect.height, rotation)
        .replacen("<a:xfrm", "<p:xfrm", 1)
        .replacen("</a:xfrm>", "</p:xfrm>", 1)
}

/// A chart frame appended to an existing slide before its chart part had a
/// relationship id (#4843). The chart namespace is declared locally so the
/// frame also parses on imported slides whose root does not declare `c:`.
pub(super) fn inserted_chart_frame_xml(
    id: u32,
    rel_id: &str,
    rect: GeometryPx,
    rotation: f64,
) -> String {
    let xfrm = graphic_frame_xfrm(rect, rotation);
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr>\
         <p:cNvPr id=\"{id}\" name=\"Chart {id}\"/>\
         <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/>\
         </p:nvGraphicFramePr>{xfrm}<a:graphic>\
         <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
         <c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         r:id=\"{}\"/></a:graphicData></a:graphic></p:graphicFrame>",
        xml_escape(rel_id)
    )
}

/// Write one chart frame, staging its chart part for the exporter to package.
pub(super) fn chart_frame_xml(
    element: &SlideElement,
    id: usize,
    charts: &mut Vec<ChartPart>,
) -> String {
    let Some(data) = element.content.chart_data.as_ref() else {
        return String::new();
    };
    let rel_id = format!("rIdC{}", charts.len() + 1);
    charts.push(ChartPart {
        rel_id: rel_id.clone(),
        file_name: String::new(),
        xml: chart_part_xml(data, element.content.text.as_deref()),
    });
    let xfrm = graphic_frame_xfrm(
        GeometryPx {
            x: element.x,
            y: element.y,
            width: element.width,
            height: element.height,
        },
        element.rotation,
    );
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr>\
         <p:cNvPr id=\"{id}\" name=\"Chart {id}\"/>\
         <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/>\
         </p:nvGraphicFramePr>{xfrm}<a:graphic>\
         <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
         <c:chart r:id=\"{rel_id}\"/></a:graphicData></a:graphic></p:graphicFrame>"
    )
}
