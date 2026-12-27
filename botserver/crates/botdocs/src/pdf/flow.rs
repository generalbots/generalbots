//! Block → page flow: wrapping and deterministic pagination.
//!
//! Pagination is driven by real line heights instead of a fixed
//! `LINES_PER_PAGE` count, so a document with headings and list items never
//! pushes its last line past the bottom margin (#2251). A page-break block
//! always starts a new page (#2250).
//!
//! Short blocks are kept together: if a paragraph, list item or heading does
//! not fit in the space left on the page it moves whole to the next one. Long
//! blocks split line by line, which is what a word processor does.

use super::blocks::{Block, BlockKind};
use super::model::{
    Line, Page, PageGeometry, PlacedImage, Rule, Segment, Tag, BODY_LEADING,
};
use super::style::{pieces, segment_for, style_for, tag_for, Piece};
use super::text::measure;

/// A line produced by wrapping, before it gets a position on a page.
pub(crate) struct PreparedLine {
    pub(crate) x: f32,
    pub(crate) size: f32,
    pub(crate) leading: f32,
    pub(crate) width: f32,
    pub(crate) segments: Vec<Segment>,
    pub(crate) tag: Tag,
}

/// Blocks at most this many lines long are moved whole to the next page.
const KEEP_TOGETHER_LINES: usize = 8;
/// A heading keeps at least this much body text with it.
pub(crate) const HEADING_RESERVE: f32 = BODY_LEADING * 2.0;

pub(crate) struct Layouter {
    pages: Vec<Page>,
    current: Page,
    y: f32,
    top: f32,
    bottom: f32,
    width: f32,
    height: f32,
    margin: f32,
    block_seq: usize,
}

impl Layouter {
    #[cfg(test)]
    pub(crate) fn new_with_bounds(top: f32, bottom: f32) -> Self {
        Self::new_with_geometry(PageGeometry::default(), top, bottom)
    }

    pub(crate) fn new_with_geometry(geometry: PageGeometry, top: f32, bottom: f32) -> Self {
        Self {
            pages: Vec::new(),
            current: Page::with_geometry(geometry.width, geometry.height, geometry.margin),
            y: top,
            top,
            bottom,
            width: geometry.width,
            height: geometry.height,
            margin: geometry.margin,
            block_seq: 0,
        }
    }

    pub(crate) fn content_width(&self) -> f32 {
        self.width - self.margin * 2.0
    }

    pub(crate) fn content_left(&self) -> f32 {
        self.margin
    }

    pub(crate) fn content_bottom(&self) -> f32 {
        self.bottom
    }

    pub(crate) fn content_top(&self) -> f32 {
        self.top
    }

    pub(crate) fn cursor(&self) -> f32 {
        self.y
    }

    pub(crate) fn set_cursor(&mut self, y: f32) {
        self.y = y;
    }

    pub(crate) fn page_is_empty(&self) -> bool {
        self.current.is_empty()
    }

    pub(crate) fn start_page(&mut self) {
        self.new_page();
    }

    /// Appends a line whose position was computed by the caller (tables).
    pub(crate) fn push_at(&mut self, line: Line) {
        self.current.lines.push(line);
    }

    /// Appends an image whose position was computed by the caller.
    pub(crate) fn push_image(&mut self, image: PlacedImage) {
        self.current.images.push(image);
    }

    /// Appends a table border rule computed by the table layout.
    pub(crate) fn push_rule(&mut self, rule: Rule) {
        self.current.rules.push(rule);
    }

    fn new_page(&mut self) {
        let page = std::mem::replace(
            &mut self.current,
            Page::with_geometry(self.width, self.height, self.margin),
        );
        self.pages.push(page);
        self.y = self.top;
    }

    pub(crate) fn page_break(&mut self) {
        if !self.current.is_empty() {
            self.new_page();
        }
    }

    /// Places prepared lines, moving a keep-together block to a new page when
    /// it does not fit in the space that is left.
    fn place(
        &mut self,
        prepared: Vec<PreparedLine>,
        keep_together: bool,
        reserve: f32,
        anchor: Option<String>,
        link: Option<String>,
    ) {
        if prepared.is_empty() {
            return;
        }
        let height: f32 = prepared.iter().map(|line| line.leading).sum::<f32>() + reserve;
        let body = self.top - self.bottom;
        let overflows = self.y - height < self.bottom;
        // A block taller than a whole page cannot be kept together; splitting
        // it is the only way to lay it out at all.
        let movable = keep_together || height <= body;
        if overflows && movable && !self.current.is_empty() {
            self.new_page();
        }

        let mut anchor = anchor;
        let block = self.block_seq;
        for item in prepared {
            if self.y < self.bottom && !self.current.is_empty() {
                self.new_page();
            }
            let y = self.y;
            self.current.lines.push(Line {
                x: item.x,
                y,
                size: item.size,
                segments: item.segments,
                width: item.width,
                link: link.clone(),
                tag: Some(item.tag),
                block,
            });
            if let Some(name) = anchor.take() {
                self.current.anchors.push((name, y));
            }
            self.y -= item.leading;
        }
    }

    pub(crate) fn add_block(&mut self, block: &Block) {
        self.add_block_with_next(block, true);
    }

    /// Adds one block. `keep_with_next_target` is false when the next block is
    /// an explicit page break (or there is none), so a heading is not pushed
    /// onto an extra page just to reserve space that the break discards.
    pub(crate) fn add_block_with_next(&mut self, block: &Block, keep_with_next_target: bool) {
        self.block_seq += 1;
        match &block.kind {
            BlockKind::Table(table) => {
                if !self.current.is_empty() {
                    self.y -= 6.0;
                }
                let block = self.block_seq;
                self.add_table(table, block);
                self.y -= 8.0;
                return;
            }
            BlockKind::Image { src, alt } => {
                self.add_image(src, alt);
                return;
            }
            BlockKind::Unsupported { tag } => {
                self.add_placeholder(tag);
                return;
            }
            _ => {}
        }

        let style = style_for(&block.kind);
        if !self.current.is_empty() {
            self.y -= style.space_before;
        }
        let prepared = wrap_block(block, self.width, self.margin);
        let is_heading = matches!(block.kind, BlockKind::Heading(_));
        let keep_together = is_heading || prepared.len() <= KEEP_TOGETHER_LINES;
        let reserve = if is_heading && keep_with_next_target {
            HEADING_RESERVE
        } else {
            0.0
        };
        let anchor = block.anchor.clone();
        let link = block.link.clone();
        self.place(prepared, keep_together, reserve, anchor, link);
        self.y -= style.space_after;
    }

    fn add_placeholder(&mut self, tag: &str) {
        let label = format!("[object: {tag}]");
        let size = super::model::BODY_SIZE;
        let prepared = vec![PreparedLine {
            x: self.margin,
            size,
            leading: BODY_LEADING,
            width: measure(&label, size, false, false),
            segments: vec![Segment {
                text: label,
                bold: false,
                italic: true,
                mono: false,
            }],
            tag: Tag::P,
        }];
        self.place(prepared, true, 0.0, None, None);
    }

    fn add_image(&mut self, src: &str, alt: &str) {
        let jpeg = super::image::decode_jpeg_data_uri(src);
        let info = jpeg.as_deref().and_then(super::image::jpeg_info);
        let max_width = self.content_width();
        let max_height = (self.top - self.bottom).min(self.height / 2.0);
        let (width, height) = match info {
            Some(info) if info.width > 0 && info.height > 0 => {
                let scale = (max_width / info.width as f32)
                    .min(max_height / info.height as f32)
                    .min(1.0);
                (
                    (info.width as f32 * scale).max(24.0),
                    (info.height as f32 * scale).max(24.0),
                )
            }
            _ => (max_width.min(320.0), 140.0),
        };
        if self.y - height < self.bottom && !self.current.is_empty() {
            self.new_page();
        }
        let y = (self.y - height).max(self.bottom);
        self.push_image(PlacedImage {
            x: self.margin,
            y,
            width,
            height,
            alt: alt.to_string(),
            jpeg,
            block: self.block_seq,
        });
        self.y = y - 8.0;
    }

    pub(crate) fn finish(mut self) -> Vec<Page> {
        if !self.current.is_empty() {
            self.pages.push(self.current);
        }
        if self.pages.is_empty() {
            // An empty document is still one printable page.
            self.pages
                .push(Page::with_geometry(self.width, self.height, self.margin));
        }
        self.pages
    }
}

/// Wraps one block's inline content into lines, not yet placed on a page.
pub(crate) fn wrap_block(block: &Block, page_width: f32, margin: f32) -> Vec<PreparedLine> {
    let style = style_for(&block.kind);
    let tag = tag_for(&block.kind);
    let base_x = margin + style.indent;
    let hanging_x = base_x + style.hanging;
    let mut out: Vec<PreparedLine> = Vec::new();
    let mut line: Vec<Segment> = Vec::new();
    let mut line_width = 0.0;
    let mut x = base_x;
    let mut available = page_width - margin - x;

    if let Some(marker) = style.marker.as_deref() {
        // The separating space is added with the first word, so the marker
        // never yields a double space in the text stream.
        let width = measure(marker, style.size, style.bold, false)
            + measure(" ", style.size, style.bold, false);
        line.push(segment_for(marker.to_string(), &style, false, false, false));
        line_width += width;
    }

    for piece in pieces(block) {
        match piece {
            Piece::Break => {
                flush_line(&mut out, &mut line, x, line_width, &style, &tag);
                x = hanging_x;
                available = page_width - margin - x;
                line_width = 0.0;
            }
            Piece::Word {
                text,
                bold,
                italic,
                mono,
            } => {
                let width = measure(&text, style.size, style.bold || bold, style.mono || mono);
                let space = if line.is_empty() {
                    0.0
                } else {
                    measure(" ", style.size, style.bold, style.mono)
                };
                if !line.is_empty() && line_width + space + width > available {
                    flush_line(&mut out, &mut line, x, line_width, &style, &tag);
                    x = hanging_x;
                    available = page_width - margin - x;
                    line_width = 0.0;
                }
                if !line.is_empty() {
                    if let Some(last) = line.last_mut() {
                        last.text.push(' ');
                    }
                    line_width += measure(" ", style.size, style.bold, style.mono);
                }
                let segment = segment_for(text, &style, bold, italic, mono);
                match line.last_mut() {
                    Some(last)
                        if last.bold == segment.bold
                            && last.italic == segment.italic
                            && last.mono == segment.mono =>
                    {
                        last.text.push_str(&segment.text);
                    }
                    _ => line.push(segment),
                }
                line_width += width;
            }
        }
    }
    flush_line(&mut out, &mut line, x, line_width, &style, &tag);
    out
}

/// Emits one wrapped line, if any text accumulated.
fn flush_line(
    out: &mut Vec<PreparedLine>,
    segments: &mut Vec<Segment>,
    x: f32,
    width: f32,
    style: &super::style::Style,
    tag: &Tag,
) {
    if segments.is_empty() {
        return;
    }
    let segments = std::mem::take(segments);
    out.push(PreparedLine {
        x,
        size: style.size,
        leading: style.leading,
        width,
        segments,
        tag: tag.clone(),
    });
}
