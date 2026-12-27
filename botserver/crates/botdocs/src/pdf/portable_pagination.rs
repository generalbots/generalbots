//! Additive Docs HTML → `botooxml::pagination` preview adapter (R03 #4714).
//!
//! The legacy Docs layout/writer remains the PDF byte producer. This module
//! projects the already parsed Docs block model into the constrained
//! `botooxml` pagination document, runs the shared paginator, and returns a
//! preview beside the unchanged PDF bytes. Unsupported floats/images, complex
//! or nested tables and unmodeled inline emphasis are explicit approximations;
//! missing paragraphs, overflow or invalid geometry fail the preview closed.

use std::fmt;

use botooxml::pagination::{
    paginate_document, ApproximationDiagnostic, ConstrainedDocument, DocBlock,
    HeaderFooterBinding, PageGeometry as OxmlPageGeometry, PaginatedPreview, PaginationError,
    Paragraph, PreviewFailure, PreviewQuality, SectionSpec, SimpleTable,
};
use botooxml::units::{points_to_css_px, UnitError};

use super::blocks::{Block, BlockKind};
use super::model::PageGeometry;
use super::table::Table;
use super::{HeaderFooter, PdfError, PdfOptions};

const TABLE_ROW_HEIGHT_CSS_PX: f64 = 24.0;

#[derive(Debug, Clone, PartialEq)]
pub enum PaginationPreviewError {
    Unit(UnitError),
    Pagination(PaginationError),
    Preview(PreviewFailure),
}

impl fmt::Display for PaginationPreviewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit(error) => write!(formatter, "page unit conversion failed: {error}"),
            Self::Pagination(error) => write!(formatter, "pagination refused document: {error}"),
            Self::Preview(error) => write!(formatter, "pagination preview failed: {error}"),
        }
    }
}

impl std::error::Error for PaginationPreviewError {}

impl From<UnitError> for PaginationPreviewError {
    fn from(error: UnitError) -> Self {
        Self::Unit(error)
    }
}

impl From<PaginationError> for PaginationPreviewError {
    fn from(error: PaginationError) -> Self {
        Self::Pagination(error)
    }
}

impl From<PreviewFailure> for PaginationPreviewError {
    fn from(error: PreviewFailure) -> Self {
        Self::Preview(error)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PdfPaginationPreview {
    Ready(PaginatedPreview),
    Fallback(PaginationPreviewError),
}

#[derive(Debug, Clone)]
pub struct PdfExportRender {
    pub pdf: Vec<u8>,
    pub pagination: PdfPaginationPreview,
}

impl PdfExportRender {
    pub fn pagination_warning(&self) -> Option<String> {
        match &self.pagination {
            PdfPaginationPreview::Fallback(error) => Some(format!(
                "botooxml pagination preview fallback; legacy PDF bytes preserved: {error}"
            )),
            PdfPaginationPreview::Ready(_) => None,
        }
    }
}

struct MappedDocument {
    document: ConstrainedDocument,
    unmodeled_inline: bool,
    page_start_offset: bool,
}

fn normalize_tokens(text: &str) -> String {
    let protected = text
        .replace("{{page}}", "\u{1}")
        .replace("{{pages}}", "\u{2}");
    protected
        .replace("{page}", "{{page}}")
        .replace("{pages}", "{{pages}}")
        .replace('\u{1}', "{{page}}")
        .replace('\u{2}', "{{pages}}")
}

fn oxml_geometry(geometry: PageGeometry) -> Result<OxmlPageGeometry, PaginationPreviewError> {
    Ok(OxmlPageGeometry::new(
        points_to_css_px(f64::from(geometry.width))?,
        points_to_css_px(f64::from(geometry.height))?,
        points_to_css_px(f64::from(geometry.margin))?,
    ))
}

fn map_table(table: &Table, content_width_css_px: f64) -> DocBlock {
    let columns = table.column_count();
    let simple = columns > 0
        && columns <= 64
        && table.rows.iter().all(|row| {
            row.cells.len() == columns
                && row.cells.iter().all(|cell| {
                    cell.colspan == 1 && cell.rowspan == 1 && cell.blocks.len() <= 1
                })
        });
    if !simple {
        return DocBlock::NestedTable {
            label: format!("table:{}x{}", table.rows.len(), columns),
        };
    }
    let rows = table
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| cell.text.clone()).collect())
        .collect();
    let width = content_width_css_px / columns as f64;
    DocBlock::Table(SimpleTable {
        rows,
        column_widths_css_px: vec![width; columns],
        row_height_css_px: TABLE_ROW_HEIGHT_CSS_PX,
    })
}

fn map_block(
    block: &Block,
    content_width_css_px: f64,
    unmodeled_inline: &mut bool,
) -> DocBlock {
    let text = block.text();
    let has_bold = block.runs.iter().any(|run| run.bold);
    let has_regular = block.runs.iter().any(|run| !run.bold);
    if block.runs.iter().any(|run| run.italic || run.mono) || (has_bold && has_regular) {
        *unmodeled_inline = true;
    }
    match &block.kind {
        BlockKind::PageBreak => DocBlock::PageBreak,
        BlockKind::Table(table) => map_table(table, content_width_css_px),
        BlockKind::Image { alt, .. } => DocBlock::UnresolvedFloat {
            label: if alt.trim().is_empty() {
                "image".to_string()
            } else {
                alt.clone()
            },
        },
        BlockKind::Unsupported { tag } => DocBlock::UnresolvedFloat {
            label: format!("unsupported:{tag}"),
        },
        BlockKind::Heading(level) => {
            let size = match *level {
                1 => 18.0,
                2 => 16.0,
                3 => 14.0,
                _ => 12.0,
            };
            paragraph_block(text, "Helvetica", size, true, 6.0)
        }
        BlockKind::ListItem { marker, .. } => {
            let text = if marker.trim().is_empty() {
                text
            } else {
                format!("{marker} {text}")
            };
            paragraph_block(text, "Helvetica", 12.0, false, 2.0)
        }
        BlockKind::Blockquote => paragraph_block(text, "Helvetica", 12.0, false, 4.0),
        BlockKind::Code => paragraph_block(text, "Courier New", 10.0, false, 4.0),
        BlockKind::Paragraph => paragraph_block(text, "Helvetica", 12.0, has_bold && !has_regular, 4.0),
    }
}

fn paragraph_block(
    text: String,
    family: &str,
    size_css_px: f64,
    bold: bool,
    spacing_after_css_px: f64,
) -> DocBlock {
    let mut paragraph = Paragraph::new(&text, size_css_px);
    paragraph.font_family = family.to_string();
    paragraph.bold = bold;
    paragraph.spacing_after_css_px = spacing_after_css_px;
    DocBlock::Paragraph(paragraph)
}

fn normalize_page_breaks(blocks: Vec<DocBlock>) -> Vec<DocBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut pending_break = false;
    for block in blocks {
        if matches!(block, DocBlock::PageBreak) {
            pending_break = !out.is_empty();
            continue;
        }
        if pending_break {
            out.push(DocBlock::PageBreak);
            pending_break = false;
        }
        out.push(block);
    }
    out
}

fn map_blocks(
    blocks: &[Block],
    header_footer: &HeaderFooter,
    geometry: PageGeometry,
) -> Result<MappedDocument, PaginationPreviewError> {
    let geometry = oxml_geometry(geometry)?;
    let content_width = geometry.width_css_px - geometry.margin_css_px * 2.0;
    let mut unmodeled_inline = false;
    let mapped: Vec<DocBlock> = blocks
        .iter()
        .map(|block| map_block(block, content_width, &mut unmodeled_inline))
        .collect();
    let mapped = normalize_page_breaks(mapped);
    let header = header_footer.header.as_deref().map(normalize_tokens);
    let footer = header_footer.footer.as_deref().map(normalize_tokens);
    let binding = HeaderFooterBinding::new(header.as_deref(), footer.as_deref());
    Ok(MappedDocument {
        document: ConstrainedDocument {
            sections: vec![SectionSpec {
                geometry,
                header_footer: binding,
                blocks: mapped,
            }],
        },
        unmodeled_inline,
        page_start_offset: header_footer.page_start > 1,
    })
}

pub fn blocks_to_constrained_document(
    blocks: &[Block],
    header_footer: &HeaderFooter,
    geometry: PageGeometry,
) -> Result<ConstrainedDocument, PaginationPreviewError> {
    Ok(map_blocks(blocks, header_footer, geometry)?.document)
}

pub fn paginate_blocks(
    blocks: &[Block],
    header_footer: &HeaderFooter,
    geometry: PageGeometry,
) -> Result<PaginatedPreview, PaginationPreviewError> {
    let mapped = map_blocks(blocks, header_footer, geometry)?;
    let mut preview = paginate_document(&mapped.document)?;
    if mapped.unmodeled_inline {
        preview.diagnostics.push(ApproximationDiagnostic {
            code: "inline-emphasis-approximate".to_string(),
            section_index: 0,
            page_index: None,
            label: "inline-emphasis".to_string(),
            message: "constrained pagination projects mixed bold/italic/mono runs approximately"
                .to_string(),
            approximate: true,
        });
    }
    if mapped.page_start_offset {
        preview.diagnostics.push(ApproximationDiagnostic {
            code: "page-start-offset-approximate".to_string(),
            section_index: 0,
            page_index: None,
            label: "page_start".to_string(),
            message: "constrained pagination starts header/footer numbering at page 1".to_string(),
            approximate: true,
        });
    }
    if !preview.diagnostics.is_empty() {
        preview.quality = PreviewQuality::Approximate;
    }
    preview.validate_against(&mapped.document)?;
    Ok(preview)
}

/// Renders the unchanged legacy PDF bytes beside the constrained `botooxml`
/// pagination preview. Preview failure is an explicit fallback and never
/// changes the PDF output or source content.
pub fn render_pdf_with_pagination_preview(
    html: &str,
    options: &PdfOptions,
) -> Result<PdfExportRender, PdfError> {
    let (pages, metadata) = super::layout_pdf_pages(html, options)?;
    let pdf = super::writer::write_document(&pages, &metadata);
    let (body, header_footer) = super::split_header_footer(html);
    let blocks = super::parse_blocks(&body);
    let geometry = super::page_geometry(&body);
    let pagination = match paginate_blocks(&blocks, &header_footer, geometry) {
        Ok(preview) => PdfPaginationPreview::Ready(preview),
        Err(error) => PdfPaginationPreview::Fallback(error),
    };
    Ok(PdfExportRender { pdf, pagination })
}

#[cfg(test)]
#[path = "portable_pagination_tests.rs"]
mod tests;
