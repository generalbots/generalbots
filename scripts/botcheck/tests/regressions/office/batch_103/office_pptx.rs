use super::office_export::{escape_xml, Exported, PPTX_MIME};
use super::office_zip::make_zip_stored;

#[derive(Clone, Debug)]
pub enum PptElement {
    Table { cells: Vec<Vec<String>> },
    Chart {
        chart_type: String,
        title: String,
        labels: Vec<String>,
        datasets: Vec<(String, Vec<f64>)>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct PptSlide {
    pub title: String,
    pub body: String,
    pub elements: Vec<PptElement>,
}

pub fn pptx_slide(title: &str, body: &str) -> PptSlide {
    PptSlide {
        title: title.to_string(),
        body: body.to_string(),
        elements: Vec::new(),
    }
}

pub fn pptx_table(cells: Vec<Vec<String>>) -> PptElement {
    PptElement::Table { cells }
}

pub fn pptx_chart(
    chart_type: &str,
    title: &str,
    labels: Vec<String>,
    datasets: Vec<(String, Vec<f64>)>,
) -> PptElement {
    PptElement::Chart {
        chart_type: chart_type.to_string(),
        title: title.to_string(),
        labels,
        datasets,
    }
}

fn text_file(name: &str, content: String) -> (String, Vec<u8>) {
    (name.to_string(), content.into_bytes())
}

fn text_shape_xml(
    text: &str,
    id: usize,
    size: usize,
    bold: bool,
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
) -> String {
    let mut paragraphs = String::new();
    for line in text.split('\n') {
        paragraphs.push_str(&format!(
            "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"{size}\"{}><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>",
            if bold { " b=\"1\"" } else { "" },
            escape_xml(line)
        ));
    }
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Text {id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\"><a:spAutoFit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"
    )
}

fn table_frame_xml(cells: &[Vec<String>], id: usize) -> String {
    let mut cols = 0usize;
    for row in cells {
        if row.len() > cols {
            cols = row.len();
        }
    }
    if cols == 0 {
        cols = 1;
    }
    let mut body = String::new();
    for row in cells {
        let mut row_xml = String::new();
        for ci in 0..cols {
            let text = match row.get(ci) {
                Some(value) => value.as_str(),
                None => "",
            };
            let mut paragraphs = String::new();
            for line in text.split('\n') {
                paragraphs.push_str(&format!(
                    "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1400\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>",
                    escape_xml(line)
                ));
            }
            row_xml.push_str(&format!(
                "<a:tc><a:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>{paragraphs}</a:txBody><a:tcPr/></a:tc>"
            ));
        }
        body.push_str(&format!("<a:tr h=\"381000\">{row_xml}</a:tr>"));
    }
    let mut grid = String::new();
    for _ in 0..cols {
        grid.push_str("<a:gridCol w=\"1905000\"/>");
    }
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Table {id}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\" bandRow=\"1\"/><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

fn chart_part_xml(
    chart_type: &str,
    title: &str,
    labels: &[String],
    datasets: &[(String, Vec<f64>)],
) -> String {
    let mut series = String::new();
    for (index, (label, values)) in datasets.iter().enumerate().take(8) {
        let count = values.len().min(labels.len()).min(100);
        let mut cats = String::new();
        let mut vals = String::new();
        for point in 0..count {
            let category = match labels.get(point) {
                Some(value) => value.as_str(),
                None => "",
            };
            cats.push_str(&format!(
                "<c:pt idx=\"{point}\"><c:v>{}</c:v></c:pt>",
                escape_xml(category)
            ));
            let value = match values.get(point) {
                Some(number) => *number,
                None => 0.0,
            };
            vals.push_str(&format!(
                "<c:pt idx=\"{point}\"><c:v>{value}</c:v></c:pt>"
            ));
        }
        let letter = char::from(b'A' + (index as u8).min(25));
        series.push_str(&format!(
            "<c:ser><c:idx val=\"{index}\"/><c:order val=\"{index}\"/><c:tx><c:v>{}</c:v></c:tx><c:cat><c:strRef><c:f>Sheet1!$A$2:$A${}</c:f><c:strCache><c:ptCount val=\"{count}\"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!${letter}$2:${letter}${}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>{vals}</c:numCache></c:numRef></c:val></c:ser>",
            escape_xml(label),
            count + 1,
            count + 1
        ));
    }
    let kind = match chart_type {
        "line" => "lineChart",
        "pie" => "pieChart",
        "doughnut" => "doughnutChart",
        "area" => "areaChart",
        _ => "barChart",
    };
    let title_xml = if title.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1400\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>",
            escape_xml(title)
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:chart>{title_xml}<c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout/><c:{kind}>{series}</c:{kind}></c:plotArea><c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend><c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>"
    )
}

struct ChartOut {
    rel_id: String,
    file_name: String,
    slide_index: usize,
    xml: String,
}

fn chart_frame_xml(
    chart_type: &str,
    title: &str,
    labels: &[String],
    datasets: &[(String, Vec<f64>)],
    id: usize,
    charts: &mut Vec<ChartOut>,
    slide_index: usize,
) -> String {
    let number = charts.len() + 1;
    let rel_id = format!("rIdC{number}");
    let file_name = format!("chart{number}.xml");
    let xml = chart_part_xml(chart_type, title, labels, datasets);
    charts.push(ChartOut {
        rel_id: rel_id.clone(),
        file_name,
        slide_index,
        xml,
    });
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Chart {id}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"{rel_id}\"/></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

fn build_slide_xml(slide: &PptSlide, index: usize, charts: &mut Vec<ChartOut>) -> String {
    let title = if slide.title.is_empty() {
        format!("Slide {}", index + 1)
    } else {
        slide.title.clone()
    };
    let mut shapes = text_shape_xml(&title, 1, 44, true, 0, 0, 9144000, 1143000);
    shapes.push_str(&text_shape_xml(
        &slide.body,
        2,
        28,
        false,
        0,
        1500000,
        9144000,
        6000000,
    ));
    let mut id = 3usize;
    for element in &slide.elements {
        match element {
            PptElement::Table { cells } => {
                shapes.push_str(&table_frame_xml(cells, id));
                id += 1;
            }
            PptElement::Chart {
                chart_type,
                title,
                labels,
                datasets,
            } => {
                shapes.push_str(&chart_frame_xml(
                    chart_type, title, labels, datasets, id, charts, index,
                ));
                id += 1;
            }
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{shapes}</p:spTree></p:cSld></p:sld>"
    )
}

pub fn export_pptx(slides: &[PptSlide]) -> Exported {
    let header = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let mut charts: Vec<ChartOut> = Vec::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (index, slide) in slides.iter().enumerate() {
        let xml = build_slide_xml(slide, index, &mut charts);
        files.push(text_file(
            &format!("ppt/slides/slide{}.xml", index + 1),
            xml,
        ));
    }
    for index in 0..slides.len() {
        let mut rels = String::new();
        for chart in &charts {
            if chart.slide_index == index {
                rels.push_str(&format!(
                    "<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/{}\"/>",
                    chart.rel_id, chart.file_name
                ));
            }
        }
        if !rels.is_empty() {
            files.push(text_file(
                &format!("ppt/slides/_rels/slide{}.xml.rels", index + 1),
                format!(
                    "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
                ),
            ));
        }
    }
    for chart in &charts {
        files.push(text_file(
            &format!("ppt/charts/{}", chart.file_name),
            chart.xml.clone(),
        ));
    }
    let mut slide_ids = String::new();
    let mut slide_rels = String::new();
    let mut slide_overrides = String::new();
    for index in 0..slides.len() {
        slide_ids.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
            256 + index,
            2 + index
        ));
        slide_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{}.xml\"/>",
            2 + index,
            index + 1
        ));
        slide_overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
            index + 1
        ));
    }
    let presentation = format!(
        "{header}<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{slide_ids}</p:sldIdLst></p:presentation>"
    );
    files.push(text_file("ppt/presentation.xml", presentation));
    files.push(text_file(
        "ppt/_rels/presentation.xml.rels",
        format!(
            "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>{slide_rels}</Relationships>"
        ),
    ));
    files.push(text_file(
        "ppt/slideMasters/slideMaster1.xml",
        format!(
            "{header}<p:sldMaster xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" bg1=\"lt1\" bg2=\"lt2\" folHlink=\"folHlink\" hlink=\"hlink\" tx1=\"dk1\" tx2=\"dk2\"/></p:sldMaster>"
        ),
    ));
    let mut chart_overrides = String::new();
    for chart in &charts {
        chart_overrides.push_str(&format!(
            "<Override PartName=\"/ppt/charts/{}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>",
            chart.file_name
        ));
    }
    files.push(text_file(
        "[Content_Types].xml",
        format!(
            "{header}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{PPTX_MIME}.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>{slide_overrides}{chart_overrides}</Types>"
        ),
    ));
    files.push(text_file(
        "_rels/.rels",
        format!(
            "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>"
        ),
    ));
    Exported {
        bytes: make_zip_stored(&files),
        mime: PPTX_MIME,
    }
}
