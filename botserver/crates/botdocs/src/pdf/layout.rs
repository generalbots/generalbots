//! Block model → paginated A4 pages.
//!
//! This module is the public entry point of the layout pipeline. The geometry
//! lives in [`super::model`], the wrapping and flow in [`super::flow`], and
//! tables in [`super::table`]; the PDF serialiser only consumes the [`Page`]s
//! produced here, so pagination can be tested without touching PDF bytes.

use super::blocks::{Block, BlockKind};
use super::flow::Layouter;
use super::HeaderFooter;

pub use super::model::{
    Line, Page, PageFrame, PageGeometry, PdfMetadata, PlacedImage, Rule, Segment, Tag,
    BODY_LEADING, BODY_SIZE, LIST_INDENT, MARGIN, PAGE_HEIGHT, PAGE_WIDTH,
};

/// Paginates blocks into A4 pages honouring page-break blocks.
pub fn layout_pages(blocks: &[Block]) -> Vec<Page> {
    layout_pages_with_hf(blocks, &HeaderFooter::default())
}

/// Paginates blocks and reserves space for repeating header/footer zones.
/// Tokens `{{page}}`/`{{pages}}` are resolved per page.
pub fn layout_pages_with_hf(blocks: &[Block], hf: &HeaderFooter) -> Vec<Page> {
    layout_pages_with_geometry(blocks, hf, PageGeometry::default())
}

/// Paginates blocks on a portrait, landscape or Letter page geometry.
pub fn layout_pages_with_geometry(
    blocks: &[Block],
    hf: &HeaderFooter,
    geometry: PageGeometry,
) -> Vec<Page> {
    let has_header = hf.header.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_footer = hf.footer.as_deref().is_some_and(|s| !s.trim().is_empty());
    let top = geometry.height
        - geometry.margin
        - if has_header { 18.0 } else { 0.0 };
    let bottom = geometry.margin + if has_footer { 18.0 } else { 0.0 };

    let mut layouter = Layouter::new_with_geometry(geometry, top, bottom);
    for (index, block) in blocks.iter().enumerate() {
        if matches!(block.kind, BlockKind::PageBreak) {
            layouter.page_break();
            continue;
        }
        let keep_with_next_target = blocks
            .get(index + 1)
            .is_some_and(|next| !matches!(next.kind, BlockKind::PageBreak));
        layouter.add_block_with_next(block, keep_with_next_target);
    }

    let mut pages = layouter.finish();
    let total = pages.len().max(1);
    for (index, page) in pages.iter_mut().enumerate() {
        // `{pages}` is the last printed page number, so a 12-page document
        // starting at 3 reads "3 … 14", never "3 … 12" (#3433).
        let (header, footer) = hf.substitute(index + 1, hf.page_number(total));
        page.header = header;
        page.footer = footer;
        page.page_no = hf.page_number(index + 1);
        page.page_count = total;
    }
    pages
}

/// Lays the document out and returns the pages plus whether any block was
/// refused (embedded objects). Used by the strict export mode.
pub fn layout_or_refuse(blocks: &[Block], hf: &HeaderFooter) -> Result<Vec<Page>, RefusedBlock> {
    layout_or_refuse_with_geometry(blocks, hf, PageGeometry::default())
}

pub(crate) fn layout_or_refuse_with_geometry(
    blocks: &[Block],
    hf: &HeaderFooter,
    geometry: PageGeometry,
) -> Result<Vec<Page>, RefusedBlock> {
    if let Some(block) = blocks
        .iter()
        .find(|block| matches!(block.kind, BlockKind::Unsupported { .. }))
    {
        if let BlockKind::Unsupported { tag } = &block.kind {
            return Err(RefusedBlock { tag: tag.clone() });
        }
    }
    Ok(layout_pages_with_geometry(blocks, hf, geometry))
}

/// An embedded object a strict export refuses to flatten silently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedBlock {
    pub tag: String,
}
