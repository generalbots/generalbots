//! Reading order for the layout parser (#3091).
//!
//! Single-column pages read top to bottom. A page whose vertical gaps are never
//! crossed by a block is a two-column page: the left column first, then the
//! right, with the blocks that span both columns (a title, a wide table) kept
//! before or after the columns by where they sit.

use super::geometry;
use super::types::Block;

/// Narrowest vertical gap that may separate two columns, in page fractions.
const MIN_COLUMN_GAP: f32 = 0.05;
/// Blocks each side of a gap before the page counts as two-column.
const MIN_BLOCKS_PER_SIDE: usize = 2;

/// Orders a page's blocks and stamps their stable ids.
pub fn order_blocks(page: u32, blocks: Vec<Block>) -> Vec<Block> {
    if blocks.len() < 2 {
        return blocks
            .into_iter()
            .enumerate()
            .map(|(index, mut block)| {
                block.reading_order = index as u32;
                block.id = format!("p{page}-b{index}");
                block
            })
            .collect();
    }

    let separator = column_separator(&blocks);
    let mut ordered = match separator {
        Some(cut) => split_at_columns(&blocks, cut),
        None => {
            let mut sorted = blocks;
            sorted.sort_by(|a, b| {
                a.bbox
                    .y
                    .partial_cmp(&b.bbox.y)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        a.bbox
                            .x
                            .partial_cmp(&b.bbox.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            });
            sorted
        }
    };

    ordered
        .drain(..)
        .enumerate()
        .map(|(index, mut block)| {
            block.reading_order = index as u32;
            block.id = format!("p{page}-b{index}");
            block
        })
        .collect()
}

/// The `x` of the column split, when the page really has two columns.
fn column_separator(blocks: &[Block]) -> Option<f32> {
    let intervals = blocks
        .iter()
        .map(|block| (block.bbox.x, block.bbox.right()))
        .collect::<Vec<_>>();
    let gaps = geometry::uncovered_gaps(&intervals, MIN_COLUMN_GAP);
    let (start, end) = gaps.into_iter().max_by(|a, b| {
        (a.1 - a.0)
            .partial_cmp(&(b.1 - b.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    })?;
    let cut = (start + end) / 2.0;

    let left = blocks
        .iter()
        .filter(|block| block.bbox.right() <= start + 0.001)
        .count();
    let right = blocks
        .iter()
        .filter(|block| block.bbox.x >= end - 0.001)
        .count();
    if left < MIN_BLOCKS_PER_SIDE || right < MIN_BLOCKS_PER_SIDE {
        return None;
    }
    let spanning = blocks
        .iter()
        .filter(|block| block.bbox.x < start && block.bbox.right() > end)
        .count();
    if spanning * 4 > blocks.len() {
        return None;
    }
    Some(cut)
}

/// Splits a two-column page into spanning-above, left column, right column and
/// spanning-below.
fn split_at_columns(blocks: &[Block], cut: f32) -> Vec<Block> {
    let mut column_top = 1.0f32;
    let mut column_bottom = 0.0f32;
    for block in blocks {
        if block.bbox.x < cut && block.bbox.right() > cut {
            continue;
        }
        column_top = column_top.min(block.bbox.y);
        column_bottom = column_bottom.max(block.bbox.bottom());
    }

    let mut above: Vec<&Block> = Vec::new();
    let mut left: Vec<&Block> = Vec::new();
    let mut right: Vec<&Block> = Vec::new();
    let mut below: Vec<&Block> = Vec::new();
    for block in blocks {
        let spanning = block.bbox.x < cut && block.bbox.right() > cut;
        if spanning && block.bbox.bottom() <= column_top + 0.001 {
            above.push(block);
        } else if spanning && block.bbox.y >= column_bottom - 0.001 {
            below.push(block);
        } else if block.bbox.center_x() < cut {
            left.push(block);
        } else {
            right.push(block);
        }
    }
    let by_position = |blocks: &mut Vec<&Block>| {
        blocks.sort_by(|a, b| {
            a.bbox
                .y
                .partial_cmp(&b.bbox.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.bbox
                        .x
                        .partial_cmp(&b.bbox.x)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    };
    by_position(&mut above);
    by_position(&mut left);
    by_position(&mut right);
    by_position(&mut below);

    let mut ordered = Vec::with_capacity(blocks.len());
    for group in [above, left, right, below] {
        for block in group {
            ordered.push(block.clone());
        }
    }
    ordered
}
