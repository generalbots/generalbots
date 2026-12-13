//! File builders used by the Paper export routes.
//!
//! Markdown/HTML/Text are written verbatim (or stripped) elsewhere. This module
//! adds the two formats Paper used to answer with an alert placeholder: a
//! package Word can open and a tagged-enough PDF a reader can open.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::utils::{html_escape, strip_markdown};

const PDF_WIDTH: f32 = 595.0;
const PDF_HEIGHT: f32 = 842.0;
const PDF_MARGIN: f32 = 56.0;
const PDF_LEADING: f32 = 16.0;
const PDF_FONT_SIZE: f32 = 12.0;
const PDF_MAX_LINES: usize = 45;

pub fn safe_component(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

pub fn export_name(title: &str, extension: &str) -> String {
    format!("{}.{}", safe_component(title), extension)
}

fn xml_escape(value: &str) -> String {
    html_escape(value)
}

/// Build a minimal, valid WordprocessingML package. Every non-empty source
/// line becomes one paragraph; the title is the first bold paragraph.
pub fn docx_bytes(title: &str, markdown: &str) -> Result<Vec<u8>, String> {
    let mut body = String::new();
    if !title.trim().is_empty() {
        body.push_str(&format!(
            "<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            xml_escape(title.trim())
        ));
    }
    let plain = strip_markdown(markdown);
    for line in plain.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        body.push_str(&format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            xml_escape(trimmed)
        ));
    }
    if body.is_empty() {
        body.push_str("<w:p/>");
    }

    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/>\
         </w:sectPr></w:body></w:document>"
    );

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
        </Types>";
    let relationships = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        </Relationships>";

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", relationships),
        ("word/document.xml", document.as_str()),
    ] {
        writer
            .start_file(name, options)
            .map_err(|error| format!("docx zip entry {name}: {error}"))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| format!("docx zip body {name}: {error}"))?;
    }
    let cursor = writer
        .finish()
        .map_err(|error| format!("docx zip finish: {error}"))?;
    Ok(cursor.into_inner())
}

fn pdf_text(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            ch if ch.is_ascii() && !ch.is_control() => out.push(ch),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_line(line: &str, width: usize) -> Vec<String> {
    if line.chars().count() <= width {
        return vec![line.to_string()];
    }
    let mut rows = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if candidate.chars().count() <= width || current.is_empty() {
            current = candidate;
        } else {
            rows.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

/// Build a one-column, Helvetica PDF from Markdown. Enough for a printable copy
/// of the note; layout-heavy formatting stays with the Docs PDF writer.
pub fn pdf_bytes(title: &str, markdown: &str) -> Vec<u8> {
    let mut lines: Vec<String> = Vec::new();
    if !title.trim().is_empty() {
        lines.push(title.trim().to_string());
        lines.push(String::new());
    }
    let plain = strip_markdown(markdown);
    for line in plain.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        lines.extend(wrap_line(trimmed, 88));
    }
    if lines.is_empty() {
        lines.push(String::new());
    }

    let pages: Vec<Vec<String>> = lines
        .chunks(PDF_MAX_LINES)
        .map(|chunk| chunk.to_vec())
        .collect();
    let page_count = pages.len().max(1);
    let first_page_object = 4;
    let content_objects: Vec<usize> = (0..page_count)
        .map(|index| first_page_object + index * 2 + 1)
        .collect();
    let page_objects: Vec<usize> = (0..page_count)
        .map(|index| first_page_object + index * 2)
        .collect();

    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    let kids = page_objects
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push(format!(
        "<< /Type /Pages /Kids [{kids}] /Count {page_count} >>"
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
    );

    for (index, page) in pages.iter().enumerate() {
        let mut stream = String::from("BT\n");
        stream.push_str(&format!("/F1 {PDF_FONT_SIZE} Tf\n"));
        stream.push_str(&format!(
            "{} TL\n{} {} Td\n",
            PDF_LEADING,
            PDF_MARGIN,
            PDF_HEIGHT - PDF_MARGIN
        ));
        for line in page {
            stream.push_str(&format!("({}) Tj\nT*\n", pdf_text(line)));
        }
        stream.push_str("ET\n");
        let content_id = content_objects[index];
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PDF_WIDTH} {PDF_HEIGHT}] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.as_bytes().len(),
            stream
        ));
    }

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, object));
    }
    let xref_at = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref_at
    ));
    pdf.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docx_is_a_zip_with_the_main_part() {
        let bytes = docx_bytes("Note", "Hello\n\nWorld").expect("docx");
        assert_eq!(&bytes[..2], b"PK");
        assert!(bytes.windows(4).any(|w| w == b"word"));
    }

    #[test]
    fn pdf_has_the_signature_and_escapes_parentheses() {
        let bytes = pdf_bytes("Note", "A (b) \\ c");
        assert_eq!(&bytes[..5], b"%PDF-");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("\\(b\\)"));
    }

    #[test]
    fn names_cannot_escape_the_exports_folder() {
        assert_eq!(safe_component("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(export_name("", "md"), "document.md");
    }
}
