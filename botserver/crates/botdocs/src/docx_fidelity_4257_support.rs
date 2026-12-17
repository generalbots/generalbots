//! #4257 — shared fixtures and ZIP helpers for the DOCX fidelity tests.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::docx_fidelity::source::parse_source_paragraph;

pub(super) const COMPANION_DOC: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.document.xml");
pub(super) const COMPANION_HEADER: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.header.xml");
pub(super) const COMPANION_FOOTER: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.footer.xml");
pub(super) const COMPANION_FOOTNOTES: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.footnotes.xml");
pub(super) const COMPANION_ENDNOTES: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.endnotes.xml");
pub(super) const COMPANION_RELS: &str =
    include_str!("../tests/fixtures/docx_fidelity/field_codes_companion.rels.xml");
pub(super) const LARGE_DOC: &str =
    include_str!("../tests/fixtures/docx_fidelity/form_footnotes_equivalent.document.xml");
pub(super) const LARGE_FOOTNOTES: &str =
    include_str!("../tests/fixtures/docx_fidelity/form_footnotes_equivalent.footnotes.xml");
pub(super) const LARGE_RELS: &str =
    include_str!("../tests/fixtures/docx_fidelity/form_footnotes_equivalent.rels.xml");

pub(super) fn package(parts: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in parts {
        writer
            .start_file(*name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    let cursor = writer.finish().map_err(|error| format!("finish: {error}"))?;
    Ok(cursor.into_inner())
}

pub(super) fn part_bytes(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|error| format!("zip: {error}"))?;
    let mut file = archive
        .by_name(name)
        .map_err(|error| format!("{name}: {error}"))?;
    let mut content = Vec::new();
    file.read_to_end(&mut content)
        .map_err(|error| format!("read {name}: {error}"))?;
    Ok(content)
}

pub(super) fn document_xml(bytes: &[u8]) -> Result<String, String> {
    let content = part_bytes(bytes, "word/document.xml")?;
    String::from_utf8(content).map_err(|error| format!("document.xml utf8: {error}"))
}

pub(super) fn model_from(xml: &str) -> Vec<String> {
    crate::docx_patch::scan_paragraphs(xml)
        .iter()
        .map(|span| parse_source_paragraph(xml, span.start, span.end).display_text)
        .collect()
}

pub(super) fn companion_parts() -> Vec<(&'static str, &'static str)> {
    vec![
        ("[Content_Types].xml", "<Types/>"),
        ("word/document.xml", COMPANION_DOC),
        ("word/_rels/document.xml.rels", COMPANION_RELS),
        ("word/header1.xml", COMPANION_HEADER),
        ("word/footer1.xml", COMPANION_FOOTER),
        ("word/footnotes.xml", COMPANION_FOOTNOTES),
        ("word/endnotes.xml", COMPANION_ENDNOTES),
    ]
}

pub(super) fn large_parts<'a>(xml: &'a str) -> Vec<(&'static str, &'a str)> {
    vec![
        ("[Content_Types].xml", "<Types/>"),
        ("word/document.xml", xml),
        ("word/_rels/document.xml.rels", LARGE_RELS),
        ("word/footnotes.xml", LARGE_FOOTNOTES),
    ]
}
