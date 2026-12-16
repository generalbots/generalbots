//! HTML tokenizer → block model. Kept apart from [`super::blocks`] so both the
//! public types and this state machine stay small enough to review.

use super::blocks::{Block, BlockKind, InlineRun};
use super::table::{TableCell, Table, TableRow};
use super::tags::{
    attribute_value, is_page_break, is_unsupported_embed, parse_span, parse_start, tag_name,
    trim_runs,
};
use crate::storage_core::decode_html_entities;

struct ListContext {
    ordered: bool,
    counter: usize,
}

#[derive(Default)]
struct Builder {
    runs: Vec<InlineRun>,
    text: String,
    bold: u32,
    italic: u32,
    mono: u32,
    kind: Option<BlockKind>,
    owner: Option<String>,
    lists: Vec<ListContext>,
    anchor: Option<String>,
    link: Option<String>,
    table: Option<Table>,
    cell: Option<usize>,
}

impl Builder {
    fn flush_run(&mut self) {
        if self.text.is_empty() || self.table.is_some() {
            return;
        }
        let text = std::mem::take(&mut self.text);
        self.runs.push(InlineRun {
            text,
            bold: self.bold > 0,
            italic: self.italic > 0,
            mono: self.mono > 0,
        });
    }

    fn push_text(&mut self, raw: &str) {
        let decoded = decode_html_entities(raw);
        for ch in decoded.chars() {
            if ch.is_whitespace() {
                // Source indentation is not document content: collapse it so
                // the layout only sees the spaces the author typed.
                self.text.push(' ');
            } else {
                self.text.push(ch);
            }
        }
    }

    fn push_literal(&mut self, literal: &str) {
        self.flush_run();
        self.runs.push(InlineRun {
            text: literal.to_string(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            mono: self.mono > 0,
        });
    }

    /// Starts a block owning tag, emitting whatever was still open. Editors
    /// occasionally leave a paragraph unclosed, so this never drops content.
    fn start_block(
        &mut self,
        kind: BlockKind,
        owner: &str,
        anchor: Option<String>,
        out: &mut Vec<Block>,
    ) {
        self.finish_block(out);
        self.kind = Some(kind);
        self.owner = Some(owner.to_string());
        self.anchor = anchor;
    }

    fn finish_block(&mut self, out: &mut Vec<Block>) {
        self.flush_run();
        self.owner = None;
        let kind = self.kind.take().unwrap_or(BlockKind::Paragraph);
        let anchor = self.anchor.take();
        let link = self.link.take();
        let mut runs = std::mem::take(&mut self.runs);
        trim_runs(&mut runs);
        if !runs.is_empty() {
            out.push(Block {
                kind,
                runs,
                anchor,
                link,
            });
        }
    }

    fn push_page_break(&mut self, out: &mut Vec<Block>) {
        self.finish_block(out);
        out.push(Block {
            kind: BlockKind::PageBreak,
            runs: Vec::new(),
            anchor: None,
            link: None,
        });
    }

    fn push_unsupported(&mut self, tag: &str, out: &mut Vec<Block>) {
        self.finish_block(out);
        out.push(Block {
            kind: BlockKind::Unsupported {
                tag: tag.to_string(),
            },
            runs: Vec::new(),
            anchor: None,
            link: None,
        });
    }

    fn push_image(&mut self, tag: &str, out: &mut Vec<Block>) {
        self.finish_block(out);
        let src = attribute_value(tag, "src").unwrap_or_default();
        let alt = attribute_value(tag, "alt")
            .or_else(|| attribute_value(tag, "title"))
            .unwrap_or_default();
        out.push(Block {
            kind: BlockKind::Image { src, alt },
            runs: Vec::new(),
            anchor: None,
            link: None,
        });
    }

    fn commit_cell(&mut self) {
        let text = self.text.trim().to_string();
        self.text.clear();
        if let (Some(table), Some(index)) = (self.table.as_mut(), self.cell) {
            if let Some(row) = table.rows.last_mut() {
                if let Some(cell) = row.cells.get_mut(index) {
                    cell.text = text;
                }
            }
        }
        self.cell = None;
    }

    fn open_table_row(&mut self, header: bool) {
        if let Some(table) = self.table.as_mut() {
            table.rows.push(TableRow {
                header,
                cells: Vec::new(),
            });
            self.cell = None;
        }
    }

    fn open_table_cell(&mut self, header: bool, tag: &str) {
        self.commit_cell();
        if self.table.is_none() {
            return;
        }
        if self
            .table
            .as_ref()
            .is_some_and(|table| table.rows.is_empty())
        {
            self.open_table_row(false);
        }
        let colspan = parse_span(tag, "colspan");
        let rowspan = parse_span(tag, "rowspan");
        if let Some(table) = self.table.as_mut() {
            if let Some(row) = table.rows.last_mut() {
                if header {
                    row.header = true;
                }
                let index = row.cells.len();
                row.cells.push(TableCell::spanning("", colspan, rowspan));
                self.cell = Some(index);
            }
        }
    }

    fn close_table(&mut self, out: &mut Vec<Block>) {
        self.commit_cell();
        if let Some(table) = self.table.take() {
            if !table.rows.is_empty() {
                out.push(Block {
                    kind: BlockKind::Table(table),
                    runs: Vec::new(),
                    anchor: None,
                    link: None,
                });
            }
        }
        self.text.clear();
    }

    fn open(&mut self, name: &str, tag: &str, out: &mut Vec<Block>) {
        if self.table.is_some() {
            match name {
                "tr" => {
                    self.commit_cell();
                    self.open_table_row(false);
                }
                "td" | "th" => self.open_table_cell(name == "th", tag),
                "br" if self.cell.is_some() => self.text.push(' '),
                _ => {}
            }
            return;
        }
        match name {
            "br" => {
                self.flush_run();
                self.runs.push(InlineRun {
                    text: "\n".to_string(),
                    bold: false,
                    italic: false,
                    mono: false,
                });
            }
            "strong" | "b" => {
                self.flush_run();
                self.bold += 1;
            }
            "em" | "i" => {
                self.flush_run();
                self.italic += 1;
            }
            "code" => {
                self.flush_run();
                self.mono += 1;
            }
            "p" | "div" => {
                if is_page_break(tag) {
                    self.push_page_break(out);
                } else if self.kind.is_none() {
                    self.start_block(BlockKind::Paragraph, name, None, out);
                }
            }
            "hr" => {
                if is_page_break(tag) {
                    self.push_page_break(out);
                } else {
                    self.finish_block(out);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name[1..].parse::<u8>().unwrap_or(1);
                // `id="sec-intro"` (editor anchors inserted by the Docs TOC,
                // #2252) is the destination a TOC link points at.
                let anchor = attribute_value(tag, "id").filter(|value| !value.is_empty());
                self.start_block(BlockKind::Heading(level), name, anchor, out);
            }
            // Only same-document links (`href="#anchor"`) can be resolved
            // inside the PDF; external URLs keep plain text.
            "a" => {
                if self.link.is_none() {
                    self.link = attribute_value(tag, "href")
                        .filter(|value| value.starts_with('#') && value.len() > 1)
                        .map(|value| value[1..].to_string());
                }
            }
            "ul" | "ol" => {
                self.finish_block(out);
                let start = if name == "ol" { parse_start(tag) } else { 1 };
                self.lists.push(ListContext {
                    ordered: name == "ol",
                    counter: start.saturating_sub(1),
                });
            }
            "li" => {
                self.finish_block(out);
                let indent = self.lists.len().saturating_sub(1).min(u8::MAX as usize) as u8;
                let marker = match self.lists.last_mut() {
                    Some(context) if context.ordered => {
                        context.counter += 1;
                        format!("{}.", context.counter)
                    }
                    _ => "-".to_string(),
                };
                self.start_block(BlockKind::ListItem { indent, marker }, "li", None, out);
            }
            "blockquote" => {
                self.start_block(BlockKind::Blockquote, name, None, out);
            }
            "pre" => {
                self.finish_block(out);
                self.start_block(BlockKind::Code, "pre", None, out);
            }
            "table" => {
                self.finish_block(out);
                self.table = Some(Table::default());
            }
            "img" => self.push_image(tag, out),
            "td" | "th" => {
                if !self.runs.is_empty() || !self.text.is_empty() {
                    self.push_literal("  |  ");
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str, out: &mut Vec<Block>) {
        if self.table.is_some() {
            match name {
                "td" | "th" | "tr" => self.commit_cell(),
                "table" => self.close_table(out),
                _ => {}
            }
            return;
        }
        match name {
            "strong" | "b" => {
                self.flush_run();
                self.bold = self.bold.saturating_sub(1);
            }
            "em" | "i" => {
                self.flush_run();
                self.italic = self.italic.saturating_sub(1);
            }
            "code" => {
                self.flush_run();
                self.mono = self.mono.saturating_sub(1);
            }
            "ul" | "ol" => {
                self.finish_block(out);
                self.lists.pop();
            }
            _ => {
                if self.owner.as_deref() == Some(name) {
                    self.finish_block(out);
                }
            }
        }
    }
}

/// Converts editor HTML into the block model used by layout.
pub(crate) fn parse(html: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut builder = Builder::default();
    let mut rest = html;
    let mut skip_until: Option<String> = None;

    while !rest.is_empty() {
        if let Some(tag) = skip_until.as_deref() {
            let needle = format!("</{tag}");
            let lowered = rest.to_ascii_lowercase();
            match lowered.find(&needle) {
                Some(position) => {
                    let after = &rest[position..];
                    match after.find('>') {
                        Some(end) => {
                            rest = &after[end + 1..];
                            skip_until = None;
                        }
                        None => break,
                    }
                }
                None => break,
            }
            continue;
        }

        let Some(open) = rest.find('<') else {
            builder.push_text(rest);
            break;
        };
        if open > 0 {
            builder.push_text(&rest[..open]);
        }
        let after = &rest[open..];

        if after.starts_with("<!--") {
            match after.find("-->") {
                Some(end) => rest = &after[end + 3..],
                None => break,
            }
            continue;
        }

        let Some(close) = after.find('>') else {
            builder.push_text(after);
            break;
        };
        let tag = after[1..close].trim();
        rest = &after[close + 1..];
        if tag.is_empty() || tag.starts_with(['!', '?']) {
            continue;
        }

        let closing = tag.starts_with('/');
        let body = if closing { tag[1..].trim() } else { tag };
        let self_closing = body.ends_with('/');
        let body = body.trim_end_matches('/').trim();
        let name = tag_name(body);
        if name.is_empty() {
            continue;
        }

        if closing {
            if matches!(name.as_str(), "style" | "script" | "head") {
                continue;
            }
            builder.close(&name, &mut out);
        } else {
            if matches!(name.as_str(), "style" | "script" | "head") {
                skip_until = Some(name);
                continue;
            }
            if is_unsupported_embed(&name) {
                builder.push_unsupported(&name, &mut out);
                if !self_closing {
                    skip_until = Some(name);
                }
                continue;
            }
            builder.open(&name, body, &mut out);
            if self_closing {
                builder.close(&name, &mut out);
            }
        }
    }

    builder.close_table(&mut out);
    builder.finish_block(&mut out);
    out
}
