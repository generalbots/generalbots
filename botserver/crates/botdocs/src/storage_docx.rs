use std::collections::HashMap;

use base64::Engine as _;
use docx_rs::*;

use crate::docx_fidelity::StyleTable;
use crate::storage_core::escape_html;
use crate::storage_docx_tables::{push_data_tag_html, push_table_html};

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

/// Whether a docx-rs toggle property is actually enabled. `RunProperty::bold`,
/// `italic` and `underline` keep the element even when authored off
/// (`<w:b w:val="0"/>`, `<w:u w:val="none"/>`), so presence alone would turn a
/// formatting-only no-op into an edit that bolds or underlines the run (#4248).
fn toggle_enabled<T: serde::Serialize>(toggle: Option<&T>) -> bool {
    match toggle.and_then(|value| serde_json::to_value(value).ok()) {
        Some(serde_json::Value::Bool(enabled)) => enabled,
        Some(serde_json::Value::String(val)) => !matches!(
            val.trim().to_ascii_lowercase().as_str(),
            "none" | "0" | "false" | "off"
        ),
        _ => false,
    }
}

/// Renders one run's text with its emphasis and line-break children. Used by
/// both paragraphs and hyperlinks because docx-rs nests runs inside links.
fn run_html(
    run: &Run,
    images: &HashMap<String, String>,
    paragraph_style: Option<&str>,
    styles: &StyleTable,
) -> String {
    let mut run_text = String::new();
    let run_style = run
        .run_property
        .style
        .as_ref()
        .map(|style| style.val.as_str());
    let is_bold = match run.run_property.bold.as_ref() {
        Some(bold) => toggle_enabled(Some(bold)),
        None => styles.resolve_bold(paragraph_style, run_style),
    };
    let is_italic = match run.run_property.italic.as_ref() {
        Some(italic) => toggle_enabled(Some(italic)),
        None => styles.resolve_italic(paragraph_style, run_style),
    };
    let is_underline = match run.run_property.underline.as_ref() {
        Some(underline) => toggle_enabled(Some(underline)),
        None => styles.resolve_underline(paragraph_style, run_style),
    };
    let run_color = run
        .run_property
        .color
        .as_ref()
        .and_then(|color| serde_json::to_value(color).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .map(|value| value.trim().trim_start_matches('#').to_ascii_uppercase())
        .filter(|value| {
            !value.is_empty()
                && value != "AUTO"
                && value.len() == 6
                && value.chars().all(|ch| ch.is_ascii_hexdigit())
        });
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
    if let Some(color) = run_color {
        run_text = format!(r#"<span style="color:#{color}">{run_text}</span>"#);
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
///
/// #4256 — tracked insertions and moved-to content are the Final view and must
/// be visible; tracked deletions and moved-from content are the mutually
/// exclusive ghost view and must never be concatenated into the paragraph.
fn paragraph_children_inner_html(
    children: &[ParagraphChild],
    images: &HashMap<String, String>,
    paragraph_style: Option<&str>,
    styles: &StyleTable,
) -> String {
    let mut inner = String::new();
    for content in children {
        match content {
            ParagraphChild::Run(run) => {
                inner.push_str(&run_html(run, images, paragraph_style, styles))
            }
            ParagraphChild::Hyperlink(link) => {
                inner.push_str(&paragraph_children_inner_html(
                    &link.children,
                    images,
                    paragraph_style,
                    styles,
                ));
            }
            ParagraphChild::Insert(insert) => {
                for child in &insert.children {
                    if let InsertChild::Run(run) = child {
                        inner.push_str(&run_html(run, images, paragraph_style, styles));
                    }
                }
            }
            ParagraphChild::MoveTo(moved) => {
                for child in &moved.children {
                    if let MoveToChild::Run(run) = child {
                        inner.push_str(&run_html(run, images, paragraph_style, styles));
                    }
                }
            }
            ParagraphChild::Delete(_) | ParagraphChild::MoveFrom(_) => {}
            _ => {}
        }
    }
    inner
}

fn paragraph_inner_html(
    para: &Paragraph,
    images: &HashMap<String, String>,
    styles: &StyleTable,
) -> String {
    let paragraph_style = para
        .property
        .style
        .as_ref()
        .map(|style| style.val.as_str());
    paragraph_children_inner_html(&para.children, images, paragraph_style, styles)
}

/// Full block HTML for one paragraph, body or table cell. `extra_inner` carries
/// content appended after the runs (the paragraph's equations). An empty
/// paragraph is kept as its own block so its spacing does not collapse.
pub(crate) fn paragraph_block_html(
    para: &Paragraph,
    images: &HashMap<String, String>,
    extra_inner: &str,
    styles: &StyleTable,
) -> String {
    let inner = format!("{}{}", paragraph_inner_html(para, images, styles), extra_inner);
    let heading = heading_level(para);
    let mut html = String::new();
    push_paragraph(&mut html, &inner, heading);
    if html.is_empty() {
        html.push_str("<p><br></p>");
    }
    html
}

pub fn convert_docx_to_html(bytes: &[u8]) -> Result<String, String> {
    let docx = docx_rs::read_docx(bytes).map_err(|e| format!("Failed to parse DOCX: {e}"))?;
    let images = document_images(&docx);
    let styles = crate::docx_patch::read_styles_xml(bytes)
        .map(|xml| StyleTable::from_xml(&xml))
        .unwrap_or_default();
    // docx-rs does not model OMML at all, so equations are read from the raw
    // part and appended to their paragraph here. This is the *fallback* path
    // (`load_docx_preserving` normally wins); the ordered importer is
    // `math_omml::paragraph_inline_html`.
    let table_import = crate::docx_table::parse_docx_table_import(bytes);
    let mut table_cursor = crate::docx_table::TableRenderCursor::new(&table_import);
    let source_xml = crate::ooxml::main_document_xml(bytes);
    let anchors = source_xml.as_deref().map(crate::docx_patch::body::anchors).unwrap_or_default();
    let mut textboxes = source_xml
        .as_deref()
        .map(|xml| {
            let count = docx
                .document
                .children
                .iter()
                .filter(|child| matches!(child, DocumentChild::Paragraph(_)))
                .count();
            crate::docx_patch::body::textbox_blocks(xml, count, &styles)
        })
        .unwrap_or_default();
    let paragraph_math = source_xml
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
                let mut block = paragraph_block_html(
                    &para,
                    &images,
                    &extra_inner,
                    &styles,
                );
                if let Some(Some(anchor)) = anchors.get(paragraph_index) {
                    if block.starts_with("<p>") {
                        block.insert_str(2, &format!(" data-gb-body=\"{anchor}\""));
                    }
                }
                if let Some((own, nested)) = textboxes.remove(&paragraph_index) {
                    if crate::storage_core::html_to_paragraphs(&block) == own {
                        block.push_str(&nested);
                    }
                }
                paragraph_index += 1;
                html.push_str(&block);
            }
            DocumentChild::Table(table) => {
                push_table_html(&mut html, &table, &images, &mut table_cursor, &styles)
            }
            // A structured document tag keeps its paragraphs as blocks.
            DocumentChild::StructuredDataTag(tag) => {
                push_data_tag_html(&mut html, &tag, &images, &mut table_cursor, &styles)
            }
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
    // New files and explicit regeneration share the fallback exporter's native
    // Word table builder (#4210), so a table is never flattened into body text.
    crate::handlers_api::export::html_to_docx_full(title, html_content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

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
        let (first, second) = html.split_once(PAGE_BREAK_MARKER).expect("page boundary");
        assert!(first.starts_with("<p") && first.ends_with(">first page</p>"));
        assert!(second.starts_with("<p") && second.ends_with(">second page</p>"));
    }
}

#[cfg(test)]
#[path = "storage_docx_table_tests.rs"]
mod table_tests;
