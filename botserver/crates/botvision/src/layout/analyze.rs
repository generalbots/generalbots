//! Per-page assembly for the layout parser (#3091).
//!
//! One page is built from three sources, in this order: the PDF text layer,
//! the engine's regions (with the boxes it measured), and the engine's plain
//! text (aligned columns still reveal a table). A page that yields nothing is
//! failed with a sanitized reason instead of being dropped silently.

use super::blocks;
use super::formulas;
use super::geometry;
use super::ocr::{EngineBox, EngineRegion, EngineResponse};
use super::options::ParseOptions;
use super::raw::{NormalizedPage, NormalizedWord};
use super::reading_order;
use super::special;
use super::tables::{self, Detection, TableDraft};
use super::text_tables;
use super::types::{
    BboxSource, Block, BlockKind, BoundingBox, PageLayout, PageStatus, ReviewWord,
};

/// Nominal type size for engine regions, which carry no font metrics.
const ENGINE_FONT_RATIO: f32 = 0.03;

/// Builds one page's layout.
pub fn build_page(
    page: &NormalizedPage,
    engine: Option<&EngineResponse>,
    page_count: usize,
    options: &ParseOptions,
) -> PageLayout {
    let regions = regions_for_page(engine, page.page, page_count);
    let engine_text = engine.and_then(|response| text_for_page(response, page.page, page_count));
    // A page whose text layer could not be read is still recoverable when the
    // OCR engine answered for it — that is exactly the scanned page. When it
    // answered nothing, the sanitized reason stands.
    if page.error.is_some() && regions.is_empty() && engine_text.is_none() {
        let reason = page.error.as_deref().unwrap_or("page has no readable text");
        return failed_page(page, reason);
    }
    // The page had no text layer and the engine answered: that is what
    // `OcrCompleted` reports, whether the answer carried boxes or only text.
    let from_engine = page.words.is_empty() && (!regions.is_empty() || engine_text.is_some());
    // What the engine saw: the unrotated frame of the stored page image.
    let (raw_width, raw_height) =
        geometry::visual_page_size(page.rotation_deg, page.width, page.height);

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
        if let Some(mut block) = tables::from_engine_region(region, raw_width, raw_height) {
            rotate_box(&mut block, page);
            blocks.push(block);
        }
    }
    // A page with a text layer keeps it: the engine's transcription of the
    // same page would only duplicate it. A text-less page adds whatever the
    // engine wrote that its regions did not already cover.
    if page.words.is_empty() {
        if let Some(text) = engine_text {
            if let Some(residual) = uncovered_text(text, &blocks) {
                blocks.extend(text_blocks(&residual));
            }
        }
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
        words: review_words(page, &regions),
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
        words: Vec::new(),
        error: Some(reason.to_string()),
    }
}

/// Word-level review units for one page (#4000).
///
/// Only entries from the engine's word list become candidates; layout regions
/// and table cells are not words for review. The id is derived from the page
/// and the engine's order, so it is stable across a re-render of the same
/// recorded run and never shared by two positions.
fn review_words(page: &NormalizedPage, regions: &[&EngineRegion]) -> Vec<ReviewWord> {
    regions
        .iter()
        .enumerate()
        .filter_map(|(index, region)| {
            if !region.word || region.text.trim().is_empty() {
                return None;
            }
            Some(ReviewWord {
                id: format!("p{}-w{}", page.page, index),
                text: region.text.clone(),
                bbox: region.bbox.and_then(|engine_box| engine_bbox(engine_box, page)),
                confidence: region.confidence,
                page: page.page,
            })
        })
        .collect()
}

/// The page's words: its own text layer plus every engine region that carries
/// a box. A region with cells becomes a table block instead, so its text is
/// not repeated as a paragraph; a region the text layer already contains is
/// dropped for the same reason.
fn combined_words(page: &NormalizedPage, regions: &[&EngineRegion]) -> Vec<NormalizedWord> {
    let mut words = page.words.clone();
    let layer_text = page
        .words
        .iter()
        .map(|word| word.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let layer_tokens = tokens(&layer_text);
    for region in regions {
        if region.word || !region.cells.is_empty() {
            continue;
        }
        let Some(engine_box) = region.bbox else {
            continue;
        };
        let Some(bbox) = engine_bbox(engine_box, page) else {
            continue;
        };
        let text = region.text.trim();
        let wanted = tokens(text);
        // The text layer already says this, whatever spacing the engine used.
        let covered = !wanted.is_empty() && wanted.iter().all(|token| layer_tokens.contains(token));
        if text.is_empty() || covered {
            continue;
        }
        words.push(NormalizedWord {
            text: region.text.clone(),
            bbox,
            font_ratio: ENGINE_FONT_RATIO,
            starts_line: true,
        });
    }
    words
}

/// An engine box mapped into the visual frame. The engine read the page image
/// as stored, so a `/Rotate`d page needs the same rotation the text layer gets.
fn engine_bbox(engine_box: EngineBox, page: &NormalizedPage) -> Option<BoundingBox> {
    let (raw_width, raw_height) =
        geometry::visual_page_size(page.rotation_deg, page.width, page.height);
    let unrotated = engine_box.to_bbox(raw_width, raw_height)?;
    Some(geometry::unrotated_box_to_visual(
        unrotated,
        page.rotation_deg,
        page.width,
        page.height,
    ))
}

/// Rotates an engine-built block's geometry (the block and every cell) into the
/// page's visual frame.
fn rotate_box(block: &mut Block, page: &NormalizedPage) {
    if page.rotation_deg % 360 == 0 {
        return;
    }
    block.bbox =
        geometry::unrotated_box_to_visual(block.bbox, page.rotation_deg, page.width, page.height);
    if let Some(cells) = block.cells.as_mut() {
        for cell in cells.iter_mut() {
            cell.bbox = geometry::unrotated_box_to_visual(
                cell.bbox,
                page.rotation_deg,
                page.width,
                page.height,
            );
        }
    }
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
        blocks.push(text_tables::to_block(table, lines.len()));
    }
    blocks
}

/// Engine lines the page's blocks do not already carry. An engine that answers
/// with both regions and a full transcription would otherwise duplicate every
/// paragraph; a line whose words all appear in one block is already covered.
fn uncovered_text(text: &str, blocks: &[Block]) -> Option<String> {
    let known = blocks
        .iter()
        .map(|block| tokens(&block.text))
        .collect::<Vec<Vec<String>>>();
    let residual = text
        .lines()
        .filter(|line| {
            let wanted = tokens(line);
            if wanted.is_empty() {
                return false;
            }
            !known
                .iter()
                .any(|block| wanted.iter().all(|token| block.contains(token)))
        })
        .collect::<Vec<&str>>();
    if residual.is_empty() {
        None
    } else {
        Some(residual.join("\n"))
    }
}

/// Lowercase alphanumeric words of a text, used to compare an engine line with
/// the block that already carries it.
fn tokens(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_lowercase())
        .collect()
}

/// Engine regions that belong to `page`. A region that names its own page
/// decides; otherwise the page it was nested under owns it. A region with no
/// page information at all only counts for a single-page document, so a
/// multi-page answer is never attributed to the wrong page.
pub(super) fn regions_for_page<'a>(
    engine: Option<&'a EngineResponse>,
    page: u32,
    page_count: usize,
) -> Vec<&'a EngineRegion> {
    let Some(response) = engine else {
        return Vec::new();
    };
    let mut regions: Vec<&EngineRegion> = Vec::new();
    for engine_page in &response.pages {
        for region in &engine_page.regions {
            let owner = region.page.or(engine_page.page);
            match owner {
                Some(owner) => {
                    if owner == page {
                        regions.push(region);
                    }
                }
                None => {
                    if page_count == 1 {
                        regions.push(region);
                    }
                }
            }
        }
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
