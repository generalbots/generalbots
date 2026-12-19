use std::collections::BTreeMap;

use super::office_export::{build_xlsx, export_docx};
use super::office_pptx::{export_pptx, pptx_chart, pptx_slide, pptx_table};
use super::office_zip::{make_zip_stored, read_stored_zip_local, Archive, ZipOptions};

pub struct Fixture {
    pub id: &'static str,
    pub kind: &'static str,
    pub tags: &'static [&'static str],
    pub bytes: Vec<u8>,
    pub archive: Archive,
    pub parts: &'static [&'static str],
    pub counts: &'static [(&'static str, usize)],
    pub text_has: &'static [&'static str],
}

fn decl(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>{body}")
}

fn paragraph(text: &str, inner: &str) -> String {
    format!(
        "<w:p>{inner}<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
    )
}

fn table_row(cell: &str) -> String {
    format!(
        "<w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
        paragraph(cell, ""),
        paragraph(&format!("{cell} value"), "")
    )
}

fn doc_parts() -> Vec<(String, String)> {
    let document = decl(&format!(
        concat!(
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>",
            "{}{}{}{}{}{}</w:body></w:document>"
        ),
        paragraph(
            "Fidelity corpus",
            "<w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr>"
        ),
        format!(
            "<w:tbl>{}{}</w:tbl>",
            table_row("Metric"),
            table_row("Score")
        ),
        "<w:p><w:r><w:rPr><w:b/><w:i/><w:u w:val=\"single\"/></w:rPr><w:t>Formatted text</w:t></w:r><w:hyperlink r:id=\"rId2\"><w:r><w:t>Reference</w:t></w:r></w:hyperlink></w:p>",
        paragraph(
            "List item",
            "<w:pPr><w:numPr><w:ilvl w:val=\"0\"/></w:numPr></w:pPr>"
        ),
        paragraph(
            "Deletion kept for audit",
            "<w:del><w:r><w:t>old</w:t></w:r></w:del>"
        ),
        "<w:ins><w:r><w:t>inserted</w:t></w:r></w:ins>"
    ));
    let footnotes = decl(concat!(
        "<w:footnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        "<w:footnote w:id=\"1\"><w:p><w:r><w:t>Footnote one</w:t></w:r></w:p></w:footnote>",
        "<w:footnote w:id=\"2\"><w:p><w:r><w:t>Footnote two</w:t></w:r></w:p></w:footnote>",
        "</w:footnotes>"
    ));
    let comments = decl(concat!(
        "<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        "<w:comment w:id=\"1\"><w:p><w:r><w:t>Review note</w:t></w:r></w:p></w:comment></w:comments>"
    ));
    vec![
        ("word/document.xml".to_string(), document),
        ("word/footnotes.xml".to_string(), footnotes),
        ("word/comments.xml".to_string(), comments),
    ]
}

fn doc_chart_parts() -> Vec<(String, String)> {
    let mut parts = doc_parts();
    let chart_block = concat!(
        "<w:p><w:r><w:drawing><c:chart ",
        "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" ",
        "r:id=\"rId3\"/></w:drawing></w:r></w:p></w:body>"
    );
    for (name, content) in parts.iter_mut() {
        if name.as_str() == "word/document.xml" {
            *content = content.replace("</w:body>", chart_block);
        }
    }
    parts.push((
        "word/charts/chart1.xml".to_string(),
        decl(concat!(
            "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">",
            "<c:chart><c:plotArea><c:barChart/></c:plotArea></c:chart></c:chartSpace>"
        )),
    ));
    parts
}

fn ppt_parts() -> Vec<(String, String)> {
    let slide1 = decl(concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
        "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
        "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><p:cSld><p:spTree>",
        "<p:sp><p:txBody><a:p><a:r><a:rPr b=\"1\"/><a:t>Quarterly results</a:t></a:r></a:p></p:txBody></p:sp>",
        "<a:tbl><a:tr><a:tc><a:p><a:r><a:t>Region</a:t></a:r></a:p></a:tc></a:tr></a:tbl>",
        "<p:pic><p:blipFill><a:blip r:embed=\"rId9\"/></p:blipFill></p:pic>",
        "</p:spTree></p:cSld></p:sld>"
    ));
    let slide2 = decl(concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
        "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><p:cSld><p:spTree>",
        "<p:sp><p:txBody><a:p><a:r><a:rPr i=\"1\" u=\"sng\"/><a:t>Margin trend</a:t></a:r></a:p></p:txBody></p:sp>",
        "<c:chart xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rId7\"/>",
        "</p:spTree></p:cSld></p:sld>"
    ));
    vec![
        (
            "ppt/presentation.xml".to_string(),
            decl("<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>"),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide1),
        ("ppt/slides/slide2.xml".to_string(), slide2),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            decl("<p:sldMaster xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>"),
        ),
        (
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            decl("<p:notes xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><a:t>Speaker note</a:t></p:notes>"),
        ),
        (
            "ppt/charts/chart1.xml".to_string(),
            decl("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart/></c:chartSpace>"),
        ),
    ]
}

fn xlsx_parts() -> Vec<(String, String)> {
    let sheet = decl(concat!(
        "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
        "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c></row>",
        "<row r=\"2\"><c r=\"A2\"><v>10</v></c><c r=\"B2\"><v>20</v></c><c r=\"C2\"><f>SUM(A2:B2)</f><v>30</v></c></row>",
        "</sheetData></worksheet>"
    ));
    vec![
        (
            "xl/workbook.xml".to_string(),
            decl("<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\"/></sheets></workbook>"),
        ),
        ("xl/worksheets/sheet1.xml".to_string(), sheet),
        (
            "xl/sharedStrings.xml".to_string(),
            decl("<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>Product</t></si><si><t>Total</t></si></sst>"),
        ),
        (
            "xl/tables/table1.xml".to_string(),
            decl("<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" name=\"Totals\"/>"),
        ),
        (
            "xl/comments1.xml".to_string(),
            decl("<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><comment><text>Check total</text></comment></comments>"),
        ),
        (
            "xl/styles.xml".to_string(),
            decl("<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts><font><b/><i/></font><font><u/></font></fonts></styleSheet>"),
        ),
    ]
}

fn open_archive(bytes: &[u8]) -> Archive {
    match read_stored_zip_local(bytes, &ZipOptions::default()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "fixture archive: {error}");
            Archive {
                files: BTreeMap::new(),
                names: Vec::new(),
                entries: 0,
            }
        }
    }
}

fn from_files(
    id: &'static str,
    kind: &'static str,
    tags: &'static [&'static str],
    files: Vec<(String, String)>,
    parts: &'static [&'static str],
    counts: &'static [(&'static str, usize)],
    text_has: &'static [&'static str],
) -> Fixture {
    let zip_files: Vec<(String, Vec<u8>)> = files
        .into_iter()
        .map(|(name, content)| (name, content.into_bytes()))
        .collect();
    let bytes = make_zip_stored(&zip_files);
    let archive = open_archive(&bytes);
    Fixture {
        id,
        kind,
        tags,
        bytes,
        archive,
        parts,
        counts,
        text_has,
    }
}

fn from_generated(
    id: &'static str,
    kind: &'static str,
    tags: &'static [&'static str],
    bytes: Vec<u8>,
    parts: &'static [&'static str],
    counts: &'static [(&'static str, usize)],
    text_has: &'static [&'static str],
) -> Fixture {
    let archive = open_archive(&bytes);
    Fixture {
        id,
        kind,
        tags,
        bytes,
        archive,
        parts,
        counts,
        text_has,
    }
}

pub fn build_all() -> Vec<Fixture> {
    let xlsx = build_xlsx(&[
        vec!["Product".to_string(), "Qty".to_string(), "Price".to_string()],
        vec!["Widget".to_string(), "3".to_string(), "9.99".to_string()],
        vec!["Gadget".to_string(), "12".to_string(), "4.50".to_string()],
    ]);
    let docx = export_docx(&[
        ("h1", "Quarterly Report"),
        ("p", "Revenue increased year over year."),
        ("p", "Costs stayed flat."),
        ("li", "Next: regional review."),
    ]);
    let pptx_simple = export_pptx(&[
        pptx_slide("Q3 Results", "Revenue up 12%"),
        pptx_slide("Q4 Plan", "Expand to two regions"),
    ]);
    let mut structured = vec![
        pptx_slide("Quarterly results", "Regional performance"),
        pptx_slide("Margin trend", "Quarterly margin"),
    ];
    structured[0].elements.push(pptx_table(vec![
        vec!["Region".to_string(), "Q1".to_string(), "Q2".to_string()],
        vec!["North".to_string(), "12".to_string(), "15".to_string()],
        vec!["South".to_string(), "8".to_string(), "11".to_string()],
    ]));
    structured[1].elements.push(pptx_chart(
        "line",
        "Margin trend",
        vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string(), "Q4".to_string()],
        vec![("Margin".to_string(), vec![10.0, 14.0, 13.0, 18.0])],
    ));
    let pptx_table_chart = export_pptx(&structured);

    vec![
        from_generated(
            "gen-xlsx",
            "xlsx",
            &["sheets", "rows", "cells", "shared_strings"],
            xlsx.bytes,
            &["xl/workbook.xml", "xl/worksheets/sheet1.xml", "xl/sharedStrings.xml"],
            &[("sheets", 1), ("rows", 3)],
            &["Product"],
        ),
        from_generated(
            "gen-docx",
            "docx",
            &["paragraphs", "text"],
            docx.bytes,
            &["word/document.xml"],
            &[("paragraphs", 4)],
            &["Quarterly Report"],
        ),
        from_generated(
            "gen-pptx",
            "pptx",
            &["slides", "text"],
            pptx_simple.bytes,
            &["ppt/presentation.xml", "ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
            &[("slides", 2)],
            &["Q3 Results", "Q4 Plan"],
        ),
        from_generated(
            "gen-pptx-table-chart",
            "pptx",
            &["slides", "tables", "charts"],
            pptx_table_chart.bytes,
            &[
                "ppt/presentation.xml",
                "ppt/slides/slide1.xml",
                "ppt/slides/slide2.xml",
                "ppt/charts/chart1.xml",
            ],
            &[("slides", 2), ("tables", 1), ("charts", 2)],
            &["Quarterly results", "North"],
        ),
        from_files(
            "hb-docx-tables",
            "docx",
            &[
                "tables", "bold", "italic", "underline", "hyperlinks", "numbering",
                "tracked_changes", "comments",
            ],
            doc_parts(),
            &["word/document.xml", "word/footnotes.xml", "word/comments.xml"],
            &[
                ("tables", 1), ("bold", 1), ("italic", 1), ("underline", 1),
                ("hyperlinks", 1), ("numbering", 1), ("tracked_changes", 2),
                ("comments", 1),
            ],
            &["Fidelity corpus", "Formatted text"],
        ),
        from_files(
            "hb-docx-charts",
            "docx",
            &["charts", "images"],
            doc_chart_parts(),
            &["word/document.xml", "word/charts/chart1.xml"],
            &[("charts", 2), ("images", 1)],
            &["Fidelity corpus"],
        ),
        from_files(
            "hb-pptx-table-chart",
            "pptx",
            &[
                "slides", "shapes", "tables", "charts", "images", "masters", "bold",
                "italic", "underline",
            ],
            ppt_parts(),
            &[
                "ppt/presentation.xml", "ppt/slides/slide1.xml", "ppt/slides/slide2.xml",
                "ppt/slideMasters/slideMaster1.xml", "ppt/notesSlides/notesSlide1.xml",
                "ppt/charts/chart1.xml",
            ],
            &[
                ("slides", 2), ("shapes", 2), ("tables", 1), ("charts", 2),
                ("images", 1), ("masters", 1), ("bold", 1), ("italic", 1),
                ("underline", 1),
            ],
            &["Quarterly results", "Margin trend"],
        ),
        from_files(
            "hb-xlsx-formulas",
            "xlsx",
            &[
                "rows", "formulas", "tables", "comments", "shared_strings", "bold",
                "italic", "underline",
            ],
            xlsx_parts(),
            &[
                "xl/workbook.xml", "xl/worksheets/sheet1.xml", "xl/sharedStrings.xml",
                "xl/tables/table1.xml", "xl/comments1.xml", "xl/styles.xml",
            ],
            &[
                ("sheets", 1), ("rows", 2), ("formulas", 1), ("tables", 1),
                ("shared_strings", 2), ("bold", 1), ("italic", 1), ("underline", 1),
            ],
            &["Product", "Total"],
        ),
    ]
}

pub fn structured_export() -> Vec<u8> {
    let mut slides = vec![
        pptx_slide("Quarterly results", "Regional performance"),
        pptx_slide("Margin trend", "Quarterly margin"),
    ];
    slides[0].elements.push(pptx_table(vec![
        vec!["Region".to_string(), "Q1".to_string(), "Q2".to_string()],
        vec!["North".to_string(), "12".to_string(), "15".to_string()],
        vec!["South".to_string(), "8".to_string(), "11".to_string()],
    ]));
    slides[1].elements.push(pptx_chart(
        "line",
        "Margin trend",
        vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string(), "Q4".to_string()],
        vec![("Margin".to_string(), vec![10.0, 14.0, 13.0, 18.0])],
    ));
    export_pptx(&slides).bytes
}
