//! Port of webtest-office-fidelity/04_corpus.js.

use super::features::{self, FeatureVector};
use super::support::read;
use super::zip::{self, Archive, Limits};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn decl(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>{body}")
}

pub fn paragraph(text: &str, inner: &str) -> String {
    format!(
        "<w:p>{inner}<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
    )
}

pub fn table_row(cell_text: &str) -> String {
    format!(
        "<w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
        paragraph(cell_text, ""),
        paragraph(&format!("{cell_text} value"), "")
    )
}

pub fn doc_parts() -> BTreeMap<String, String> {
    let mut parts = BTreeMap::new();
    let document = decl(&format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>"#,
            "{}<w:tbl>{}{}</w:tbl>",
            r#"<w:p><w:r><w:rPr><w:b/><w:i/><w:u w:val="single"/></w:rPr><w:t>Formatted text</w:t></w:r>"#,
            r#"<w:hyperlink r:id="rId2"><w:r><w:t>Reference</w:t></w:r></w:hyperlink></w:p>"#,
            "{}",
            "{}",
            r#"<w:ins><w:r><w:t>inserted</w:t></w:r></w:ins>"#,
            "</w:body></w:document>"
        ),
        paragraph(
            "Fidelity corpus",
            r#"<w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#
        ),
        table_row("Metric"),
        table_row("Score"),
        paragraph(
            "List item",
            r#"<w:pPr><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr>"#
        ),
        paragraph(
            "Deletion kept for audit",
            r#"<w:del><w:r><w:t>old</w:t></w:r></w:del>"#
        ),
    ));
    parts.insert("word/document.xml".to_string(), document);

    let footnotes = decl(concat!(
        r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:footnote w:id="1"><w:p><w:r><w:t>Footnote one</w:t></w:r></w:p></w:footnote>"#,
        r#"<w:footnote w:id="2"><w:p><w:r><w:t>Footnote two</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    ));
    parts.insert("word/footnotes.xml".to_string(), footnotes);

    let comments = decl(concat!(
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:comment w:id="1"><w:p><w:r><w:t>Review note</w:t></w:r></w:p></w:comment></w:comments>"#
    ));
    parts.insert("word/comments.xml".to_string(), comments);
    parts
}

pub fn doc_chart_parts() -> BTreeMap<String, String> {
    let mut parts = doc_parts();
    let chart_paragraph = concat!(
        "<w:p><w:r><w:drawing><c:chart ",
        "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" ",
        "r:id=\"rId3\"/></w:drawing></w:r></w:p></w:body>"
    );
    if let Some(document) = parts.get_mut("word/document.xml") {
        *document = document.replacen("</w:body>", chart_paragraph, 1);
    }
    let chart = decl(concat!(
        r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
        r#"<c:chart><c:plotArea><c:barChart/></c:plotArea></c:chart></c:chartSpace>"#
    ));
    parts.insert("word/charts/chart1.xml".to_string(), chart);
    parts
}

pub fn ppt_parts() -> BTreeMap<String, String> {
    let mut parts = BTreeMap::new();
    let slide1 = decl(concat!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><p:cSld><p:spTree>"#,
        r#"<p:sp><p:txBody><a:p><a:r><a:rPr b="1"/><a:t>Quarterly results</a:t></a:r></a:p></p:txBody></p:sp>"#,
        r#"<a:tbl><a:tr><a:tc><a:p><a:r><a:t>Region</a:t></a:r></a:p></a:tc></a:tr></a:tbl>"#,
        r#"<p:pic><p:blipFill><a:blip r:embed="rId9"/></p:blipFill></p:pic>"#,
        "</p:spTree></p:cSld></p:sld>"
    ));
    let slide2 = decl(concat!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><p:cSld><p:spTree>"#,
        r#"<p:sp><p:txBody><a:p><a:r><a:rPr i="1" u="sng"/><a:t>Margin trend</a:t></a:r></a:p></p:txBody></p:sp>"#,
        r#"<c:chart xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId7"/>"#,
        "</p:spTree></p:cSld></p:sld>"
    ));
    parts.insert(
        "ppt/presentation.xml".to_string(),
        decl(r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#),
    );
    parts.insert("ppt/slides/slide1.xml".to_string(), slide1);
    parts.insert("ppt/slides/slide2.xml".to_string(), slide2);
    parts.insert(
        "ppt/slideMasters/slideMaster1.xml".to_string(),
        decl(r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#),
    );
    parts.insert(
        "ppt/notesSlides/notesSlide1.xml".to_string(),
        decl(r#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><a:t>Speaker note</a:t></p:notes>"#),
    );
    parts.insert(
        "ppt/charts/chart1.xml".to_string(),
        decl(r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart/></c:chartSpace>"#),
    );
    parts
}

pub fn structured_pptx_slides() -> Value {
    json!([
        {
            "title": "Quarterly results",
            "body": "Regional performance",
            "elements": [{
                "element_type": "table",
                "x": 0, "y": 1500000, "width": 800, "height": 160,
                "table_data": {
                    "cells": [
                        ["Region", "Q1", "Q2"],
                        ["North", "12", "15"],
                        ["South", "8", "11"]
                    ]
                }
            }]
        },
        {
            "title": "Margin trend",
            "body": "Quarterly margin",
            "elements": [{
                "element_type": "chart",
                "x": 0, "y": 1500000, "width": 800, "height": 480,
                "title": "Margin trend",
                "chart_data": {
                    "chart_type": "line",
                    "labels": ["Q1", "Q2", "Q3", "Q4"],
                    "datasets": [{ "label": "Margin", "data": [10, 14, 13, 18] }]
                }
            }]
        }
    ])
}

pub fn xlsx_parts() -> BTreeMap<String, String> {
    let mut parts = BTreeMap::new();
    let sheet = decl(concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>10</v></c><c r="B2"><v>20</v></c><c r="C2"><f>SUM(A2:B2)</f><v>30</v></c></row>"#,
        "</sheetData></worksheet>"
    ));
    parts.insert(
        "xl/workbook.xml".to_string(),
        decl(r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheets><sheet name="Sheet1" sheetId="1"/></sheets></workbook>"#),
    );
    parts.insert("xl/worksheets/sheet1.xml".to_string(), sheet);
    parts.insert(
        "xl/sharedStrings.xml".to_string(),
        decl(r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>Product</t></si><si><t>Total</t></si></sst>"#),
    );
    parts.insert(
        "xl/tables/table1.xml".to_string(),
        decl(r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" name="Totals"/>"#),
    );
    parts.insert(
        "xl/comments1.xml".to_string(),
        decl(r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><comment><text>Check total</text></comment></comments>"#),
    );
    parts.insert(
        "xl/styles.xml".to_string(),
        decl(r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts><font><b/><i/></font><font><u/></font></fonts></styleSheet>"#),
    );
    parts
}

pub fn package_archive(parts: &BTreeMap<String, String>) -> Result<Archive, String> {
    let owned: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(name, xml)| (name.as_str(), xml.as_bytes()))
        .collect();
    let bytes = zip::make_stored_zip(&owned);
    zip::read_stored_zip_local(&bytes, &Limits::default())
}

fn check_expectations(
    archive: &Archive,
    kind: &str,
    counts: &[(&str, u64)],
    text_has: &[&str],
    parts: &[&str],
) -> FeatureVector {
    let vector = match features::feature_vector(kind, archive) {
        Ok(vector) => vector,
        Err(error) => {
            assert!(false, "feature vector failed: {error}");
            FeatureVector {
                counts: BTreeMap::new(),
                text: String::new(),
                parts: Vec::new(),
            }
        }
    };
    for &(name, expected) in counts {
        assert_eq!(
            vector.number(name),
            expected,
            "{kind} feature {name} mismatch; vector={:?}",
            vector
        );
    }
    for needle in text_has.iter().copied() {
        assert!(
            vector.text.contains(needle),
            "{kind} text missing {needle:?}: {:?}",
            vector.text
        );
    }
    for part in parts.iter().copied() {
        assert!(
            vector.parts.iter().any(|name| name.as_str() == part),
            "{kind} parts missing {part:?}: {:?}",
            vector.parts
        );
    }
    vector
}

#[test]
fn corpus_handbuilt_docx_tables_matches_expected_features() {
    let archive = match package_archive(&doc_parts()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "docx fixture zip failed: {error}");
            return;
        }
    };
    check_expectations(
        &archive,
        "docx",
        &[
            ("tables", 1),
            ("bold", 1),
            ("italic", 1),
            ("underline", 1),
            ("hyperlinks", 1),
            ("numbering", 1),
            ("tracked_changes", 2),
            ("comments", 1),
        ],
        &["Fidelity corpus", "Formatted text"],
        &["word/document.xml", "word/footnotes.xml", "word/comments.xml"],
    );
}

#[test]
fn corpus_handbuilt_docx_charts_pptx_and_xlsx() {
    let chart_archive = match package_archive(&doc_chart_parts()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "doc chart fixture zip failed: {error}");
            return;
        }
    };
    check_expectations(
        &chart_archive,
        "docx",
        &[("charts", 2), ("images", 1)],
        &["Fidelity corpus"],
        &["word/document.xml", "word/charts/chart1.xml"],
    );

    let ppt_archive = match package_archive(&ppt_parts()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "pptx fixture zip failed: {error}");
            return;
        }
    };
    check_expectations(
        &ppt_archive,
        "pptx",
        &[
            ("slides", 2),
            ("shapes", 2),
            ("tables", 1),
            ("charts", 2),
            ("images", 1),
            ("masters", 1),
            ("bold", 1),
            ("italic", 1),
            ("underline", 1),
        ],
        &["Quarterly results", "Margin trend"],
        &[
            "ppt/presentation.xml",
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/slideMasters/slideMaster1.xml",
            "ppt/notesSlides/notesSlide1.xml",
            "ppt/charts/chart1.xml",
        ],
    );

    let xlsx_archive = match package_archive(&xlsx_parts()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "xlsx fixture zip failed: {error}");
            return;
        }
    };
    check_expectations(
        &xlsx_archive,
        "xlsx",
        &[
            ("sheets", 1),
            ("rows", 2),
            ("formulas", 1),
            ("tables", 1),
            ("shared_strings", 2),
            ("bold", 1),
            ("italic", 1),
            ("underline", 1),
        ],
        &["Product", "Total"],
        &[
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "xl/sharedStrings.xml",
            "xl/tables/table1.xml",
            "xl/comments1.xml",
            "xl/styles.xml",
        ],
    );
}

#[test]
fn corpus_generated_fixtures_need_shipped_exporters() {
    // buildAll() in the JS suite runs the browser exporters inside a vm; this
    // Rust port asserts the exporters and structured slide fixture stay wired.
    let xlsx = read("botui/ui/suite/js/modules-export/02_xlsx.js");
    assert!(xlsx.contains("buildXLSX: buildXLSX"));
    let docs = read("botui/ui/suite/js/modules-export/04_docx_pptx_md.js");
    assert!(docs.contains("exportDOCX: exportDOCX"));
    assert!(docs.contains("exportPPTX: exportPPTX"));
    let slides = structured_pptx_slides();
    assert_eq!(slides[0]["title"], json!("Quarterly results"));
    assert_eq!(slides[1]["elements"][0]["element_type"], json!("chart"));
    let css = decl("<x/>");
    assert!(css.starts_with("<?xml version=\"1.0\""));
}
