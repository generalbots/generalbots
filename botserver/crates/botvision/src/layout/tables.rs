//! Table detection for the layout parser (#3091).
//!
//! Two paths, one output shape:
//!
//! * the engine reports a table region with its cells — those cells win, with
//!   the boxes the engine measured;
//! * otherwise the geometry decides: rows are bands of words that share a
//!   baseline, and a column separator is a vertical gap that repeats across
//!   most of those rows. Because the gap has to *repeat*, a full-width title
//!   above the table cannot hide the columns, and two columns of prose — whose
//!   baselines never align — are not mistaken for a table.
//!
//! The cells are the intersections: row-major, each with its own box, which is
//! what the structured JSON export and the markdown pipe table are built from.

use super::geometry;
use super::ocr::{EngineCell, EngineRegion};
use super::raw::{NormalizedPage, NormalizedWord};
use super::types::{BboxSource, Block, BlockKind, BoundingBox, TableCell};

/// Narrowest vertical gap that may separate two columns, in page fractions.
const MIN_SEPARATOR: f32 = 0.08;
/// Width of one histogram bucket, in page fractions.
const BUCKET: f32 = 0.005;
/// Rows that must repeat a gap before it is a column separator.
const SEPARATOR_ROW_SHARE: f32 = 0.6;
/// Fraction of a page's rows that must span two columns for it to be a table.
const TABLE_ROW_SHARE: f32 = 0.6;
/// Fraction of the grid that must carry text.
const MIN_FILLED_CELLS: f32 = 0.5;

/// A table found from geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableDraft {
    pub bbox: BoundingBox,
    pub rows: Vec<Vec<TableCell>>,
}

/// What a detection pass found.
#[derive(Debug, Clone, Default)]
pub struct Detection {
    /// Tables recovered from geometry.
    pub drafts: Vec<TableDraft>,
    /// Word indexes the tables consumed; the paragraph pass must skip them, so
    /// a table is never also a text block.
    pub consumed: Vec<usize>,
}

/// Detects tables from the page geometry.
pub fn detect(page: &NormalizedPage) -> Detection {
    let mut detection = Detection::default();
    let words = &page.words;
    if words.len() < 4 {
        return detection;
    }

    let rows = cluster_rows(words);
    if rows.len() < 2 {
        return detection;
    }
    let separators = column_separators(&rows, words);
    if separators.len() < 1 {
        return detection;
    }

    let mut cuts = separators;
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let bands = bands_between_cuts(&rows, words, &cuts);
    if bands.len() < 2 {
        return detection;
    }

    let mut table_rows: Vec<&Vec<usize>> = Vec::new();
    for row in &rows {
        // A row whose words straddle a column separator is a full-width line
        // (a title, a note) sitting above or below the table, not a row of it.
        let straddles = row.iter().any(|index| {
            cuts.iter()
                .any(|cut| words[*index].bbox.x < *cut && words[*index].bbox.right() > *cut)
        });
        let filled = row
            .iter()
            .filter_map(|index| band_of(words[*index].bbox.center_x(), &bands))
            .collect::<std::collections::HashSet<usize>>();
        if !straddles && filled.len() >= 2 {
            table_rows.push(row);
        }
    }
    if table_rows.len() < 2 {
        return detection;
    }
    if (table_rows.len() as f32 / rows.len() as f32) < TABLE_ROW_SHARE {
        return detection;
    }

    let mut cells: Vec<Vec<TableCell>> = Vec::with_capacity(table_rows.len());
    let mut filled = 0usize;
    let mut bbox: Option<BoundingBox> = None;
    let mut consumed: Vec<usize> = Vec::new();
    for (row_index, row) in table_rows.iter().enumerate() {
        let mut line_row: Vec<TableCell> = Vec::with_capacity(bands.len());
        for (column, (start, end)) in bands.iter().enumerate() {
            let mut members: Vec<usize> = row
                .iter()
                .copied()
                .filter(|index| band_of(words[*index].bbox.center_x(), &bands) == Some(column))
                .collect();
            members.sort_by(|a, b| {
                words[*a]
                    .bbox
                    .x
                    .partial_cmp(&words[*b].bbox.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let text = members
                .iter()
                .map(|index| words[*index].text.clone())
                .collect::<Vec<_>>()
                .join(" ");
            let cell_bbox = members
                .iter()
                .fold(None, |current: Option<BoundingBox>, index| {
                    Some(match current {
                        Some(found) => found.union(words[*index].bbox),
                        None => words[*index].bbox,
                    })
                })
                .unwrap_or_else(|| BoundingBox::new(*start, 0.0, end - start, 0.0));
            if !text.trim().is_empty() {
                filled += 1;
            }
            bbox = Some(match bbox {
                Some(current) => current.union(cell_bbox),
                None => cell_bbox,
            });
            consumed.extend(members.iter().copied());
            line_row.push(TableCell {
                row: row_index as u32,
                column: column as u32,
                text,
                bbox: cell_bbox,
                row_span: 1,
                column_span: 1,
            });
        }
        cells.push(line_row);
    }

    let total = table_rows.len() * bands.len();
    if (filled as f32 / total.max(1) as f32) < MIN_FILLED_CELLS {
        return detection;
    }
    detection.drafts.push(TableDraft {
        bbox: bbox.unwrap_or_else(|| BoundingBox::new(0.0, 0.0, 1.0, 1.0)),
        rows: cells,
    });
    detection.consumed = consumed;
    detection
}

/// Groups words into rows by baseline overlap.
fn cluster_rows(words: &[NormalizedWord]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..words.len()).collect();
    order.sort_by(|a, b| {
        words[*a]
            .bbox
            .center_y()
            .partial_cmp(&words[*b].bbox.center_y())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                words[*a]
                    .bbox
                    .x
                    .partial_cmp(&words[*b].bbox.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let heights: Vec<f32> = words.iter().map(|word| word.bbox.height).collect();
    let median_height = geometry::median(&heights).max(0.004);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut band: Option<BoundingBox> = None;
    for index in order {
        let box_ = words[index].bbox;
        let joins = match band {
            Some(current) => {
                let tolerance = current.height.min(box_.height).max(0.002);
                box_.y < current.bottom() + tolerance && box_.bottom() > current.y - tolerance
            }
            None => false,
        };
        if joins {
            if let Some(row) = rows.last_mut() {
                row.push(index);
            }
            band = band.map(|current| current.union(box_));
        } else {
            rows.push(vec![index]);
            band = Some(box_);
        }
    }
    rows
}

/// Column separators: gaps inside a row that repeat across enough rows.
fn column_separators(rows: &[Vec<usize>], words: &[NormalizedWord]) -> Vec<f32> {
    let buckets = (1.0f32 / BUCKET).round() as usize;
    let mut hits = vec![0usize; buckets];
    let needed = ((rows.len() as f32) * SEPARATOR_ROW_SHARE).ceil() as usize;
    let needed = needed.max(2).min(rows.len());

    for row in rows {
        let intervals = row
            .iter()
            .map(|index| (words[*index].bbox.x, words[*index].bbox.right()))
            .collect::<Vec<_>>();
        let left = intervals
            .iter()
            .map(|(start, _)| *start)
            .fold(f32::MAX, f32::min);
        let right = intervals.iter().map(|(_, end)| *end).fold(0.0f32, f32::max);
        for (start, end) in geometry::uncovered_gaps(&intervals, MIN_SEPARATOR) {
            if start < left - 0.001 || end > right + 0.001 {
                continue;
            }
            let first = (start / BUCKET).ceil() as usize;
            let last = ((end / BUCKET).floor() as usize).min(buckets - 1);
            for bucket in first..=last {
                hits[bucket] += 1;
            }
        }
    }

    let mut separators: Vec<f32> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for (bucket, count) in hits.iter().enumerate() {
        if *count >= needed {
            run = Some(match run {
                Some((first, _)) => (first, bucket),
                None => (bucket, bucket),
            });
        } else if let Some((first, last)) = run.take() {
            let start = first as f32 * BUCKET;
            let end = (last + 1) as f32 * BUCKET;
            separators.push((start + end) / 2.0);
        }
    }
    if let Some((first, last)) = run {
        let start = first as f32 * BUCKET;
        let end = (last + 1) as f32 * BUCKET;
        separators.push((start + end) / 2.0);
    }
    separators
}

/// Column bands: the table's own extent split at every separator.
fn bands_between_cuts(
    rows: &[Vec<usize>],
    words: &[NormalizedWord],
    cuts: &[f32],
) -> Vec<(f32, f32)> {
    let mut left = f32::MAX;
    let mut right = 0.0f32;
    for row in rows {
        for index in row {
            left = left.min(words[*index].bbox.x);
            right = right.max(words[*index].bbox.right());
        }
    }
    if !(right > left) {
        return Vec::new();
    }
    let mut cuts: Vec<f32> = cuts
        .iter()
        .copied()
        .filter(|cut| *cut > left && *cut < right)
        .collect();
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    cuts.dedup_by(|a, b| (*a - *b).abs() < f32::EPSILON);

    let mut bands = Vec::with_capacity(cuts.len() + 1);
    let mut start = left;
    for cut in cuts {
        bands.push((start, cut));
        start = cut;
    }
    bands.push((start, right));
    bands
}

/// Band that contains `x`, if any.
fn band_of(x: f32, bands: &[(f32, f32)]) -> Option<usize> {
    bands
        .iter()
        .position(|(start, end)| x >= *start && x < *end)
        .or_else(|| bands.iter().position(|(_, end)| x <= *end))
}

/// Builds a table block from an engine region that reported its cells.
pub fn from_engine_region(
    region: &EngineRegion,
    page_width: f32,
    page_height: f32,
) -> Option<Block> {
    if region.cells.is_empty() {
        return None;
    }
    let table_bbox = region
        .bbox
        .and_then(|found| found.to_bbox(page_width, page_height));
    let columns = region
        .cells
        .iter()
        .map(|cell| cell.column)
        .max()
        .map(|max| max + 1)
        .unwrap_or(1);
    let rows = region
        .cells
        .iter()
        .map(|cell| cell.row)
        .max()
        .map(|max| max + 1)
        .unwrap_or(1);

    let mut block_bbox: Option<BoundingBox> = table_bbox;
    let mut text_rows: Vec<String> = Vec::new();
    let mut cells: Vec<TableCell> = Vec::with_capacity(region.cells.len());
    let mut sorted: Vec<&EngineCell> = region.cells.iter().collect();
    sorted.sort_by(|a, b| a.row.cmp(&b.row).then_with(|| a.column.cmp(&b.column)));
    for cell in sorted {
        let cell_bbox = match cell
            .bbox
            .and_then(|found| found.to_bbox(page_width, page_height))
        {
            Some(found) => found,
            None => spread(table_bbox, cell.row, cell.column, rows, columns),
        };
        block_bbox = Some(match block_bbox {
            Some(current) => current.union(cell_bbox),
            None => cell_bbox,
        });
        while text_rows.len() <= cell.row as usize {
            text_rows.push(String::new());
        }
        if !text_rows[cell.row as usize].is_empty() {
            text_rows[cell.row as usize].push_str(" | ");
        }
        text_rows[cell.row as usize].push_str(cell.text.trim());
        cells.push(TableCell {
            row: cell.row,
            column: cell.column,
            text: cell.text.trim().to_string(),
            bbox: cell_bbox,
            row_span: 1,
            column_span: 1,
        });
    }

    Some(Block {
        id: String::new(),
        kind: BlockKind::Table,
        text: text_rows.join("\n"),
        bbox: block_bbox.unwrap_or_else(|| BoundingBox::new(0.0, 0.0, 1.0, 1.0)),
        reading_order: 0,
        confidence: region.confidence.unwrap_or(0.9),
        bbox_source: BboxSource::Engine,
        cells: Some(cells),
        latex: None,
    })
}

/// Splits a table box evenly when the engine reported cells without boxes.
fn spread(
    table: Option<BoundingBox>,
    row: u32,
    column: u32,
    rows: u32,
    columns: u32,
) -> BoundingBox {
    let table = table.unwrap_or_else(|| BoundingBox::new(0.0, 0.0, 1.0, 1.0));
    let width = table.width / columns.max(1) as f32;
    let height = table.height / rows.max(1) as f32;
    BoundingBox::new(
        table.x + width * column as f32,
        table.y + height * row as f32,
        width,
        height,
    )
}
