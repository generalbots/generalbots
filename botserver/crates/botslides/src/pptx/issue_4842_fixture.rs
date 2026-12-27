//! #4842 — synthetic PPTX fixtures with linked native charts and one embedded
//! workbook (plus unknown relationships) for atomic-save regressions.

use crate::ooxml::package::read_entries;

use super::test_support::{full_deck, package, text_box};

pub(super) const WORKBOOK_PART: &str = "ppt/embeddings/workbook1.xlsx";
pub(super) const UNKNOWN_CHART_PART: &str = "ppt/charts/custom1.xml";
pub(super) const UNKNOWN_WORKBOOK_PART: &str = "xl/custom/unknown.xml";

pub(super) struct ChartSpec {
    pub(super) formula: String,
    pub(super) values: [f64; 2],
    pub(super) link: ChartLink,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChartLink {
    Embedded,
    External,
    CacheOnly,
}

impl ChartSpec {
    pub(super) fn linked(formula: &str, values: [f64; 2]) -> Self {
        Self {
            formula: formula.to_string(),
            values,
            link: ChartLink::Embedded,
        }
    }
}

pub(super) fn sheet_xml(b2: &str, b3: &str, c2: &str, c3: &str) -> String {
    format!(
        "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
         <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Label</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Sales</t></is></c><c r=\"C1\" t=\"inlineStr\"><is><t>Other</t></is></c></row>\
         <row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>Jan</t></is></c><c r=\"B2\" s=\"1\"><v>{b2}</v></c><c r=\"C2\" s=\"1\"><v>{c2}</v></c></row>\
         <row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>Feb</t></is></c><c r=\"B3\" s=\"1\"><v>{b3}</v></c><c r=\"C3\" s=\"1\"><v>{c3}</v></c></row>\
         <row r=\"4\"><c r=\"D4\" s=\"1\"><f>SUM(B2:B3)</f><v>30</v></c></row>\
         </sheetData></worksheet>"
    )
}

pub(super) fn workbook_bytes(sheet_xml: &str) -> Vec<u8> {
    package(&[
        (
            "[Content_Types].xml".to_string(),
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>"
                .to_string(),
        ),
        (
            "xl/workbook.xml".to_string(),
            "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>".to_string(),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
             <Relationship Id=\"rIdUnknown\" Type=\"http://example.invalid/relationships/custom\" Target=\"custom/unknown.xml\"/>\
             </Relationships>".to_string(),
        ),
        ("xl/worksheets/sheet1.xml".to_string(), sheet_xml.to_string()),
        (
            UNKNOWN_WORKBOOK_PART.to_string(),
            "<custom preserved=\"yes\"/>".to_string(),
        ),
    ])
}

fn chart_xml(spec: &ChartSpec) -> String {
    let external = match spec.link {
        ChartLink::CacheOnly => String::new(),
        ChartLink::Embedded | ChartLink::External => {
            "<c:externalData r:id=\"rIdWorkbook\"><c:autoUpdate val=\"0\"/></c:externalData>"
                .to_string()
        }
    };
    format!(
        "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Linked</a:t></a:r></a:p></c:rich></c:tx></c:title>\
         <c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
         <c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
         <c:tx><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>\
         <c:cat><c:strRef><c:strCache><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>\
         <c:val><c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>{}</c:v></c:pt><c:pt idx=\"1\"><c:v>{}</c:v></c:pt></c:numCache></c:numRef></c:val>\
         </c:ser><c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart></c:plotArea>{external}</c:chart></c:chartSpace>",
        spec.formula, spec.values[0], spec.values[1]
    )
}

fn frame(rel_id: &str) -> String {
    format!(
        "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>\
         <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
         <c:chart r:id=\"{rel_id}\"/></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

/// Builds a deck with one title text box plus the requested charts per slide.
/// Every embedded/external chart points at `WORKBOOK_PART`; unknown chart and
/// workbook relationships carry sentinel parts that must stay byte-identical.
pub(super) fn deck(
    charts_by_slide: &[Vec<ChartSpec>],
    sheet_xml: &str,
    include_workbook: bool,
) -> Vec<u8> {
    let mut bodies: Vec<String> = Vec::new();
    for charts in charts_by_slide {
        let mut body = text_box(10, 20, 400, 100, &["Title"], true);
        for index in 0..charts.len() {
            body.push_str(&frame(&format!("rIdC{}", index + 1)));
        }
        bodies.push(body);
    }
    let body_refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
    let notes: Vec<Option<&str>> = vec![None; charts_by_slide.len()];
    let deck = full_deck(&body_refs, &notes);
    let mut entries: Vec<(String, String)> = read_entries(&deck)
        .expect("deck entries")
        .into_iter()
        .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
        .collect();
    let mut chart_number = 0usize;
    for (slide_index, charts) in charts_by_slide.iter().enumerate() {
        let mut slide_rels = String::new();
        for (chart_index, spec) in charts.iter().enumerate() {
            chart_number += 1;
            let chart_part = format!("ppt/charts/chart{chart_number}.xml");
            let rel_id = format!("rIdC{}", chart_index + 1);
            slide_rels.push_str(&format!(
                "<Relationship Id=\"{rel_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{chart_number}.xml\"/>"
            ));
            entries.push((chart_part, chart_xml(spec)));
            let workbook_rel = match spec.link {
                ChartLink::CacheOnly => String::new(),
                ChartLink::Embedded => format!(
                    "<Relationship Id=\"rIdWorkbook\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"../embeddings/workbook1.xlsx\"/>"
                ),
                ChartLink::External => "<Relationship Id=\"rIdWorkbook\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"https://example.invalid/book.xlsx\" TargetMode=\"External\"/>".to_string(),
            };
            entries.push((
                format!("ppt/charts/_rels/chart{chart_number}.xml.rels"),
                format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                     {workbook_rel}\
                     <Relationship Id=\"rIdUnknown\" Type=\"http://example.invalid/relationships/custom\" Target=\"custom1.xml\"/>\
                     </Relationships>"
                ),
            ));
            if chart_number == 1 {
                entries.push((
                    UNKNOWN_CHART_PART.to_string(),
                    "<chart-custom preserved=\"yes\"/>".to_string(),
                ));
            }
        }
        entries.push((
            format!("ppt/slides/_rels/slide{}.xml.rels", slide_index + 1),
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{slide_rels}</Relationships>"
            ),
        ));
    }
    if !include_workbook {
        return package(&entries);
    }
    entries.push((WORKBOOK_PART.to_string(), "placeholder".to_string()));
    let outer = package(&entries);
    let workbook = workbook_bytes(sheet_xml);
    crate::ooxml::rewrite_package(
        &outer,
        &[WORKBOOK_PART.to_string()],
        |_, _| Ok(Some(workbook.clone())),
    )
    .expect("embed workbook")
}
