//! Synthetic OOXML fixtures for table import (offline unit tests).

use std::io::{Cursor, Read, Write};

use docx_rs::{Docx, Paragraph, Run};

use super::{build_layout, parse_docx_table_import, DocxTableImport, VerticalMerge};

mod audit;
mod computed_grid_tests;

const THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Test">
<a:themeElements><a:clrScheme name="Test">
<a:dk1><a:srgbClr val="111111"/></a:dk1>
<a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
<a:dk2><a:srgbClr val="222222"/></a:dk2>
<a:lt2><a:srgbClr val="EEEEEE"/></a:lt2>
<a:accent1><a:srgbClr val="4472C4"/></a:accent1>
</a:clrScheme></a:themeElements></a:theme>"#;

const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="table" w:default="1" w:styleId="TableNormal">
<w:name w:val="Normal Table"/>
<w:tblPr><w:tblCellMar>
<w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/>
<w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/>
</w:tblCellMar></w:tblPr>
</w:style>
<w:style w:type="table" w:styleId="BaseLedger">
<w:name w:val="Base Ledger"/>
<w:tblPr>
<w:tblBorders>
<w:insideH w:val="single" w:sz="4" w:space="0" w:color="112233"/>
<w:insideV w:val="single" w:sz="4" w:space="0" w:color="112233"/>
</w:tblBorders>
<w:tblCellMar>
<w:top w:w="100" w:type="dxa"/><w:left w:w="200" w:type="dxa"/>
<w:bottom w:w="100" w:type="dxa"/><w:right w:w="200" w:type="dxa"/>
</w:tblCellMar>
</w:tblPr>
<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="FAFAFA"/></w:tcPr>
<w:rPr><w:rFonts w:ascii="Aptos"/><w:color w:val="111111"/></w:rPr>
</w:style>
<w:style w:type="table" w:styleId="LedgerStyle">
<w:name w:val="Ledger"/>
<w:basedOn w:val="BaseLedger"/>
<w:tblPr>
<w:tblBorders>
<w:top w:val="single" w:sz="8" w:space="0" w:color="445566"/>
<w:bottom w:val="single" w:sz="8" w:space="0" w:color="445566"/>
</w:tblBorders>
<w:tblStyleRowBandSize w:val="1"/>
</w:tblPr>
<w:tblStylePr w:type="firstRow">
<w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="000000"
w:themeFill="accent1" w:themeFillTint="33"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="band1Horz">
<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="lastRow">
<w:rPr><w:b/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="FFF2CC"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="firstCol"><w:rPr><w:i/></w:rPr></w:tblStylePr>
</w:style>
</w:styles>"#;

fn styled_document_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body><w:tbl w:tblCaption="Quarterly &amp; totals" w:tblDescription="Grouped ledger">
<w:tblPr>
<w:tblStyle w:val="LedgerStyle"/>
<w:tblW w:w="6000" w:type="dxa"/>
<w:tblLayout w:type="fixed"/>
<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="1" w:firstColumn="1"
 w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>
</w:tblPr>
<w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="2000"/><w:gridCol w:w="3000"/></w:tblGrid>
<w:tr>
<w:trPr><w:tblHeader/></w:trPr>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>
<w:p><w:r><w:t>Group</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc>
</w:tr>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>
<w:tcBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="00AA00"/></w:tcBorders>
<w:shd w:val="clear" w:color="auto" w:fill="FF0000"/>
<w:vAlign w:val="center"/>
<w:tcMar><w:top w:w="40" w:type="dxa"/></w:tcMar>
</w:tcPr>
<w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>Override</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Beta</w:t></w:r></w:p></w:tc>
</w:tr>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:vMerge w:val="restart"/></w:tcPr>
<w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>C1</w:t></w:r></w:p></w:tc>
</w:tr>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:vMerge/></w:tcPr>
<w:p/></w:tc>
<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>B2</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>C2</w:t></w:r></w:p></w:tc>
</w:tr>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="3"/></w:tcPr>
<w:p><w:r><w:t>Total</w:t></w:r></w:p></w:tc>
</w:tr>
</w:tbl></w:body></w:document>"#
        .to_string()
}

fn borderless_document_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body><w:tbl w:tblCaption="Layout">
<w:tblPr>
<w:tblW w:w="5000" w:type="pct"/>
<w:tblpPr w:leftFromText="180" w:rightFromText="180"/>
<w:tblBorders>
<w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/>
<w:right w:val="nil"/><w:insideH w:val="nil"/><w:insideV w:val="nil"/>
</w:tblBorders>
<w:tblLayout w:type="auto"/>
</w:tblPr>
<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Outer</w:t></w:r></w:p>
<w:tbl>
<w:tblPr><w:tblW w:w="3000" w:type="dxa"/>
<w:tblBorders>
<w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/>
<w:right w:val="nil"/><w:insideH w:val="nil"/><w:insideV w:val="nil"/>
</w:tblBorders></w:tblPr>
<w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/></w:tblGrid>
<w:tr>
<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Inner A</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p/></w:tc>
</w:tr>
</w:tbl>
</w:tc>
<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>
<w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc>
</w:tr>
</w:tbl></w:body></w:document>"#
        .to_string()
}

fn package(document_xml: &str, styles_xml: &str, theme_xml: &str) -> Vec<u8> {
    let seed = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("seed")))
        .build();
    let mut cursor = Cursor::new(Vec::new());
    seed.pack(&mut cursor).expect("pack seed document");
    let seed = cursor.into_inner();
    let mut archive = zip::ZipArchive::new(Cursor::new(seed)).expect("open seed archive");
    let mut out = Cursor::new(Vec::new());
    let mut seen_styles = false;
    let mut seen_theme = false;
    {
        let mut writer = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).expect("read seed entry");
            let name = entry.name().expect("entry name").to_string();
            let mut content = Vec::new();
            entry.read_to_end(&mut content).expect("buffer seed entry");
            let replacement = match name.as_str() {
                "word/document.xml" => Some(document_xml.as_bytes()),
                "word/styles.xml" => {
                    seen_styles = true;
                    Some(styles_xml.as_bytes())
                }
                "word/theme/theme1.xml" => {
                    seen_theme = true;
                    Some(theme_xml.as_bytes())
                }
                _ => None,
            };
            if name.ends_with('/') {
                continue;
            }
            writer
                .start_file(name.as_str(), options)
                .expect("copy seed entry");
            writer
                .write_all(replacement.unwrap_or(content.as_slice()))
                .expect("write seed entry");
        }
        if !seen_styles {
            writer
                .start_file("word/styles.xml", options)
                .expect("add styles part");
            writer
                .write_all(styles_xml.as_bytes())
                .expect("write styles part");
        }
        if !seen_theme {
            writer
                .start_file("word/theme/theme1.xml", options)
                .expect("add theme part");
            writer
                .write_all(theme_xml.as_bytes())
                .expect("write theme part");
        }
        writer.finish().expect("finish fixture package");
    }
    out.into_inner()
}

fn styled_import() -> DocxTableImport {
    parse_docx_table_import(&package(
        &styled_document_xml(),
        STYLES_XML,
        THEME_XML,
    ))
}

#[test]
fn table_style_inheritance_and_conditional_formatting_resolve() {
    let import = styled_import();
    assert_eq!(import.tables.len(), 1);
    let table = &import.tables[0];
    assert_eq!(table.grid, vec![1000, 2000, 3000]);
    assert!(table.rows[0].header);
    assert_eq!(table.rows[0].cells[0].grid_span, 2);
    assert_eq!(table.rows[2].cells[0].v_merge, Some(VerticalMerge::Restart));
    assert_eq!(table.rows[3].cells[0].v_merge, Some(VerticalMerge::Continue));

    let layout = build_layout(table, &import.styles);
    assert!(layout.table_open.contains("data-docs-tbl-repeat=\"1\""));
    assert!(layout.table_open.contains("data-table-style=\"LedgerStyle\""));
    assert!(layout.table_open.contains("data-width=\"6000\""));
    assert!(layout.table_open.contains("data-grid=\"1000 2000 3000\""));
    assert!(layout.table_open.contains("<colgroup>"));
    assert!(layout.table_open.contains("data-twips=\"3000\""));
    assert!(layout
        .table_open
        .contains("aria-label=\"Quarterly &amp; totals\""));
    assert_eq!(layout.header_rows, 1);

    let header = &layout.rows[0];
    assert!(header.open.contains("data-tbl-header=\"1\""));
    assert_eq!(header.cells.len(), 2);
    let group = &header.cells[0].open;
    assert!(group.starts_with("<th"));
    assert!(group.contains("colspan=\"2\""));
    assert!(group.contains("scope=\"colgroup\""));
    assert!(group.contains("background-color:#D9E2F3"));
    assert!(group.contains("color:#FFFFFF"));
    assert!(group.contains("font-weight:bold"));
    assert!(group.contains("#445566"));
    assert!(group.contains("padding-left:13.33px"));
    assert!(
        group.contains(r#"data-docx-direct="width""#),
        "inherited header shading/bold/padding are not frozen as direct cell edits: {group}"
    );
    assert!(!group.contains("shading"), "derived formatting is not marked authored");
    assert!(layout.table_open.contains("data-docx-direct="));

    let body = &layout.rows[1];
    let first = &body.cells[0].open;
    assert!(first.contains("background-color:#D9E2F3"));
    assert!(first.contains("font-style:italic"));
    let override_cell = &body.cells[1].open;
    assert!(override_cell.contains("background-color:#FF0000"));
    assert!(override_cell.contains("#00AA00"));
    assert!(override_cell.contains("vertical-align:middle"));
    assert!(override_cell.contains("padding-top:2.67px"));
    assert!(override_cell.contains("text-align:right"));
    assert!(
        override_cell.contains("data-docx-direct=\"width shading borders margins verticalAlign textAlign\""),
        "authored cell overrides carry their direct property list: {override_cell}"
    );

    let merged = &layout.rows[2].cells[0].open;
    assert!(merged.contains("rowspan=\"2\""));
    assert!(merged.contains("data-vmerge=\"restart\""));
    assert!(layout.rows[3].cells[0].continuation);
    assert!(!layout.rows[3].cells[1].continuation);

    let total = &layout.rows[4].cells[0].open;
    assert!(total.contains("colspan=\"3\""));
    assert!(total.contains("background-color:#FFF2CC"));
}

#[test]
fn borderless_layout_table_keeps_percentage_width_nested_table_and_note() {
    let bytes = package(&borderless_document_xml(), STYLES_XML, THEME_XML);
    let import = parse_docx_table_import(&bytes);
    assert_eq!(import.tables.len(), 1);
    assert_eq!(import.tables[0].rows[0].cells[0].nested_tables.len(), 1);
    let refs = import.table_refs();
    assert_eq!(refs.len(), 2);

    let layout = build_layout(&import.tables[0], &import.styles);
    assert!(layout.table_open.contains("docs-tbl-noborders"));
    assert!(layout.table_open.contains("data-width-type=\"pct\""));
    assert!(layout.table_open.contains("data-width=\"5000\""));
    assert!(layout.table_open.contains("width:100%"));
    assert!(layout.table_open.contains("data-docx-compat=\"tblpPr\""));
    assert!(layout.compatibility_note.is_some());

    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture");
    assert_eq!(html.matches("<table").count(), 2);
    assert!(html.contains("<p>Outer</p>"));
    assert!(html.contains("<p>Inner A</p>"));
    assert!(html.contains("<p>Right</p>"));
    assert!(html.contains("<p><br></p>"));
    assert!(html.contains("gb-docx-compat-note"));
    assert!(!html.contains("#ccc"));
    assert!(html.contains("border-top:none;"));
    let paragraphs = crate::storage_core::html_to_paragraphs(&html);
    assert!(paragraphs.iter().any(|text| text == "Inner A"));
    assert!(!paragraphs.iter().any(|text| text == "Layout"));
    assert!(!paragraphs
        .iter()
        .any(|text| text.contains("not fully supported")));
}

#[tokio::test]
async fn paragraph_open_path_uses_the_same_table_html() {
    let bytes = package(&borderless_document_xml(), STYLES_XML, THEME_XML);
    let document = crate::storage_core::load_docx_from_bytes(&bytes, "tester", "tables.docx")
        .await
        .expect("load document");
    assert!(document.content.contains("<table"));
    assert!(document.content.contains("data-grid=\"3000 3000\""));
    assert!(document.content.contains("Inner A"));
}
