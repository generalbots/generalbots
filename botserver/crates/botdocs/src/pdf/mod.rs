//! Structure-aware, tagged PDF export for the Docs app.
//!
//! The pipeline is deliberately split so each stage is testable on its own:
//!
//! 1. [`blocks`] recovers document structure (headings, lists, tables, images,
//!    page breaks) from the editor HTML.
//! 2. [`layout`] wraps and paginates the blocks into A4 pages — the only
//!    pagination engine of the export path. Nothing here touches PDF bytes.
//! 3. [`writer`] serialises the pages as a tagged PDF 1.4 document.
//!
//! The previous implementation stripped every tag and paginated the resulting
//! plain text with fixed `90 × 43` characters, which flattened numbering and
//! ignored page breaks (#2250, #2251, #3196).

pub mod blocks;
pub mod builder;
pub mod content;
pub mod flow;
pub mod image;
pub mod layout;
pub mod model;
pub mod portable;
pub mod portable_compare;
pub mod portable_pagination;
pub mod structure;
pub mod style;
pub mod table;
pub(crate) mod table_cells;
pub(crate) mod table_grid;
pub mod tags;
pub mod text;
pub mod writer;

pub use blocks::{parse_blocks, Block, BlockKind, InlineRun};
pub use layout::{
    layout_pages, layout_pages_with_geometry, layout_pages_with_hf, Line, Page, PageFrame,
    PageGeometry, Rule, Segment,
};
pub use table::{CellBlock, CellBlockKind, Table, TableCell, TableRow};
pub use model::PdfMetadata;
pub use portable::{
    pdf_pages_to_display_list, render_pdf_display_list, PdfDisplayListError,
};
pub use portable_compare::pdf_pages_preview_output;
pub use portable_pagination::{
    blocks_to_constrained_document, paginate_blocks, render_pdf_with_pagination_preview,
    PaginationPreviewError, PdfExportRender, PdfPaginationPreview,
};

/// A filed export failure, mapped to an HTTP status by the handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// A block the strict export refuses to flatten silently (415).
    UnsupportedBlock { tag: String },
}

impl PdfError {
    /// Dropped-block tag, for the error body.
    pub fn tag(&self) -> &str {
        match self {
            PdfError::UnsupportedBlock { tag } => tag,
        }
    }

    /// Short, client-safe message.
    pub fn message(&self) -> String {
        match self {
            PdfError::UnsupportedBlock { tag } => {
                format!("The document embeds a <{tag}> object that cannot be exported to PDF")
            }
        }
    }
}

/// Export options: accessibility metadata plus the strictness switch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfOptions {
    pub metadata: PdfMetadata,
    /// Refuse embedded objects instead of drawing a placeholder.
    pub strict: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub header: Option<String>,
    pub footer: Option<String>,
    /// First page number printed by the header/footer templates. 1 is the
    /// ordinary case; a footer zone may ask for 3 with `data-gb-page-start`.
    pub page_start: u32,
}

impl HeaderFooter {
    pub fn is_empty(&self) -> bool {
        self.header.as_deref().unwrap_or("").trim().is_empty()
            && self.footer.as_deref().unwrap_or("").trim().is_empty()
    }

    pub fn page_number(&self, page: usize) -> usize {
        let start = if self.page_start == 0 { 1 } else { self.page_start as usize };
        start.saturating_add(page.saturating_sub(1))
    }

    pub fn substitute(&self, page: usize, pages: usize) -> (String, String) {
        let number = self.page_number(page);
        let replace = |text: &str| {
            text.replace("{{page}}", &number.to_string())
                .replace("{{pages}}", &pages.to_string())
                .replace("{page}", &number.to_string())
                .replace("{pages}", &pages.to_string())
        };
        (
            self.header.as_deref().map(replace).unwrap_or_else(String::new),
            self.footer.as_deref().map(replace).unwrap_or_else(String::new),
        )
    }
}

/// Renders editor HTML as a PDF document.
///
/// Explicit page breaks (`<div class="gb-doc-page-break"></div>` from an
/// imported .docx, `<hr class="gb-page-break">` from Ctrl+Enter) start a new
/// page; headings, bold/italic runs, ordered list numbering, tables (with a
/// repeating header row), JPEG images and page numbers are preserved.
/// Header/footer zones (`.docs-header-zone`/`.docs-footer-zone`) repeat on
/// every page with `{{page}}`/`{{pages}}` tokens resolved.
pub fn html_to_pdf(html: &str) -> Vec<u8> {
    match render_pdf(html, &PdfOptions::default()) {
        Ok(bytes) => bytes,
        // The lenient path never refuses a block; this branch is unreachable
        // unless the strict contract changes. It still yields a valid PDF.
        Err(error) => {
            log::error!("docs pdf: lenient render failed: {}", error.message());
            writer::write_pdf(&[Page::default()])
        }
    }
}

/// Renders editor HTML as a PDF document with explicit metadata, returning a
/// typed error when `options.strict` refuses an embedded object.
pub fn render_pdf(html: &str, options: &PdfOptions) -> Result<Vec<u8>, PdfError> {
    let (pages, metadata) = layout_pdf_pages(html, options)?;
    Ok(writer::write_document(&pages, &metadata))
}

/// Produces the laid-out PDF pages and metadata without serialising bytes.
///
/// Shared by [`render_pdf`] and the portable display-list adapter so both
/// paths observe exactly the same pagination and strict refusal behavior.
pub(crate) fn layout_pdf_pages(
    html: &str,
    options: &PdfOptions,
) -> Result<(Vec<Page>, PdfMetadata), PdfError> {
    let (body, hf) = split_header_footer(html);
    let blocks = parse_blocks(&body);
    let metadata = resolve_metadata(html, &blocks, &options.metadata);
    let geometry = page_geometry(&body);
    let pages = if options.strict {
        layout::layout_or_refuse_with_geometry(&blocks, &hf, geometry).map_err(|refused| {
            PdfError::UnsupportedBlock {
                tag: refused.tag,
            }
        })?
    } else {
        layout_pages_with_geometry(&blocks, &hf, geometry)
    };
    Ok((pages, metadata))
}

/// Reads the Docs page-setup marker (`docs-page-setup` with
/// `data-page-orient`/`data-page-size`/`data-page-margin`) so PDF export honours
/// landscape pages and the authored margin.
fn page_geometry(html: &str) -> PageGeometry {
    let lower = html.to_ascii_lowercase();
    let Some(marker) = lower.find("docs-page-setup") else {
        return PageGeometry::default();
    };
    let start = html[..marker].rfind('<').unwrap_or(marker);
    let end = html[marker..]
        .find('>')
        .map(|offset| marker + offset)
        .unwrap_or(html.len());
    let tag = &html[start..end];
    let orientation = tags::attribute_value(tag, "data-page-orient")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let size = tags::attribute_value(tag, "data-page-size")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut geometry = match (size.as_str(), orientation.as_str()) {
        ("letter", "landscape") => PageGeometry::letter_landscape(),
        ("letter", _) => PageGeometry::letter_portrait(),
        (_, "landscape") => PageGeometry::a4_landscape(),
        _ => PageGeometry::a4_portrait(),
    };
    if let Some(px) = tags::attribute_value(tag, "data-page-margin")
        .and_then(|value| value.parse::<f32>().ok())
    {
        let points = px * 0.75;
        let limit = geometry.width.min(geometry.height) / 3.0;
        if points.is_finite() && points >= 0.0 {
            geometry.margin = points.min(limit);
        }
    }
    geometry
}

/// Preferred title/language overcome the defaults only when they are set.
fn resolve_metadata(html: &str, blocks: &[Block], requested: &PdfMetadata) -> PdfMetadata {
    let language = if requested.language.trim().is_empty() {
        detect_language(html).unwrap_or_else(|| "pt-BR".to_string())
    } else {
        requested.language.clone()
    };
    let title = if requested.title.trim().is_empty() {
        document_title(html, blocks)
    } else {
        requested.title.trim().to_string()
    };
    PdfMetadata { title, language }
}

/// `<html lang="pt-BR">` when the editor kept the document language.
fn detect_language(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<html")?;
    let end = lower[start..].find('>')? + start;
    let value = tags::attribute_value(&html[start..end], "lang")?;
    (!value.trim().is_empty()).then_some(value)
}

/// `<title>` text, or the first textual block as a fallback.
fn document_title(html: &str, blocks: &[Block]) -> String {
    let lower = html.to_ascii_lowercase();
    if let Some(start) = lower.find("<title>") {
        let from = start + "<title>".len();
        if let Some(end) = lower[from..].find("</title>") {
            let raw = &html[from..from + end];
            let decoded = crate::storage_core::decode_html_entities(raw).trim().to_string();
            if !decoded.is_empty() {
                return decoded;
            }
        }
    }
    blocks
        .iter()
        .find(|block| matches!(block.kind, BlockKind::Heading(_) | BlockKind::Paragraph))
        .map(|block| block.text().trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_default()
}

fn page_start_attribute(tag: &str) -> Option<u32> {
    let marker = "data-gb-page-start=\"";
    let start = tag.find(marker)? + marker.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    rest[..end].trim().parse::<u32>().ok().filter(|value| *value > 1)
}

fn split_header_footer(html: &str) -> (String, HeaderFooter) {
    let mut out = String::with_capacity(html.len());
    let mut hf = HeaderFooter::default();
    let mut rest = html;
    while let Some(start) = rest.find("<div") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end_tag) = after.find('>') else {
            out.push_str(after);
            return (out, hf);
        };
        let tag = &after[..=end_tag];
        if let Some(value) = page_start_attribute(tag) {
            hf.page_start = value;
        }
        let kind = if tag.contains("docs-header-zone") {
            Some("header")
        } else if tag.contains("docs-footer-zone") {
            Some("footer")
        } else {
            None
        };
        if let Some(kind) = kind {
            let Some(close_rel) = after.to_ascii_lowercase().find("</div>") else {
                out.push_str(after);
                return (out, hf);
            };
            let inner = &after[end_tag + 1..close_rel];
            let text = crate::storage_core::strip_html(inner).trim().to_string();
            if !text.is_empty() {
                match kind {
                    "header" => hf.header = Some(text),
                    "footer" => hf.footer = Some(text),
                    _ => {}
                }
            }
            rest = &after[close_rel + "</div>".len()..];
        } else {
            out.push_str(tag);
            rest = &after[end_tag + 1..];
        }
    }
    out.push_str(rest);
    (out, hf)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
