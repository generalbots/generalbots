//! Shared assertions for the #4209 table layout tests.

use crate::pdf::table::Table;
use crate::pdf::{Block, BlockKind, Line, Page};

pub(super) fn line_by_text<'a>(pages: &'a [Page], text: &str) -> Option<&'a Line> {
    pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .find(|line| line.text() == text)
}

pub(super) fn x_or_fail(pages: &[Page], text: &str) -> f32 {
    match line_by_text(pages, text) {
        Some(line) => line.x,
        None => {
            assert!(false, "expected a line with text {text:?}");
            0.0
        }
    }
}

pub(super) fn page_text(pages: &[Page]) -> String {
    pages
        .iter()
        .map(Page::text)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn first_table(blocks: &[Block]) -> Option<&Table> {
    blocks.iter().find_map(|block| match &block.kind {
        BlockKind::Table(table) => Some(table),
        _ => None,
    })
}
