//! Special block roles for the layout parser (#3091): engine labels, stamps
//! and captions.
//!
//! Stamps are detected from geometry — a short block drawn almost entirely on
//! top of another one is the "PAID" mark over the printed line, not a
//! paragraph — so the rule holds even when the engine reports no label at all.

use super::types::{Block, BlockKind};

/// Maps an engine-side classification onto a block role. Unknown labels stay
/// `None` and keep the role the geometry gave them.
pub fn kind_from_label(label: &str) -> Option<BlockKind> {
    let lowered = label.trim().to_lowercase();
    match lowered.as_str() {
        "title" | "heading" | "header" | "section" | "section_header" => Some(BlockKind::Heading),
        "text" | "paragraph" | "body" | "plain_text" | "plain" => Some(BlockKind::Text),
        "table" | "table region" => Some(BlockKind::Table),
        "formula" | "equation" | "math" => Some(BlockKind::Formula),
        "image" | "figure" | "picture" | "photo" => Some(BlockKind::Image),
        "handwriting" | "handwritten" | "hand" => Some(BlockKind::Handwriting),
        "stamp" | "seal" | "signature" => Some(BlockKind::Stamp),
        "caption" => Some(BlockKind::Caption),
        "footer" | "page_number" | "page-number" => Some(BlockKind::Footer),
        "list" | "list_item" | "bullet" => Some(BlockKind::ListItem),
        _ => None,
    }
}

/// How much of a block must sit on top of another one before it is a stamp.
const STAMP_OVERLAP: f32 = 0.6;

/// Promotes text blocks that are drawn over another block to stamps.
pub fn detect_stamps(blocks: &mut [Block]) {
    let mut promotions: Vec<usize> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        if !matches!(block.kind, BlockKind::Text | BlockKind::Heading) {
            continue;
        }
        let covered = blocks.iter().enumerate().any(|(other_index, other)| {
            other_index != index
                && other.kind != BlockKind::Table
                && block.bbox.area() <= other.bbox.area()
                && block.bbox.overlap_ratio(other.bbox) >= STAMP_OVERLAP
        });
        if covered {
            promotions.push(index);
        }
    }
    for index in promotions {
        blocks[index].kind = BlockKind::Stamp;
        blocks[index].confidence = 0.6;
    }
}

/// How far below an image or a table a caption may sit.
const CAPTION_DISTANCE: f32 = 0.03;
/// Maximum length of a caption.
const CAPTION_MAX_CHARS: usize = 140;

/// Marks the short block that follows an image or a table as its caption.
pub fn detect_captions(blocks: &mut [Block]) {
    let mut captions: Vec<usize> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        if !matches!(block.kind, BlockKind::Image | BlockKind::Table) {
            continue;
        }
        let below = blocks.iter().enumerate().position(|(other_index, other)| {
            other_index != index
                && other.kind == BlockKind::Text
                && other.bbox.y >= block.bbox.bottom()
                && other.bbox.y - block.bbox.bottom() <= CAPTION_DISTANCE
                && other.text.chars().count() <= CAPTION_MAX_CHARS
        });
        if let Some(found) = below {
            captions.push(found);
        }
    }
    for index in captions {
        blocks[index].kind = BlockKind::Caption;
    }
}
