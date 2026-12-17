//! Table-aware HTML state transitions for [`super::Builder`] (#4209).
//! Cells keep structured blocks, paragraph boundaries and inline formatting.

use super::super::blocks::{Block, BlockKind, InlineRun};
use super::super::table::{TableCell, TableRow};
use super::super::table_cells::CellBlockKind;
use super::super::tags::{parse_span, parse_start};
use super::Builder;

fn trim_cell_runs(runs: &mut Vec<InlineRun>) {
    if let Some(first) = runs.first_mut() {
        first.text = first
            .text
            .trim_start_matches(|ch: char| ch == ' ' || ch == '\t' || ch == '\r')
            .to_string();
    }
    if let Some(last) = runs.last_mut() {
        last.text = last
            .text
            .trim_end_matches(|ch: char| ch == ' ' || ch == '\t' || ch == '\r')
            .to_string();
    }
    runs.retain(|run| !run.text.is_empty());
}

impl Builder {
    pub(super) fn open_in_table(&mut self, name: &str, tag: &str) {
        match name {
            "tr" => {
                self.commit_cell();
                self.open_table_row(false);
            }
            "td" | "th" => self.open_table_cell(name == "th", tag),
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
            "br" if self.cell.is_some() => {
                self.flush_run();
                self.runs.push(InlineRun {
                    text: "\n".to_string(),
                    bold: self.bold > 0,
                    italic: self.italic > 0,
                    mono: self.mono > 0,
                });
            }
            "p" | "div" => self.finish_cell_block(),
            "ul" | "ol" => {
                self.finish_cell_block();
                let start = if name == "ol" { parse_start(tag) } else { 1 };
                self.cell_lists.push(super::ListContext {
                    ordered: name == "ol",
                    counter: start.saturating_sub(1),
                });
            }
            "li" => {
                self.finish_cell_block();
                let indent = self.cell_lists.len().saturating_sub(1).min(u8::MAX as usize) as u8;
                let marker = match self.cell_lists.last_mut() {
                    Some(context) if context.ordered => {
                        context.counter += 1;
                        format!("{}.", context.counter)
                    }
                    _ => "-".to_string(),
                };
                self.cell_block_kind = CellBlockKind::ListItem { indent, marker };
            }
            "blockquote" => {
                self.finish_cell_block();
                self.cell_block_kind = CellBlockKind::Blockquote;
            }
            "pre" => {
                self.finish_cell_block();
                self.cell_block_kind = CellBlockKind::Code;
            }
            _ => {}
        }
    }

    pub(super) fn close_in_table(&mut self, name: &str, out: &mut Vec<Block>) {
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
            "td" | "th" | "tr" => self.commit_cell(),
            "table" => self.close_table(out),
            "p" | "div" | "li" | "blockquote" | "pre" => self.finish_cell_block(),
            "ul" | "ol" => {
                self.finish_cell_block();
                self.cell_lists.pop();
            }
            _ => {}
        }
    }

    fn finish_cell_block(&mut self) {
        self.flush_run();
        let mut runs = std::mem::take(&mut self.runs);
        trim_cell_runs(&mut runs);
        if runs.is_empty() {
            return;
        }
        let kind = self.cell_block_kind.clone();
        if let (Some(table), Some(index)) = (self.table.as_mut(), self.cell) {
            if let Some(cell) = table
                .rows
                .last_mut()
                .and_then(|row| row.cells.get_mut(index))
            {
                cell.blocks.push(super::super::table::CellBlock::new(kind, runs));
            }
        }
        self.cell_block_kind = CellBlockKind::Paragraph;
    }

    pub(super) fn commit_cell(&mut self) {
        if self.table.is_none() {
            self.cell = None;
            return;
        }
        self.finish_cell_block();
        if let Some(index) = self.cell.take() {
            if let Some(table) = self.table.as_mut() {
                if let Some(cell) = table
                    .rows
                    .last_mut()
                    .and_then(|row| row.cells.get_mut(index))
                {
                    cell.text = cell
                        .blocks
                        .iter()
                        .map(super::super::table::CellBlock::text)
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
        }
        self.text.clear();
        self.runs.clear();
        self.cell_lists.clear();
        self.cell_block_kind = CellBlockKind::Paragraph;
        self.bold = 0;
        self.italic = 0;
        self.mono = 0;
    }

    pub(super) fn open_table_row(&mut self, header: bool) {
        if let Some(table) = self.table.as_mut() {
            table.rows.push(TableRow {
                header,
                cells: Vec::new(),
            });
            self.cell = None;
        }
    }

    pub(super) fn open_table_cell(&mut self, header: bool, tag: &str) {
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
        self.text.clear();
        self.runs.clear();
        self.cell_lists.clear();
        self.cell_block_kind = CellBlockKind::Paragraph;
        self.bold = 0;
        self.italic = 0;
        self.mono = 0;
    }

    pub(super) fn close_table(&mut self, out: &mut Vec<Block>) {
        if self.table.is_none() {
            return;
        }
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
}
