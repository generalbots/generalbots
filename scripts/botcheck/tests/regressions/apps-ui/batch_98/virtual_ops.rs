//! Projections, print segments, page-number lines for docs virtualize port.

use super::virtual_model::{
    build, reindex, serialize, Block, Model, VIRTUAL_MIN_BLOCKS, VIRTUAL_MIN_BYTES,
    VIRTUAL_MIN_PAGES,
};
use super::virtual_search::escape_html;

pub(super) fn full_text(model: &Model) -> String {
    let mut parts = Vec::new();
    for block in &model.blocks {
        if !block.text.is_empty() {
            parts.push(block.text.clone());
        }
    }
    parts.join("\n")
}

#[derive(Clone, Debug)]
pub(super) struct CopyPayload {
    pub(super) text: String,
    pub(super) html: String,
    pub(super) blocks: usize,
    pub(super) start: i64,
    pub(super) end: i64,
    pub(super) full: bool,
}

fn partial_html(block: &Block, from: i64, to: i64) -> String {
    let text = &block.text;
    let from = from.max(0).min(text.len() as i64) as usize;
    let to = to.max(0).min(text.len() as i64) as usize;
    let snippet = if from <= to && to <= text.len() { &text[from..to] } else { "" };
    let bytes = block.kind.as_bytes();
    let is_heading = bytes.len() == 2 && bytes[0] == b'h' && bytes[1] >= b'1' && bytes[1] <= b'6';
    let tag = if is_heading {
        block.kind.as_str()
    } else if block.kind == "li" {
        "li"
    } else {
        "p"
    };
    format!("<{tag}>{}</{tag}>", escape_html(snippet))
}

pub(super) fn copy_range(model: &Model, start: i64, end: i64) -> CopyPayload {
    let length = model.text_length;
    let mut from = start.max(0).min(length);
    let mut to = end.max(0).min(length);
    if to < from {
        std::mem::swap(&mut from, &mut to);
    }
    if from == 0 && to >= length {
        return CopyPayload {
            text: full_text(model),
            html: serialize(model),
            blocks: model.blocks.len(),
            start: 0,
            end: length,
            full: true,
        };
    }
    let mut text_parts = Vec::new();
    let mut html_parts = Vec::new();
    let mut blocks_count = 0usize;
    for block in &model.blocks {
        let block_start = block.text_start;
        let block_end = block_start + block.text.len() as i64;
        if block_end < from || block_start > to {
            continue;
        }
        let local_from = (from - block_start).max(0);
        let local_to = (to - block_start).min(block.text.len() as i64);
        let full_block = block_start >= from && block_end <= to;
        if !block.text.is_empty() && local_to > local_from {
            let f = local_from as usize;
            let t = local_to as usize;
            if f <= t && t <= block.text.len() {
                text_parts.push(block.text[f..t].to_string());
            }
            blocks_count += 1;
        }
        if full_block {
            html_parts.push(block.html.clone());
        } else if !block.text.is_empty() && local_to > local_from {
            html_parts.push(partial_html(block, local_from, local_to));
        }
    }
    CopyPayload {
        text: text_parts.join("\n"),
        html: html_parts.join(""),
        blocks: blocks_count,
        start: from,
        end: to,
        full: false,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Stats {
    pub(super) words: i64,
    pub(super) characters: i64,
    pub(super) characters_no_spaces: i64,
    pub(super) blocks: usize,
    pub(super) pages: usize,
}

pub(super) fn stats(model: &Model) -> Stats {
    let mut text_parts = Vec::new();
    let mut characters = 0i64;
    for block in &model.blocks {
        if block.text.is_empty() {
            continue;
        }
        characters += block.text.len() as i64;
        text_parts.push(block.text.clone());
    }
    let joined = text_parts.join(" ");
    let trimmed = joined.trim();
    let words = if trimmed.is_empty() {
        0
    } else {
        trimmed.split_whitespace().count() as i64
    };
    let characters_no_spaces = joined.chars().filter(|ch| !ch.is_whitespace()).count() as i64;
    Stats {
        words,
        characters,
        characters_no_spaces,
        blocks: model.blocks.len(),
        pages: model.page_count.max(1),
    }
}

#[derive(Clone, Debug)]
pub(super) struct PageSegment {
    pub(super) page: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) start_y: i64,
    pub(super) end_y: i64,
    pub(super) html: String,
}

pub(super) fn page_segments(model: &Model) -> Vec<PageSegment> {
    let mut pages: Vec<PageSegment> = Vec::new();
    let mut current_page: Option<usize> = None;
    for (index, block) in model.blocks.iter().enumerate() {
        let needs_new = match current_page {
            Some(pos) => pages[pos].page != block.page,
            None => true,
        };
        if needs_new {
            while pages.len() < block.page {
                let page_number = pages.len();
                pages.push(PageSegment {
                    page: page_number,
                    start: index,
                    end: index,
                    start_y: 0,
                    end_y: 0,
                    html: String::new(),
                });
            }
            pages.push(PageSegment {
                page: block.page,
                start: index,
                end: index + 1,
                start_y: block.start_y,
                end_y: block.end_y,
                html: block.html.clone(),
            });
            current_page = Some(pages.len() - 1);
        } else if let Some(pos) = current_page {
            pages[pos].end = index + 1;
            pages[pos].end_y = block.end_y;
            pages[pos].html.push_str(&block.html);
        }
    }
    while pages.len() < model.page_count.max(1) {
        let page_number = pages.len();
        pages.push(PageSegment {
            page: page_number,
            start: model.blocks.len(),
            end: model.blocks.len(),
            start_y: 0,
            end_y: 0,
            html: String::new(),
        });
    }
    pages
}

pub(super) fn print_html(model: &Model) -> String {
    let pages = page_segments(model);
    let mut out = String::new();
    for (index, page) in pages.iter().enumerate() {
        let last = index == pages.len() - 1;
        let style = if last { "" } else { " style=\"break-after:page;page-break-after:always;\"" };
        out.push_str(&format!(
            "<div class=\"docs-print-page\" data-print-page=\"{}\"{style}>{}</div>",
            page.page + 1,
            page.html
        ));
    }
    out
}

#[derive(Clone, Debug)]
pub(super) struct LineInfo {
    pub(super) id: String,
    pub(super) text: String,
    pub(super) kind: String,
    pub(super) height: i64,
    pub(super) para_id: String,
    pub(super) force_break: bool,
    pub(super) keep_with_next: bool,
}

pub(super) fn measure_article_lines(model: &Model) -> Vec<LineInfo> {
    let mut lines = Vec::new();
    for block in &model.blocks {
        let lower = block.html.to_ascii_lowercase();
        if lower.contains("docs-header-zone")
            || lower.contains("docs-footer-zone")
            || lower.contains("gb-page-marker")
            || lower.contains("<script")
            || lower.contains("<style")
        {
            continue;
        }
        let is_break = block.kind == "page-break";
        let bytes = block.kind.as_bytes();
        let heading = bytes.len() == 2 && bytes[0] == b'h' && bytes[1] >= b'1' && bytes[1] <= b'6';
        let text = block.text.trim().chars().take(120).collect::<String>();
        let para_id = block.id.clone();
        lines.push(LineInfo {
            id: block.id.clone(),
            text,
            kind: if is_break {
                "page-break".to_string()
            } else if heading {
                "heading1".to_string()
            } else {
                "paragraph".to_string()
            },
            height: if is_break { 0 } else { block.height },
            para_id,
            force_break: is_break,
            keep_with_next: heading,
        });
    }
    lines
}

pub(super) fn should_virtualize(model: &Model) -> bool {
    model.page_count as i64 >= VIRTUAL_MIN_PAGES
        || model.blocks.len() >= VIRTUAL_MIN_BLOCKS
        || model.source_bytes >= VIRTUAL_MIN_BYTES
}

pub(super) fn make_block_from_html(html: &str) -> Block {
    let built = build(html, None);
    match built.blocks.into_iter().next() {
        Some(block) => block,
        None => super::virtual_model::make_block(html, 0),
    }
}

pub(super) fn replace_block_html(model: &mut Model, index: usize, html: &str) {
    if index >= model.blocks.len() {
        return;
    }
    let mut block = make_block_from_html(html);
    block.id = model.blocks[index].id.clone();
    model.blocks[index] = block;
    reindex(model);
}
