use std::io::{Cursor, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Txt,
    Markdown,
    Csv,
    Docx,
    Pdf,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Markdown => "md",
            Self::Csv => "csv",
            Self::Docx => "docx",
            Self::Pdf => "pdf",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Txt => "text/plain; charset=utf-8",
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Csv => "text/csv; charset=utf-8",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Pdf => "application/pdf",
        }
    }
}

/// Parses the `format` query parameter. `None` defaults to plain text.
pub fn parse_format(raw: Option<&str>) -> Option<ExportFormat> {
    let value = raw.unwrap_or("txt").trim().to_ascii_lowercase();
    match value.as_str() {
        "" | "txt" | "text" => Some(ExportFormat::Txt),
        "md" | "markdown" => Some(ExportFormat::Markdown),
        "csv" => Some(ExportFormat::Csv),
        "docx" => Some(ExportFormat::Docx),
        "pdf" => Some(ExportFormat::Pdf),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct ExportDoc {
    pub title: String,
    pub content: String,
    pub kind: String,
    pub status: String,
    pub version: i64,
    pub updated_at: String,
}

pub(crate) fn csv_field(value: &str) -> String {
    if value.chars().any(|c| matches!(c, ',' | '"' | '\n' | '\r')) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn render_text(doc: &ExportDoc) -> String {
    let meta = format!(
        "Status: {} | Version: {} | Updated: {}",
        doc.status, doc.version, doc.updated_at
    );
    format!("{}\n{}\n\n{}\n", doc.title, meta, doc.content)
}

fn render_markdown(doc: &ExportDoc) -> String {
    format!(
        "# {}\n\n- **Kind:** {}\n- **Status:** {}\n- **Version:** {}\n- **Updated:** {}\n\n{}\n",
        doc.title, doc.kind, doc.status, doc.version, doc.updated_at, doc.content
    )
}

fn render_csv(doc: &ExportDoc) -> String {
    let mut out = String::from("title,kind,status,version,updated_at,content\n");
    out.push_str(&csv_field(&doc.title));
    out.push(',');
    out.push_str(&csv_field(&doc.kind));
    out.push(',');
    out.push_str(&csv_field(&doc.status));
    out.push(',');
    out.push_str(&doc.version.to_string());
    out.push(',');
    out.push_str(&csv_field(&doc.updated_at));
    out.push(',');
    out.push_str(&csv_field(&doc.content));
    out.push('\n');
    out
}

fn docx_paragraph(text: &str, bold: bool) -> String {
    let run_props = if bold {
        "<w:rPr><w:b/></w:rPr>"
    } else {
        ""
    };
    format!(
        "<w:p><w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
        run_props,
        xml_escape(text)
    )
}

fn render_docx(doc: &ExportDoc) -> Result<Vec<u8>, String> {
    let mut body = docx_paragraph(&doc.title, true);
    body.push_str(&docx_paragraph(
        &format!(
            "Status: {} | Version: {} | Updated: {}",
            doc.status, doc.version, doc.updated_at
        ),
        false,
    ));
    for line in doc.content.lines() {
        body.push_str(&docx_paragraph(line, false));
    }
    if doc.content.is_empty() {
        body.push_str(&docx_paragraph("", false));
    }
    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{}</w:body></w:document>",
        body
    );
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
        </Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        </Relationships>";

    let cursor = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(cursor);
    for (name, data) in [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", rels),
        ("word/document.xml", document_xml.as_str()),
    ] {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name, options)
            .map_err(|e| format!("docx entry {name}: {e}"))?;
        zip.write_all(data.as_bytes())
            .map_err(|e| format!("docx write {name}: {e}"))?;
    }
    let cursor = zip.finish().map_err(|e| format!("docx finish: {e}"))?;
    Ok(cursor.into_inner())
}

fn pdf_escape(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_pdf_lines(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        if raw.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in raw.split_whitespace() {
            if !current.is_empty() && current.chars().count() + word.chars().count() + 1 > width {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_pdf(doc: &ExportDoc) -> Vec<u8> {
    let mut lines = vec![
        doc.title.clone(),
        format!("Status: {} | Version: {} | Updated: {}", doc.status, doc.version, doc.updated_at),
        String::new(),
    ];
    lines.extend(wrap_pdf_lines(&doc.content, 88));
    let pages: Vec<Vec<String>> = lines.chunks(48).map(|chunk| chunk.to_vec()).collect();
    let pages = if pages.is_empty() {
        vec![vec![String::new()]]
    } else {
        pages
    };

    let mut objects: Vec<Vec<u8>> = Vec::new();
    let page_ids: Vec<usize> = (0..pages.len()).map(|i| 4 + i * 2).collect();
    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push(
        format!("<< /Type /Catalog /Pages 2 0 R >>").into_bytes(),
    );
    objects.push(
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes(),
    );
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());

    for (index, page_lines) in pages.iter().enumerate() {
        let page_id = 4 + index * 2;
        let content_id = page_id + 1;
        let page_object = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        );
        objects.push(page_object.into_bytes());
        let mut stream = String::from("BT\n/F1 11 Tf\n50 790 Td\n14 TL\n");
        for line in page_lines {
            stream.push('(');
            stream.push_str(&pdf_escape(line));
            stream.push_str(") Tj\nT*\n");
        }
        stream.push_str("ET");
        let stream_object = format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            stream.len(),
            stream
        );
        objects.push(stream_object.into_bytes());
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref_offset
        )
        .as_bytes(),
    );
    out
}

pub fn render_export(format: ExportFormat, doc: &ExportDoc) -> Result<Vec<u8>, String> {
    match format {
        ExportFormat::Txt => Ok(render_text(doc).into_bytes()),
        ExportFormat::Markdown => Ok(render_markdown(doc).into_bytes()),
        ExportFormat::Csv => Ok(render_csv(doc).into_bytes()),
        ExportFormat::Docx => render_docx(doc),
        ExportFormat::Pdf => Ok(render_pdf(doc)),
    }
}

/// Safe ASCII download name derived from the document title.
pub fn filename_slug(title: &str) -> String {
    let mut slug = String::new();
    let mut previous_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            previous_dash = false;
        } else if !previous_dash && !slug.is_empty() {
            slug.push('-');
            previous_dash = true;
        }
        if slug.len() >= 60 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "minutes".to_string()
    } else {
        trimmed
    }
}


#[cfg(test)]
#[path = "export_render_tests.rs"]
mod export_render_tests;
