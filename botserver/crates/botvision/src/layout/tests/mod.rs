//! Unit tests for the layout parser (#3091).
//!
//! Everything here is offline and deterministic: no engine, no database, no
//! clock inside the blocks, so the JSON export is stable enough to assert.
//!
//! `sources` covers what is read from a file (PDF text layer, image headers,
//! rotation), `blocks` covers what is built from geometry (lines, blocks,
//! tables, formulas, reading order, outputs) and `engine` covers the OCR
//! answer and the end-to-end pipeline.

mod blocks;
mod engine;
mod sources;

use super::ocr::{EngineCell, EngineRegion};
use super::raw::{NormalizedPage, NormalizedWord};
use super::types::{BboxSource, Block, BlockKind, BoundingBox};

/// A word at a normalised position.
pub(super) fn word(
    text: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    font_ratio: f32,
) -> NormalizedWord {
    NormalizedWord {
        text: text.to_string(),
        bbox: BoundingBox::new(x, y, width, height),
        font_ratio,
        starts_line: false,
    }
}

/// A page of words.
pub(super) fn page(words: Vec<NormalizedWord>) -> NormalizedPage {
    NormalizedPage {
        page: 1,
        width: 600.0,
        height: 800.0,
        rotation_deg: 0,
        words,
        error: None,
    }
}

/// A plain text block at a position.
pub(super) fn block_text(text: &str, x: f32, y: f32, width: f32, height: f32) -> Block {
    Block {
        id: String::new(),
        kind: BlockKind::Text,
        text: text.to_string(),
        bbox: BoundingBox::new(x, y, width, height),
        reading_order: 0,
        confidence: 1.0,
        bbox_source: BboxSource::TextLayer,
        cells: None,
        latex: None,
    }
}

/// An engine region carrying only its page number and text.
pub(super) fn region(page: Option<u32>, text: &str) -> EngineRegion {
    EngineRegion {
        page,
        text: text.to_string(),
        bbox: None,
        label: None,
        confidence: None,
        cells: Vec::new(),
    }
}

/// An engine cell without a box.
pub(super) fn cell(row: u32, column: u32, text: &str) -> EngineCell {
    EngineCell {
        row,
        column,
        text: text.to_string(),
        bbox: None,
    }
}

/// Serialises objects into a classic-xref PDF, with extra trailer entries.
pub(super) fn build_pdf(objects: &[String], extra_trailer: &str) -> Vec<u8> {
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    let trailer = if extra_trailer.is_empty() {
        format!("/Root 1 0 R /Size {}", objects.len() + 1)
    } else {
        format!("/Root 1 0 R /Size {} {extra_trailer}", objects.len() + 1)
    };
    pdf.push_str(&format!(
        "trailer\n<< {trailer} >>\nstartxref\n{xref_offset}\n%%EOF\n"
    ));
    pdf.into_bytes()
}

/// A minimal, valid one-page PDF with a text layer.
pub(super) fn minimal_pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 20 150 Td ({text}) Tj ET");
    build_pdf(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_string(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ],
        "",
    )
}

/// A one-page PDF whose trailer declares an encryption dictionary.
pub(super) fn encrypted_pdf() -> Vec<u8> {
    build_pdf(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>".to_string(),
            "<< /Filter /Standard /V 1 /R 3 /P -1 \
             /O <0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20> \
             /U <0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20> >>"
                .to_string(),
        ],
        "/Encrypt 4 0 R",
    )
}

/// A PNG header.
pub(super) fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R',
    ];
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[0x08, 0x06, 0x00, 0x00, 0x00]);
    bytes
}
