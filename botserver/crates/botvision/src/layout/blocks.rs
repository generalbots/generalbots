//! Words to layout blocks (#3091).
//!
//! Words become lines (shared baseline band), lines become blocks (paragraph
//! grouping), and every block gets a role from its geometry: font size against
//! the page median decides a heading, position on the page decides a header or
//! a footer, a leading marker decides a list item, and a page whose lines break
//! the printed rhythm while carrying few words is read as handwriting.
//!
//! [`build_lines`] and [`finish_blocks`] are public so the table detector can
//! consume the words it claims a table owns before the paragraph pass runs.

use super::geometry;
use super::raw::{NormalizedPage, NormalizedWord};
use super::types::{BboxSource, Block, BlockKind, BoundingBox};

/// A line of words sharing a baseline band.
#[derive(Debug, Clone)]
pub struct Line {
    pub bbox: BoundingBox,
    pub text: String,
    pub font_ratio: f32,
    pub word_count: usize,
    /// True when the source reported a hard line break here.
    pub hard_break_before: bool,
    /// True when the line's height or word count deviates from the page's
    /// printed lines — the handwriting signal.
    pub irregular: bool,
}

/// A group of lines that belongs to one block.
#[derive(Debug, Clone)]
pub struct BlockDraft {
    pub lines: Vec<Line>,
}

impl BlockDraft {
    fn bbox(&self) -> BoundingBox {
        let mut lines = self.lines.iter();
        let first = match lines.next() {
            Some(line) => line.bbox,
            None => return BoundingBox::new(0.0, 0.0, 0.0, 0.0),
        };
        lines.fold(first, |box_, line| box_.union(line.bbox))
    }

    fn text(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn median_font(&self) -> f32 {
        geometry::median(
            &self
                .lines
                .iter()
                .map(|line| line.font_ratio)
                .collect::<Vec<_>>(),
        )
    }

    fn word_count(&self) -> usize {
        self.lines.iter().map(|line| line.word_count).sum()
    }

    /// Fraction of lines that look hand-drawn rather than printed.
    fn irregular_ratio(&self) -> f32 {
        let irregular = self.lines.iter().filter(|line| line.irregular).count() as f32;
        irregular / self.lines.len().max(1) as f32
    }
}

/// Groups the page's words into lines.
pub fn build_lines(page: &NormalizedPage) -> Vec<Line> {
    let mut order: Vec<&NormalizedWord> = page.words.iter().collect();
    order.sort_by(|a, b| {
        a.bbox
            .center_y()
            .partial_cmp(&b.bbox.center_y())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.bbox
                    .x
                    .partial_cmp(&b.bbox.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let mut lines: Vec<Line> = Vec::new();
    let mut band: Option<BoundingBox> = None;
    for word in order {
        let forced = word.starts_line;
        let join = match band {
            Some(current) => {
                let tolerance = current.height.min(word.bbox.height).max(0.002);
                word.bbox.y < current.bottom() + tolerance
                    && word.bbox.bottom() > current.y - tolerance
            }
            None => false,
        };
        if forced || !join {
            band = Some(word.bbox);
            lines.push(Line {
                bbox: word.bbox,
                text: word.text.clone(),
                font_ratio: word.font_ratio,
                word_count: 1,
                hard_break_before: word.starts_line,
                irregular: false,
            });
            continue;
        }
        let current = match lines.last_mut() {
            Some(line) => line,
            None => continue,
        };
        let gap = word.bbox.x - current.bbox.right();
        let space_threshold = (current.bbox.height * 0.3).max(0.002);
        if gap > space_threshold {
            current.text.push(' ');
        }
        current.text.push_str(&word.text);
        current.bbox = current.bbox.union(word.bbox);
        current.font_ratio = current.font_ratio.max(word.font_ratio);
        current.word_count += 1;
        band = Some(current.bbox);
    }
    mark_irregular_lines(&mut lines);
    lines
}

/// Flags lines whose height breaks the page's printed rhythm while carrying
/// only a few words — the shape hand-drawn text leaves behind.
fn mark_irregular_lines(lines: &mut [Line]) {
    let heights: Vec<f32> = lines.iter().map(|line| line.bbox.height).collect();
    let median_height = geometry::median(&heights);
    if median_height <= 0.0 {
        return;
    }
    for line in lines.iter_mut() {
        let deviates =
            line.bbox.height > 1.35 * median_height || line.bbox.height < 0.6 * median_height;
        line.irregular = deviates && line.word_count <= 4;
    }
}

/// Groups lines into blocks and gives every block its role.
pub fn finish_blocks(lines: Vec<Line>) -> Vec<Block> {
    if lines.is_empty() {
        return Vec::new();
    }
    let median_font =
        geometry::median(&lines.iter().map(|line| line.font_ratio).collect::<Vec<_>>());
    group_lines(lines)
        .into_iter()
        .map(|draft| {
            let mut block = classify(draft, median_font);
            block.bbox_source = BboxSource::TextLayer;
            block
        })
        .collect()
}

/// Groups lines into blocks: a line joins the current block when it sits close
/// below it, continues its indent and keeps its type size.
fn group_lines(lines: Vec<Line>) -> Vec<BlockDraft> {
    let heights: Vec<f32> = lines.iter().map(|line| line.bbox.height).collect();
    let median_height = geometry::median(&heights).max(0.005);

    let mut drafts: Vec<BlockDraft> = Vec::new();
    for line in lines {
        let draft = BlockDraft {
            lines: vec![line.clone()],
        };
        let Some(last) = drafts.last_mut() else {
            drafts.push(draft);
            continue;
        };
        let Some(previous) = last.lines.last() else {
            drafts.push(draft);
            continue;
        };
        let gap = line.bbox.y - previous.bbox.bottom();
        let continues_indent = line.bbox.x >= previous.bbox.x - 0.004;
        let same_size = (line.font_ratio - previous.font_ratio).abs() <= 0.25 * previous.font_ratio;
        let merge = gap <= 1.25 * median_height
            && continues_indent
            && same_size
            && !line.hard_break_before
            && !is_marker_line(&line.text);
        if merge {
            last.lines.push(line);
        } else {
            drafts.push(draft);
        }
    }
    drafts
}

/// Gives a draft its role.
fn classify(draft: BlockDraft, median_font: f32) -> Block {
    let bbox = draft.bbox();
    let text = draft.text();
    let line_count = draft.lines.len() as u32;
    let size_ratio = if median_font > 0.0 {
        draft.median_font() / median_font
    } else {
        1.0
    };
    let first_on_page = bbox.y <= 0.02;
    let short = text.chars().count() <= 160;
    let concise = draft.word_count() <= 24;
    let hand_drawn = draft.irregular_ratio() >= 0.6 && line_count >= 2 && size_ratio < 1.2;

    let kind = if is_marker_line(text.lines().next().unwrap_or(text.as_str())) {
        BlockKind::ListItem
    } else if first_on_page && size_ratio >= 1.4 && short {
        BlockKind::Title
    } else if size_ratio >= 1.25 && line_count <= 2 && short && concise {
        BlockKind::Heading
    } else if hand_drawn {
        BlockKind::Handwriting
    } else if bbox.bottom() <= 0.075 {
        BlockKind::Header
    } else if bbox.y >= 0.925 {
        BlockKind::Footer
    } else {
        BlockKind::Text
    };

    Block {
        id: String::new(),
        kind,
        text,
        bbox,
        reading_order: 0,
        // A hand-drawn reading is a heuristic, so it never claims certainty.
        confidence: if kind == BlockKind::Handwriting {
            0.5
        } else {
            1.0
        },
        bbox_source: BboxSource::TextLayer,
        cells: None,
        latex: None,
    }
}

/// True when the text starts with a list marker.
fn is_marker_line(text: &str) -> bool {
    let trimmed = text.trim_start();
    let first = match trimmed.chars().next() {
        Some(first) => first,
        None => return false,
    };
    if matches!(first, '•' | '▪' | '‣' | '⁃' | '·' | '-' | '*') {
        return true;
    }
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    let head: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    if head.is_empty() {
        return false;
    }
    matches!(trimmed[head.len()..].chars().next(), Some('.') | Some(')'))
}
