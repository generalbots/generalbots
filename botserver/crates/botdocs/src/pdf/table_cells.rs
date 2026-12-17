//! Structured table-cell content (#4209): paragraphs, nested blocks and
//! formatted inline runs wrapped to a column width.

use super::blocks::InlineRun;
use super::model::Segment;
use super::text::measure;

pub(crate) const TABLE_SIZE: f32 = 9.5;
pub(crate) const TABLE_LEADING: f32 = 12.0;
/// Horizontal padding inside a cell (half on each side).
pub(crate) const CELL_GAP: f32 = 8.0;
pub(crate) const ROW_PADDING: f32 = 4.0;
pub(crate) const MIN_COLUMN: f32 = 36.0;

/// Logical block inside a table cell. Paragraph boundaries stay distinct
/// instead of concatenating cell text into one flat string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellBlockKind {
    Paragraph,
    ListItem { indent: u8, marker: String },
    Blockquote,
    Code,
}

impl Default for CellBlockKind {
    fn default() -> Self {
        Self::Paragraph
    }
}

/// One structural block inside a cell with its formatted inline runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellBlock {
    pub kind: CellBlockKind,
    pub runs: Vec<InlineRun>,
}

impl CellBlock {
    pub fn new(kind: CellBlockKind, runs: Vec<InlineRun>) -> Self {
        Self { kind, runs }
    }

    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

/// One wrapped visual line of a cell, keeping each run's emphasis.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CellLine {
    pub(crate) segments: Vec<Segment>,
}

impl CellLine {
    pub(crate) fn text(&self) -> String {
        self.segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect()
    }

    pub(crate) fn width(&self) -> f32 {
        self.segments
            .iter()
            .map(|segment| measure(&segment.text, TABLE_SIZE, segment.bold, segment.mono))
            .sum()
    }
}

struct CellToken {
    text: String,
    bold: bool,
    italic: bool,
    mono: bool,
    line_break: bool,
    /// Attached to the previous token without an inserted space (formatted
    /// runs split a word without whitespace between them).
    glue: bool,
}

fn kind_style(kind: &CellBlockKind, header_bold: bool) -> (bool, bool, bool) {
    match kind {
        CellBlockKind::Blockquote => (header_bold, true, false),
        CellBlockKind::Code => (header_bold, false, true),
        _ => (header_bold, false, false),
    }
}

fn block_tokens(block: &CellBlock, header_bold: bool) -> Vec<CellToken> {
    let (base_bold, base_italic, base_mono) = kind_style(&block.kind, header_bold);
    let mut out: Vec<CellToken> = Vec::new();
    if let CellBlockKind::ListItem { indent, marker } = &block.kind {
        let prefix = "  ".repeat(*indent as usize);
        out.push(CellToken {
            text: format!("{prefix}{marker}"),
            bold: base_bold,
            italic: base_italic,
            mono: base_mono,
            line_break: false,
            glue: false,
        });
    }
    let mut word = String::new();
    let mut word_style = (base_bold, base_italic, base_mono);
    let mut word_glue = false;
    let mut after_space = !out.is_empty();
    for run in &block.runs {
        let style = (
            base_bold || run.bold,
            base_italic || run.italic,
            base_mono || run.mono,
        );
        for ch in run.text.chars() {
            if ch == '\n' {
                if !word.is_empty() {
                    out.push(CellToken {
                        text: std::mem::take(&mut word),
                        bold: word_style.0,
                        italic: word_style.1,
                        mono: word_style.2,
                        line_break: false,
                        glue: word_glue,
                    });
                }
                out.push(CellToken {
                    text: String::new(),
                    bold: style.0,
                    italic: style.1,
                    mono: style.2,
                    line_break: true,
                    glue: false,
                });
                after_space = true;
                word_style = style;
                continue;
            }
            if ch.is_whitespace() {
                if !word.is_empty() {
                    out.push(CellToken {
                        text: std::mem::take(&mut word),
                        bold: word_style.0,
                        italic: word_style.1,
                        mono: word_style.2,
                        line_break: false,
                        glue: word_glue,
                    });
                }
                after_space = true;
                word_style = style;
                continue;
            }
            if !word.is_empty() && word_style != style {
                out.push(CellToken {
                    text: std::mem::take(&mut word),
                    bold: word_style.0,
                    italic: word_style.1,
                    mono: word_style.2,
                    line_break: false,
                    glue: word_glue,
                });
                word_glue = true;
                after_space = false;
            } else if word.is_empty() {
                word_glue = !out.is_empty() && !after_space;
            }
            word_style = style;
            word.push(ch);
            after_space = false;
        }
    }
    if !word.is_empty() {
        out.push(CellToken {
            text: word,
            bold: word_style.0,
            italic: word_style.1,
            mono: word_style.2,
            line_break: false,
            glue: word_glue,
        });
    }
    out
}

fn append_text(segments: &mut Vec<Segment>, text: &str, bold: bool, italic: bool, mono: bool) {
    if text.is_empty() {
        return;
    }
    match segments.last_mut() {
        Some(last) if last.bold == bold && last.italic == italic && last.mono == mono => {
            last.text.push_str(text);
        }
        _ => segments.push(Segment {
            text: text.to_string(),
            bold,
            italic,
            mono,
        })
    }
}

fn flush_cell_line(lines: &mut Vec<CellLine>, segments: &mut Vec<Segment>) {
    let taken = std::mem::take(segments);
    if !taken.is_empty() {
        lines.push(CellLine { segments: taken });
    }
}

fn wrap_tokens(tokens: Vec<CellToken>, available: f32) -> Vec<CellLine> {
    let mut lines = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let mut line_width = 0.0_f32;
    for token in tokens {
        if token.line_break {
            if segments.is_empty() {
                lines.push(CellLine::default());
            } else {
                flush_cell_line(&mut lines, &mut segments);
            }
            line_width = 0.0;
            continue;
        }
        let word_width = measure(&token.text, TABLE_SIZE, token.bold, token.mono);
        if !segments.is_empty() && !token.glue {
            let (space_bold, space_mono) = segments
                .last()
                .map(|segment| (segment.bold, segment.mono))
                .unwrap_or((token.bold, token.mono));
            let space_width = measure(" ", TABLE_SIZE, space_bold, space_mono);
            if line_width + space_width + word_width <= available {
                let space_italic = segments
                    .last()
                    .map(|segment| segment.italic)
                    .unwrap_or(token.italic);
                append_text(
                    &mut segments,
                    " ",
                    space_bold,
                    space_italic,
                    space_mono,
                );
                line_width += space_width;
            } else {
                flush_cell_line(&mut lines, &mut segments);
                line_width = 0.0;
            }
        }
        if token.glue && !segments.is_empty() && line_width + word_width > available {
            flush_cell_line(&mut lines, &mut segments);
            line_width = 0.0;
        }
        if word_width <= available {
            append_text(
                &mut segments,
                &token.text,
                token.bold,
                token.italic,
                token.mono,
            );
            line_width += word_width;
            continue;
        }
        for ch in token.text.chars() {
            let mut buffer = [0_u8; 4];
            let encoded = ch.encode_utf8(&mut buffer);
            let char_width = measure(encoded, TABLE_SIZE, token.bold, token.mono);
            if !segments.is_empty() && line_width + char_width > available {
                flush_cell_line(&mut lines, &mut segments);
                line_width = 0.0;
            }
            append_text(
                &mut segments,
                encoded,
                token.bold,
                token.italic,
                token.mono,
            );
            line_width += char_width;
        }
    }
    flush_cell_line(&mut lines, &mut segments);
    lines
}

/// Wraps all structured blocks of a cell to `width`, preserving paragraph
/// boundaries, nested block kinds and bold/italic/mono formatting.
pub(crate) fn wrap_cell_blocks(
    blocks: &[CellBlock],
    width: f32,
    header_bold: bool,
) -> Vec<CellLine> {
    let available = (width - CELL_GAP).max(1.0);
    let mut lines = Vec::new();
    for block in blocks {
        lines.extend(wrap_tokens(block_tokens(block, header_bold), available));
    }
    if lines.is_empty() {
        lines.push(CellLine::default());
    }
    lines
}

/// Wraps plain text as a single paragraph (legacy helper used by tests).
pub(crate) fn wrap_cell(text: &str, width: f32) -> Vec<String> {
    let runs = vec![InlineRun {
        text: text.to_string(),
        bold: false,
        italic: false,
        mono: false,
    }];
    let block = CellBlock::new(CellBlockKind::Paragraph, runs);
    wrap_cell_blocks(&[block], width, false)
        .into_iter()
        .map(|line| line.text())
        .collect()
}
