//! #4203/#4206 — design-only table presets on imported DOCX tables must be
//! refused honestly (never reporting `preserved` while dropping paint) and
//! the explicit rebuilt copy must encode the preset faithfully.

use super::*;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const IMPORTED_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn imported_table_package() -> Result<(Vec<u8>, String), String> {
    let document_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {IMPORTED_NS}><w:body>"#,
            r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p>"#,
            r#"<w:tbl w:tblCaption="Imported &amp; styled">"#,
            r#"<w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
            r#"<w:tblW w:w="6000" w:type="dxa"/>"#,
            r#"<w:tblLayout w:type="fixed"/>"#,
            r#"<w:tblLook w:val="04A0" w:firstRow="1"/>"#,
            r#"<w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:insideV w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"</w:tblBorders></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:gridSpan w:val="2"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>kept</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge/></w:tcPr>"#,
            r#"<w:p/></w:tc><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl><w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#
        ),
        IMPORTED_NS = IMPORTED_NS
    );
    let seed = docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("seed")))
        .build();
    let mut cursor = Cursor::new(Vec::new());
    seed.pack(&mut cursor)
        .map_err(|error| format!("pack seed: {error}"))?;
    let seed = cursor.into_inner();
    let mut archive = ZipArchive::new(Cursor::new(seed)).map_err(|error| format!("zip: {error}"))?;
    let mut out = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut out);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|error| format!("entry: {error}"))?;
            let name = entry.name().map_err(|error| format!("name: {error}"))?.to_string();
            let mut content = Vec::new();
            entry
                .read_to_end(&mut content)
                .map_err(|error| format!("read {name}: {error}"))?;
            if name.ends_with('/') {
                continue;
            }
            writer
                .start_file(name.as_str(), options)
                .map_err(|error| format!("start {name}: {error}"))?;
            let bytes = if name == "word/document.xml" {
                document_xml.as_bytes()
            } else {
                content.as_slice()
            };
            writer
                .write_all(bytes)
                .map_err(|error| format!("write {name}: {error}"))?;
        }
        writer.finish().map_err(|error| format!("finish: {error}"))?;
    }
    let package = out.into_inner();
    let html = crate::storage_docx::convert_docx_to_html(&package)
        .map_err(|error| format!("import html: {error}"))?;
    Ok((package, html))
}

fn strip_inline_design_styles(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    while let Some(relative) = html[cursor..].find("style=\"") {
        let start = cursor + relative;
        out.push_str(&html[cursor..start + 7]);
        let value_start = start + 7;
        let Some(relative_end) = html[value_start..].find('"') else {
            out.push_str(&html[value_start..]);
            return out;
        };
        let value_end = value_start + relative_end;
        let kept: Vec<&str> = html[value_start..value_end]
            .split(';')
            .map(str::trim)
            .filter(|declaration| !declaration.is_empty())
            .filter(|declaration| {
                let property = declaration
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                property != "background"
                    && property != "background-color"
                    && property != "background-image"
                    && property != "border"
                    && (property == "border-collapse"
                        || property == "border-spacing"
                        || !property.starts_with("border-"))
            })
            .collect();
        out.push_str(&kept.join(";"));
        if !kept.is_empty() {
            out.push(';');
        }
        out.push('"');
        cursor = value_end + 1;
    }
    out.push_str(&html[cursor..]);
    out
}

fn accent_preset_html(html: &str) -> String {
    let stripped = html
        .replace("docs-cell-shade ", "")
        .replace("docs-cell-shade", "");
    let stripped = strip_inline_design_styles(&stripped);
    let styled = stripped.replace(
        r#"class="docs-table"#,
        r#"class="docs-table docs-tbl-style-accent"#,
    );
    styled.replacen(
        "<table ",
        r#"<table data-docs-tbl-style="accent" data-docs-tbl-borders="1" data-docs-tbl-banded="0" "#,
        1,
    )
}

#[test]
fn imported_word_table_design_presets_are_refused_instead_of_dropping_paint() -> Result<(), String> {
    let (original, html) = imported_table_package()?;
    // Applying a preset strips the imported direct cell borders/backgrounds
    // before adding the preset design classes/attributes.
    let variants = vec![
        accent_preset_html(&html),
        html.replace(
            r#"class="docs-table"#,
            r#"class="docs-table docs-tbl-style-dark"#,
        ),
        html.replacen(
            "<table ",
            r#"<table data-docs-tbl-banded="1" "#,
            1,
        ),
        html.replacen(
            "<table ",
            r#"<table data-docs-tbl-borders="0" "#,
            1,
        ),
        html.replacen(
            "<table ",
            r#"<table data-docs-tbl-repeat="0" "#,
            1,
        ),
    ];
    for edited_html in variants {
        assert_ne!(edited_html, html);
        let model = crate::storage_core::html_to_paragraphs(&edited_html);
        let outcome = patch_docx_with_content(&original, &model, &edited_html)
            .map_err(|error| error.code().to_string())?;
        assert!(
            !outcome.patched() && outcome.bytes.is_none(),
            "a design-only preset edit must refuse instead of reporting preserved"
        );
        assert_eq!(
            outcome.report.warnings,
            vec![DocxPatchWarning::TableStyleChange { table: 0 }]
        );
        assert_eq!(outcome.report.warning_codes(), "table_style_change");
    }
    Ok(())
}

#[test]
fn rebuilt_accent_preset_keeps_header_shading_and_borders_without_blue_or_nil() -> Result<(), String> {
    let (_original, html) = imported_table_package()?;
    let edited_html = accent_preset_html(&html);
    let rebuilt = crate::storage_docx::convert_html_to_docx("Table", &edited_html)
        .map_err(|error| format!("rebuild accent table: {error}"))?;
    let xml = crate::ooxml::main_document_xml(&rebuilt)
        .map_err(|error| format!("read rebuilt xml: {error}"))?;
    assert!(xml.contains("F28C28"), "accent borders/header fill written: {xml}");
    assert!(
        xml.matches(r#"w:fill="F28C28""#).count() >= 2,
        "header cells carry accent shading: {xml}"
    );
    assert!(!xml.contains("4472C4"), "default blue must not leak: {xml}");
    assert!(!xml.contains(r#"w:val="nil""#), "design cells must not get nil borders: {xml}");
    assert!(xml.contains("2C2C2C"), "accent header ink kept: {xml}");
    assert!(xml.contains("tblHeader"), "repeating header kept: {xml}");
    assert!(xml.contains("<w:t>Header</w:t>"), "cell text kept: {xml}");
    Ok(())
}
