//! Typographic style of a block and the flattening of inline runs to words.

use super::blocks::{Block, BlockKind};
use super::model::{BODY_LEADING, BODY_SIZE, LIST_INDENT, Segment, Tag};

/// Visual parameters of a block, independent of pagination.
pub(crate) struct Style {
    pub(crate) size: f32,
    pub(crate) leading: f32,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) mono: bool,
    pub(crate) indent: f32,
    pub(crate) hanging: f32,
    pub(crate) space_before: f32,
    pub(crate) space_after: f32,
    pub(crate) marker: Option<String>,
}

pub(crate) fn style_for(kind: &BlockKind) -> Style {
    match kind {
        BlockKind::Heading(level) => {
            let (size, before, after) = match level {
                1 => (18.0, 14.0, 7.0),
                2 => (14.5, 11.0, 5.0),
                3 => (12.5, 9.0, 4.0),
                _ => (11.0, 7.0, 3.0),
            };
            Style {
                size,
                leading: size * 1.35,
                bold: true,
                italic: false,
                mono: false,
                indent: 0.0,
                hanging: 0.0,
                space_before: before,
                space_after: after,
                marker: None,
            }
        }
        BlockKind::ListItem { indent, marker } => Style {
            size: BODY_SIZE,
            leading: BODY_LEADING,
            bold: false,
            italic: false,
            mono: false,
            indent: *indent as f32 * LIST_INDENT,
            hanging: LIST_INDENT,
            space_before: 0.0,
            space_after: 2.0,
            marker: Some(marker.clone()),
        },
        BlockKind::Blockquote => Style {
            size: BODY_SIZE,
            leading: BODY_LEADING,
            bold: false,
            italic: true,
            mono: false,
            indent: 24.0,
            hanging: 0.0,
            space_before: 4.0,
            space_after: 6.0,
            marker: None,
        },
        BlockKind::Code => Style {
            size: 9.5,
            leading: 12.5,
            bold: false,
            italic: false,
            mono: true,
            indent: 10.0,
            hanging: 0.0,
            space_before: 4.0,
            space_after: 4.0,
            marker: None,
        },
        BlockKind::Paragraph | BlockKind::PageBreak | BlockKind::Table(_)
        | BlockKind::Image { .. } | BlockKind::Unsupported { .. } => Style {
            size: BODY_SIZE,
            leading: BODY_LEADING,
            bold: false,
            italic: false,
            mono: false,
            indent: 0.0,
            hanging: 0.0,
            space_before: 0.0,
            space_after: 5.0,
            marker: None,
        },
    }
}

/// Structure tag for a block. Tables and images provide their own tags.
pub(crate) fn tag_for(kind: &BlockKind) -> Tag {
    match kind {
        BlockKind::Heading(level) => Tag::H(*level),
        BlockKind::ListItem { .. } => Tag::Li,
        BlockKind::Blockquote => Tag::BlockQuote,
        BlockKind::Code => Tag::Code,
        BlockKind::Paragraph | BlockKind::PageBreak => Tag::P,
        BlockKind::Table(_) => Tag::Td,
        BlockKind::Image { .. } => Tag::Figure,
        BlockKind::Unsupported { .. } => Tag::P,
    }
}

/// Applies `style` (block defaults + run emphasis) to one output segment.
pub(crate) fn segment_for(
    text: String,
    style: &Style,
    bold: bool,
    italic: bool,
    mono: bool,
) -> Segment {
    Segment {
        text,
        bold: style.bold || bold,
        italic: style.italic || italic,
        mono: style.mono || mono,
    }
}

/// Flattened inline content: a word or a hard break (`<br>`).
pub(crate) enum Piece {
    Word {
        text: String,
        bold: bool,
        italic: bool,
        mono: bool,
    },
    Break,
}

/// Flattens the block's runs into words; `\n` (from `<br>`) is a hard break.
pub(crate) fn pieces(block: &Block) -> Vec<Piece> {
    let mut out = Vec::new();
    for run in &block.runs {
        let mut word = String::new();
        for ch in run.text.chars() {
            if ch == '\n' {
                if !word.is_empty() {
                    out.push(Piece::Word {
                        text: std::mem::take(&mut word),
                        bold: run.bold,
                        italic: run.italic,
                        mono: run.mono,
                    });
                }
                out.push(Piece::Break);
            } else if ch.is_whitespace() {
                if !word.is_empty() {
                    out.push(Piece::Word {
                        text: std::mem::take(&mut word),
                        bold: run.bold,
                        italic: run.italic,
                        mono: run.mono,
                    });
                }
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            out.push(Piece::Word {
                text: word,
                bold: run.bold,
                italic: run.italic,
                mono: run.mono,
            });
        }
    }
    out
}
