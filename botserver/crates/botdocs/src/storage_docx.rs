use std::collections::HashMap;
use std::io::Cursor;

use base64::Engine as _;
use docx_rs::*;

use crate::storage_core::escape_html;

/// Largest image inlined into the editor HTML. Bigger payloads would make the
/// converted document several megabytes and the editor sluggish.
const MAX_INLINE_IMAGE_BYTES: usize = 2 * 1024 * 1024;

fn image_mime(name: &str) -> Option<&'static str> {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// Relationship id → data URI for the images embedded in the package.
///
/// The converter used to drop `<w:drawing>` runs entirely, so a generated
/// .docx opened in Docs showed the text but none of its pictures (#2184).
fn document_images(docx: &Docx) -> HashMap<String, String> {
    let mut images = HashMap::new();
    for (id, path, image, _preview) in &docx.images {
        let Some(mime) = image_mime(path) else {
            continue;
        };
        let bytes = &image.0;
        if bytes.is_empty() || bytes.len() > MAX_INLINE_IMAGE_BYTES {
            continue;
        }
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        images.insert(id.clone(), format!("data:{mime};base64,{encoded}"));
    }
    images
}

/// Document-level marker for `<w:br w:type="page"/>`. The DOCX preview splits
/// the converted document on it and starts a new page there.
pub const PAGE_BREAK_MARKER: &str = r#"<div class="gb-doc-page-break"></div>"#;

/// Whether a `<w:br>` ends the page.
///
/// `docx_rs::Break` keeps `break_type` private and exposes it only through its
/// `Serialize` impl (`{"breakType":"page"}`), so that is what we read.
fn is_page_break(br: &docx_rs::Break) -> bool {
    serde_json::to_string(br)
        .map(|json| json.contains(r#""breakType":"page""#))
        .unwrap_or(false)
}

/// Renders one run's text with its emphasis and line-break children. Used by
/// both paragraphs and hyperlinks because docx-rs nests runs inside links.
fn run_html(run: &Run, images: &HashMap<String, String>) -> String {
    let mut run_text = String::new();
    let is_bold = run.run_property.bold.is_some();
    let is_italic = run.run_property.italic.is_some();
    let is_underline = run.run_property.underline.is_some();
    for child in &run.children {
        match child {
            RunChild::Text(text) => run_text.push_str(&escape_html(&text.text)),
            // A page break must survive the conversion: without it a two-page
            // document renders as one endless page in the preview, which is
            // exactly what a reader sees as "only one page" (#2150).
            RunChild::Break(br) if is_page_break(br) => run_text.push_str(PAGE_BREAK_MARKER),
            RunChild::Break(_) => run_text.push_str("<br>"),
            RunChild::Tab(_) => run_text.push_str("&nbsp;&nbsp;&nbsp;&nbsp;"),
            // #2184 — an embedded picture keeps its place in the document
            // instead of being dropped by the converter.
            RunChild::Drawing(drawing) => {
                if let Some(DrawingData::Pic(pic)) = &drawing.data {
                    if let Some(uri) = images.get(&pic.id) {
                        run_text.push_str(&format!(
                            r#"<figure class="gb-doc-image"><img src="{uri}" alt="embedded image"/></figure>"#
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    if run_text.is_empty() {
        return run_text;
    }
    if is_bold {
        run_text = format!("<strong>{run_text}</strong>");
    }
    if is_italic {
        run_text = format!("<em>{run_text}</em>");
    }
    if is_underline {
        run_text = format!("<u>{run_text}</u>");
    }
    run_text
}

/// Wraps one paragraph's inline HTML, hoisting any page break out of the
/// paragraph so the marker is always a sibling of the block elements around it
/// (a marker left inside `<p>` would split the tag across two pages).
fn push_paragraph(html: &mut String, para_html: &str, heading: Option<u8>) {
    let mut rest = para_html;
    while let Some(index) = rest.find(PAGE_BREAK_MARKER) {
        let (before, after) = rest.split_at(index);
        html.push_str(&paragraph_tag(before, heading));
        html.push_str(PAGE_BREAK_MARKER);
        rest = &after[PAGE_BREAK_MARKER.len()..];
    }
    html.push_str(&paragraph_tag(rest, heading));
}

fn paragraph_tag(inner: &str, heading: Option<u8>) -> String {
    if inner.is_empty() {
        return String::new();
    }
    match heading {
        Some(level) if (1..=6).contains(&level) => format!("<h{level}>{inner}</h{level}>"),
        _ => format!("<p>{inner}</p>"),
    }
}

/// Heading level of a paragraph, when its style is a heading or the title.
fn heading_level(para: &Paragraph) -> Option<u8> {
    let style_id = para.property.style.as_ref()?.val.to_lowercase();
    if !(style_id.starts_with("heading") || style_id.starts_with("title")) {
        return None;
    }
    let level = style_id
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(1);
    Some(if level == 0 { 1 } else { level })
}

/// One paragraph's inline HTML: its runs and hyperlink labels, in order.
/// Shared by body paragraphs and table-cell paragraphs so both keep emphasis,
/// links, images and explicit line breaks.
fn paragraph_inner_html(para: &Paragraph, images: &HashMap<String, String>) -> String {
    let mut inner = String::new();
    for content in &para.children {
        match content {
            ParagraphChild::Run(run) => inner.push_str(&run_html(run, images)),
            // Hyperlink labels are user text: dropping them deleted link text
            // from opened/imported documents.
            ParagraphChild::Hyperlink(link) => {
                for child in &link.children {
                    if let ParagraphChild::Run(run) = child {
                        inner.push_str(&run_html(run, images));
                    }
                }
            }
            _ => {}
        }
    }
    inner
}

/// Full block HTML for one paragraph, body or table cell. `extra_inner` carries
/// content appended after the runs (the paragraph's equations). An empty
/// paragraph is kept as its own block so its spacing does not collapse.
fn paragraph_block_html(
    para: &Paragraph,
    images: &HashMap<String, String>,
    extra_inner: &str,
) -> String {
    let inner = format!("{}{}", paragraph_inner_html(para, images), extra_inner);
    let heading = heading_level(para);
    let mut html = String::new();
    push_paragraph(&mut html, &inner, heading);
    if html.is_empty() {
        html.push_str("<p><br></p>");
    }
    html
}

/// Renders a table with one `<p>` per cell paragraph. Cells used to append the
/// runs of every paragraph straight into the `<td>`, so a résumé cell holding a
/// job title, dates and a description became one run of text with the paragraph
/// boundaries gone (#3811). Nested tables keep their own rows instead of being
/// dropped, so the editor's paragraph list still matches `word/document.xml`.
fn push_table_html(html: &mut String, table: &Table, images: &HashMap<String, String>) {
    html.push_str("<table style=\"border-collapse:collapse;width:100%\">");
    for row in &table.rows {
        let TableChild::TableRow(tr) = row;
        html.push_str("<tr>");
        for cell in &tr.cells {
            let TableRowChild::TableCell(tc) = cell;
            html.push_str(
                "<td style=\"border:1px solid #ccc;padding:8px;vertical-align:top;overflow-wrap:anywhere\">",
            );
            for content in &tc.children {
                match content {
                    TableCellContent::Paragraph(para) => {
                        html.push_str(&paragraph_block_html(para, images, ""));
                    }
                    TableCellContent::Table(nested) => push_table_html(html, nested, images),
                    TableCellContent::StructuredDataTag(tag) => {
                        push_data_tag_html(html, tag, images);
                    }
                    _ => {}
                }
            }
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
}

/// Paragraphs wrapped in a structured document tag keep their own blocks too.
fn push_data_tag_html(
    html: &mut String,
    tag: &StructuredDataTag,
    images: &HashMap<String, String>,
) {
    for child in &tag.children {
        match child {
            StructuredDataTagChild::Paragraph(para) => {
                html.push_str(&paragraph_block_html(para, images, ""));
            }
            StructuredDataTagChild::Table(table) => push_table_html(html, table, images),
            StructuredDataTagChild::StructuredDataTag(nested) => {
                push_data_tag_html(html, nested, images);
            }
            _ => {}
        }
    }
}

pub fn convert_docx_to_html(bytes: &[u8]) -> Result<String, String> {
    let docx = docx_rs::read_docx(bytes).map_err(|e| format!("Failed to parse DOCX: {e}"))?;
    let images = document_images(&docx);
    // docx-rs does not model OMML at all, so equations are read from the raw
    // part and appended to their paragraph here. This is the *fallback* path
    // (`load_docx_preserving` normally wins); the ordered importer is
    // `math_omml::paragraph_inline_html`.
    let paragraph_math = crate::ooxml::main_document_xml(bytes)
        .map(|xml| crate::math_omml::document_paragraph_math(&xml))
        .unwrap_or_default();
    let mut paragraph_index = 0usize;

    let mut html = String::new();

    for child in docx.document.children {
        match child {
            DocumentChild::Paragraph(para) => {
                let blocks = paragraph_math.get(paragraph_index);
                let mut extra_inner = String::new();
                if let Some(blocks) = blocks {
                    for block in blocks {
                        extra_inner.push_str(&block.span_html());
                    }
                }
                paragraph_index += 1;
                html.push_str(&paragraph_block_html(&para, &images, &extra_inner));
            }
            DocumentChild::Table(table) => push_table_html(&mut html, &table, &images),
            // A structured document tag keeps its paragraphs as blocks.
            DocumentChild::StructuredDataTag(tag) => push_data_tag_html(&mut html, &tag, &images),
            // A generated table of contents is plain text for the editor.
            DocumentChild::TableOfContents(toc) => {
                html.push_str("<div class=\"gb-docx-toc\">");
                for item in &toc.items {
                    if !item.text.trim().is_empty() {
                        html.push_str(&format!("<p>{}</p>", escape_html(&item.text)));
                    }
                }
                html.push_str("</div>");
            }
            _ => {}
        }
    }

    Ok(html)
}

pub fn convert_html_to_docx(title: &str, html_content: &str) -> Result<Vec<u8>, String> {
    let (body, header_text, footer_text) =
        crate::storage_docx_hf::extract_header_footer_zones(html_content);
    let page_start = crate::storage_docx_hf::extract_page_start(html_content);
    let mut docx = Docx::new();

    if !title.is_empty() {
        let title_para = Paragraph::new().add_run(Run::new().add_text(title).bold().size(48));
        docx = docx.add_paragraph(title_para);
        docx = docx.add_paragraph(Paragraph::new());
    }

    let parsed = crate::storage_core::parse_html_with_math(&body);
    let mut math_index = 0usize;
    for para_data in parsed.paragraphs {
        let runs = crate::math_docx::runs_with_math(&para_data.text, &mut math_index);
        let mut paragraph = Paragraph::new();
        match para_data.style.as_str() {
            "h1" => {
                paragraph = paragraph.style("Heading1");
                for run in runs {
                    paragraph = paragraph.add_run(run.bold().size(32));
                }
            }
            "h2" => {
                paragraph = paragraph.style("Heading2");
                for run in runs {
                    paragraph = paragraph.add_run(run.bold().size(28));
                }
            }
            "h3" => {
                paragraph = paragraph.style("Heading3");
                for run in runs {
                    paragraph = paragraph.add_run(run.bold().size(24));
                }
            }
            "li" => {
                paragraph = paragraph.add_run(Run::new().add_text("• "));
                for run in runs {
                    paragraph = paragraph.add_run(run);
                }
            }
            "blockquote" => {
                paragraph = paragraph.indent(Some(720), None, None, None);
                for run in runs {
                    paragraph = paragraph.add_run(run.italic());
                }
            }
            "code" => {
                for run in runs {
                    paragraph = paragraph.add_run(
                        run.fonts(RunFonts::new().ascii("Courier New")),
                    );
                }
            }
            _ => {
                for mut run in runs {
                    if para_data.bold {
                        run = run.bold();
                    }
                    if para_data.italic {
                        run = run.italic();
                    }
                    if para_data.underline {
                        run = run.underline("single");
                    }
                    paragraph = paragraph.add_run(run);
                }
            }
        }
        docx = docx.add_paragraph(paragraph);
    }

    docx = crate::storage_docx_hf::apply_docx_header_footer(
        docx,
        header_text,
        footer_text,
        page_start,
    );

    let mut buf = Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buf)
        .map_err(|e| format!("Failed to build DOCX: {e}"))?;
    // #3195 — each equation left a placeholder run; swap it for the OMML.
    crate::math_docx::inject_math_into_docx(&buf.into_inner(), &parsed.math)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2150 — a page break must survive the conversion as a document-level
    /// boundary, never as a plain `<br>` (which renders one endless page).
    #[test]
    fn page_break_is_hoisted_out_of_the_paragraph() {
        let docx = Docx::new()
            .add_paragraph(Paragraph::new().add_run(Run::new().add_text("first page")))
            .add_paragraph(Paragraph::new().add_run(Run::new().add_break(BreakType::Page)))
            .add_paragraph(Paragraph::new().add_run(Run::new().add_text("second page")));
        let mut buffer = Cursor::new(Vec::new());
        docx.build()
            .pack(&mut buffer)
            .expect("pack the fixture document");

        let html = convert_docx_to_html(&buffer.into_inner()).expect("convert");
        assert_eq!(html.matches(PAGE_BREAK_MARKER).count(), 1);
        assert!(!html.contains("<br>"), "a page break is not a line break");
        assert!(html.contains("<p>first page</p>"));
        assert!(html.contains("<p>second page</p>"));
    }
}

#[cfg(test)]
#[path = "storage_docx_table_tests.rs"]
mod table_tests;
