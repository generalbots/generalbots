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
use botooxml::units::{points_to_css_px, CSS_PX_PER_POINT, UnitError};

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
    heading_flags: Vec<bool>,
    unmodeled_inline: bool,
    page_start_offset: bool,
}

struct MappedBlock {
    block: DocBlock,
    heading: bool,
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

fn normalize_page_breaks(blocks: Vec<MappedBlock>) -> Vec<MappedBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut pending_break = false;
    for mapped in blocks {
        if matches!(&mapped.block, DocBlock::PageBreak) {
            pending_break = !out.is_empty();
            continue;
        }
        if pending_break {
            out.push(MappedBlock { block: DocBlock::PageBreak, heading: false });
            pending_break = false;
        }
        out.push(mapped);
    }
    out
}
fn first_paragraph_page(preview: &PaginatedPreview, paragraph_index: usize) -> Option<usize> {
    preview
        .pages
        .iter()
        .find(|page| page.lines.iter().any(|line| line.paragraph_index == paragraph_index))
        .map(|page| page.page_index)
}
fn first_table_page(preview: &PaginatedPreview, table_index: usize) -> Option<usize> {
    preview
        .pages
        .iter()
        .find(|page| page.tables.iter().any(|table| table.table_index == table_index))
        .map(|page| page.page_index)
}
fn heading_position(
    preview: &PaginatedPreview,
    paragraph_index: usize,
) -> Option<(usize, usize, f64, f64)> {
    let page = preview.pages.iter().find(|page| {
        page.lines
            .iter()
            .any(|line| line.paragraph_index == paragraph_index)
    })?;
    let mut iter = page
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.paragraph_index == paragraph_index);
    let (position, first) = iter.next()?;
    let top = first.bounds_css_px.y_css_px;
    let bottom = iter.last().map_or(top + first.bounds_css_px.height_css_px, |(_, line)| {
        line.bounds_css_px.y_css_px + line.bounds_css_px.height_css_px
    });
    Some((page.page_index, position, top, bottom))
}
fn first_keep_with_next_violation(
    preview: &PaginatedPreview,
    blocks: &[DocBlock],
    heading_flags: &[bool],
    has_footer: bool,
) -> Option<usize> {
    let reserve_css_px = f64::from(super::flow::HEADING_RESERVE) * CSS_PX_PER_POINT;
    let mut paragraph_index = 0usize;
    let mut table_index = 0usize;
    for (index, block) in blocks.iter().enumerate() {
        let heading_paragraph = paragraph_index;
        match block {
            DocBlock::Paragraph(_) => paragraph_index += 1,
            DocBlock::Table(_) => table_index += 1,
            _ => {}
        }
        if !matches!(heading_flags.get(index), Some(true)) {
            continue;
        }
        let next = match blocks.get(index + 1) {
            Some(DocBlock::PageBreak) | None => continue,
            Some(DocBlock::Paragraph(_)) => first_paragraph_page(preview, paragraph_index),
            Some(DocBlock::Table(_)) => first_table_page(preview, table_index),
            Some(_) => continue,
        };
        let (heading_page, line_position, top, bottom) =
            match heading_position(preview, heading_paragraph) {
                Some(found) => found,
                None => continue,
            };
        let page = match preview.pages.get(heading_page) {
            Some(page) => page,
            None => continue,
        };
        let content_bottom = page.geometry.height_css_px
            - page.geometry.margin_css_px
            - if has_footer { 18.0 } else { 0.0 };
        let has_preceding = line_position > 0
            || page
                .tables
                .iter()
                .any(|table| table.bounds_css_px.y_css_px < top);
        if !has_preceding {
            continue;
        }
        let orphaned = next.is_some_and(|next_page| next_page > heading_page);
        let reserve_overflows = bottom + reserve_css_px > content_bottom + 0.01;
        if orphaned || reserve_overflows {
            return Some(index);
        }
    }
    None
}

fn paginate_with_keep_with_next(
    document: &ConstrainedDocument,
    heading_flags: &[bool],
) -> Result<PaginatedPreview, PaginationError> {
    let section = match document.sections.first() {
        Some(section) if document.sections.len() == 1 => section,
        _ => return paginate_document(document),
    };
    let has_footer = section.header_footer.footer.is_some();
    let mut blocks = section.blocks.clone();
    let mut flags = heading_flags.to_vec();
    let mut preview = paginate_document(document)?;
    let limit = flags.len() + 1;
    for _ in 0..limit {
        let index = match first_keep_with_next_violation(&preview, &blocks, &flags, has_footer) {
            Some(index) => index,
            None => return Ok(preview),
        };
        blocks.insert(index, DocBlock::PageBreak);
        flags.insert(index, false);
        let adjusted = ConstrainedDocument {
            sections: vec![SectionSpec {
                geometry: section.geometry,
                header_footer: section.header_footer.clone(),
                blocks: blocks.clone(),
            }],
        };
        preview = paginate_document(&adjusted)?;
    }
    Ok(preview)
}

fn map_blocks(
    blocks: &[Block],
    header_footer: &HeaderFooter,
    geometry: PageGeometry,
) -> Result<MappedDocument, PaginationPreviewError> {
    let geometry = oxml_geometry(geometry)?;
    let content_width = geometry.width_css_px - geometry.margin_css_px * 2.0;
    let mut unmodeled_inline = false;
    let mut mapped = Vec::with_capacity(blocks.len());
    for block in blocks {
        let heading = matches!(block.kind, BlockKind::Heading(_));
        mapped.push(MappedBlock {
            block: map_block(block, content_width, &mut unmodeled_inline),
            heading,
        });
    }
    let mapped = normalize_page_breaks(mapped);
    let heading_flags = mapped.iter().map(|item| item.heading).collect();
    let blocks = mapped.into_iter().map(|item| item.block).collect();
    let header = header_footer.header.as_deref().map(normalize_tokens);
    let footer = header_footer.footer.as_deref().map(normalize_tokens);
    let binding = HeaderFooterBinding::new(header.as_deref(), footer.as_deref());
    Ok(MappedDocument {
        document: ConstrainedDocument {
            sections: vec![SectionSpec {
                geometry,
                header_footer: binding,
                blocks,
            }],
        },
        heading_flags,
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
    let mut preview = paginate_with_keep_with_next(&mapped.document, &mapped.heading_flags)?;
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
