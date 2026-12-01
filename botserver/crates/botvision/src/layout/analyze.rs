//! Per-page assembly for the layout parser (#3091).
//!
//! One page is built from three sources, in this order: the PDF text layer,
//! the engine's regions (with the boxes it measured), and the engine's plain
//! text (aligned columns still reveal a table). A page that yields nothing is
//! failed with a sanitized reason instead of being dropped silently.

use super::blocks;
use super::formulas;
use super::ocr::{EngineRegion, EngineResponse};
use super::options::ParseOptions;
use super::raw::{NormalizedPage, NormalizedWord};
use super::reading_order;
use super::special;
use super::tables::{self, Detection, TableDraft};
use super::text_tables;
use super::types::{BboxSource, Block, BlockKind, PageLayout, PageStatus};

/// Nominal type size for engine regions, which carry no font metrics.
const ENGINE_FONT_RATIO: f32 = 0.03;

/// Builds one page's layout.
pub fn build_page(
    page: &NormalizedPage,
    engine: Option<&EngineResponse>,
    page_count: usize,
    options: &ParseOptions,
) -> PageLayout {
    if let Some(reason) = page.error.as_deref() {
        return failed_page(page, reason);
    }

    let regions = regions_for_page(engine, page.page, page_count);
    let engine_text = engine.and_then(|response| text_for_page(response, page.page, page_count));

    let combined = NormalizedPage {
        page: page.page,
        width: page.width,
        height: page.height,
        rotation_deg: page.rotation_deg,
        words: combined_words(page, &regions),
        error: None,
    };

    if combined.words.is_empty() && engine_text.is_none() {
        return failed_page(
            page,
            "page has no readable text and the OCR engine returned nothing",
        );
    }
    let from_engine = page.words.is_empty() && !combined.words.is_empty();

    let detection = if options.tables {
        tables::detect(&combined)
    } else {
        Detection::default()
    };
    let mut consumed = detection.consumed.clone();
    consumed.sort_unstable();
    consumed.dedup();
    let mut words = combined.words;
    let mut cursor = 0usize;
    words.retain(|_| {
        let keep = !consumed.contains(&cursor);
        cursor += 1;
        keep
    });
    let lines = if words.is_empty() {
        Vec::new()
    } else {
        blocks::build_lines(&NormalizedPage {
            page: combined.page,
            width: combined.width,
            height: combined.height,
            rotation_deg: combined.rotation_deg,
            words,
            error: None,
        })
    };

    let mut blocks = blocks::finish_blocks(lines);
    for draft in &detection.drafts {
        blocks.push(table_block(draft));
    }
    for region in &regions {
        if let Some(block) = tables::from_engine_region(region, page.width, page.height) {
            blocks.push(block);
        }
    }
    if let Some(text) = engine_text {
        blocks.extend(text_blocks(text));
    }
    apply_labels(&mut blocks, &regions);
    special::detect_stamps(&mut blocks);
    special::detect_captions(&mut blocks);
    if options.formulas {
        apply_formulas(&mut blocks);
    }

    let blocks = reading_order::order_blocks(page.page, blocks);
    PageLayout {
        page: page.page,
        width: page.width,
        height: page.height,
        rotation_deg: page.rotation_deg,
        status: if from_engine {
            PageStatus::OcrCompleted
        } else {
            PageStatus::Completed
        },
        blocks,
        error: None,
    }
}

/// A page that could not be read at all.
fn failed_page(page: &NormalizedPage, reason: &str) -> PageLayout {
    PageLayout {
        page: page.page,
        width: page.width,
        height: page.height,
        rotation_deg: page.rotation_deg,
        status: PageStatus::Failed,
        blocks: Vec::new(),
        error: Some(reason.to_string()),
    }
}

/// The page's words: its own text layer plus every engine region that carries
/// a box.
fn combined_words(page: &NormalizedPage, regions: &[&EngineRegion]) -> Vec<NormalizedWord> {
    let mut words = page.words.clone();
    for region in regions {
        let Some(engine_box) = region.bbox else {
            continue;
        };
        let Some(bbox) = engine_box.to_bbox(page.width, page.height) else {
            continue;
        };
        words.push(NormalizedWord {
            text: region.text.clone(),
            bbox,
            font_ratio: ENGINE_FONT_RATIO,
            starts_line: true,
        });
    }
    words
}

/// A table recovered from geometry.
fn table_block(draft: &TableDraft) -> Block {
    let text = draft
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell.text.clone())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect::<Vec<_>>()
        .join("\n");
    Block {
        id: String::new(),
        kind: BlockKind::Table,
        text,
        bbox: draft.bbox,
        reading_order: 0,
        confidence: 0.9,
        bbox_source: BboxSource::TextLayer,
        cells: Some(draft.rows.iter().flatten().cloned().collect()),
        latex: None,
    }
}

/// Blocks for an engine answer that only carries text: aligned lines become
/// tables, everything else becomes a paragraph.
fn text_blocks(text: &str) -> Vec<Block> {
    let lines = text_tables::lines(text);
    if lines.is_empty() {
        return Vec::new();
    }
    let tables = text_tables::scan(&lines);
    let mut blocks: Vec<Block> = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        if text_tables::is_table_line(&tables, index) {
            continue;
        }
        blocks.push(text_tables::to_text_block(line, index, lines.len()));
    }
    for table in &tables {
        blocks.push(text_tables::to_block(table, lines.len(), table.first_line));
    }
    blocks
}

/// Engine regions that belong to `page`. A numbered region or page entry is
/// matched exactly; an unnumbered one only counts for a single-page document,
/// so a multi-page answer is never attributed to the wrong page.
pub(super) fn regions_for_page<'a>(
    engine: Option<&'a EngineResponse>,
    page: u32,
    page_count: usize,
) -> Vec<&'a EngineRegion> {
    let Some(response) = engine else {
        return Vec::new();
    };
    let mut regions: Vec<&EngineRegion> = response
        .pages
        .iter()
        .flat_map(|engine_page| engine_page.regions.iter())
        .collect();
    if regions.iter().any(|region| region.page.is_some()) {
        regions.retain(|region| region.page == Some(page));
        return regions;
    }
    if page_count > 1 {
        return Vec::new();
    }
    regions
}

/// Engine text that belongs to `page`, by the same rule as the regions.
pub(super) fn text_for_page(
    response: &EngineResponse,
    page: u32,
    page_count: usize,
) -> Option<&str> {
    let numbered = response
        .pages
        .iter()
        .any(|engine_page| engine_page.page.is_some());
    if numbered {
        return response
            .pages
            .iter()
            .find(|engine_page| engine_page.page == Some(page))
            .map(|engine_page| engine_page.text.as_str());
    }
    if page_count > 1 {
        return None;
    }
    response
        .pages
        .first()
        .map(|engine_page| engine_page.text.as_str())
}

/// Keeps what the engine reported for a region: its role and, for a region that
/// carries its own box but no cell grid, the provenance of that box.
///
/// A region with cells becomes a table block marked `Engine` by
/// [`tables::from_engine_region`]. A region with a box and no cells has nothing
/// to tabulate, so its text joins the page's words and the reading pipeline
/// types it as a text-layer block — which would misreport where the geometry
/// came from. Both the role and the box source are stamped here.
fn apply_labels(blocks: &mut [Block], regions: &[&EngineRegion]) {
    let labels = regions
        .iter()
        .filter_map(|region| {
            let label = region.label.as_deref()?;
            special::kind_from_label(label).map(|kind| (region.text.as_str(), kind))
        })
        .collect::<Vec<_>>();
    let boxed = regions
        .iter()
        .filter(|region| region.cells.is_empty() && region.bbox.is_some())
        .map(|region| region.text.as_str())
        .collect::<Vec<_>>();
    for block in blocks.iter_mut() {
        if block.kind == BlockKind::Table {
            continue;
        }
        if let Some((_, kind)) = labels
            .iter()
            .find(|(text, _)| text.trim() == block.text.trim())
        {
            block.kind = *kind;
        }
        if boxed.iter().any(|text| text.trim() == block.text.trim()) {
            block.bbox_source = BboxSource::Engine;
        }
    }
}

/// Marks formula lines and gives them a normalised form.
fn apply_formulas(blocks: &mut [Block]) {
    for block in blocks.iter_mut() {
        if !matches!(
            block.kind,
            BlockKind::Text | BlockKind::ListItem | BlockKind::Caption
        ) {
            continue;
        }
        if formulas::looks_like_formula(&block.text) {
            block.kind = BlockKind::Formula;
            block.latex = Some(formulas::normalize(&block.text));
        }
    }
}
