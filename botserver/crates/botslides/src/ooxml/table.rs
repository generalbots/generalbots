//! Native table frames (`p:graphicFrame` → `a:tbl`), addressed on their own
//! (#3268).
//!
//! The editor model holds a table as `TableData`; the package holds it as a
//! graphic frame whose grid is `a:tblGrid` + `a:tr`/`a:tc`. A cell text edit can
//! be patched in place — only the runs of that one cell change. Adding a row or
//! a column cannot: it needs grid-col widths, `gridSpan`/`rowSpan` validation
//! and a consistent row list, so the preserve path refuses it with a typed
//! warning instead of writing a half-valid table.

use super::scan::{find_open, paragraphs};

/// One cell of a table frame.
#[derive(Debug, Clone)]
pub struct TableCellText {
    /// Visible cell text, one line per paragraph — what the model holds.
    pub text: String,
    /// False when the cell has no `<a:t>` run to write into (a merged or
    /// graphic cell), which makes a non-empty edit unpatchable.
    pub has_run: bool,
    /// Byte range of the `<a:tc …>…</a:tc>` element.
    pub start: usize,
    pub end: usize,
}

/// One `<p:graphicFrame>` carrying an `a:tbl`.
#[derive(Debug, Clone)]
pub struct TableFrame {
    pub start: usize,
    pub end: usize,
    /// Rows of cells, in document order.
    pub rows: Vec<Vec<TableCellText>>,
}

impl TableFrame {
    pub fn column_count(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// Every native table of a slide, in document order.
pub fn scan_tables(xml: &str) -> Vec<TableFrame> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(xml, cursor, "<p:graphicFrame") {
        let Some(close) = xml[start..].find("</p:graphicFrame>") else {
            break;
        };
        let end = start + close + "</p:graphicFrame>".len();
        cursor = end;
        if !xml[start..end].contains("<a:tbl") {
            continue;
        }
        let frame = &xml[start..end];
        let Some(table_start) = find_open(frame, 0, "<a:tbl") else {
            continue;
        };
        let rows = row_blocks(frame, table_start)
            .into_iter()
            .map(|(row_start, row_end)| {
                cell_blocks(frame, row_start, row_end)
                    .into_iter()
                    .map(|(cell_start, cell_end)| {
                        cell_text(frame, cell_start, cell_end, start)
                    })
                    .collect()
            })
            .collect();
        out.push(TableFrame { start, end, rows });
    }
    out
}

/// Runs of a cell's first visible paragraph, in absolute package coordinates.
pub fn cell_runs(xml: &str, cell: &TableCellText) -> Option<Vec<(usize, usize)>> {
    let slice = xml.get(cell.start..cell.end)?;
    let paragraph = paragraphs(slice)
        .into_iter()
        .find(|paragraph| !paragraph.text.trim().is_empty())?;
    Some(
        paragraph
            .runs
            .into_iter()
            .map(|(start, end)| (cell.start + start, cell.start + end))
            .collect(),
    )
}

/// `start`/`end` address the cell inside `frame`; `base` is the frame's own
/// offset in the slide XML, which is what the reported range must use.
fn cell_text(frame: &str, start: usize, end: usize, base: usize) -> TableCellText {
    let slice = &frame[start..end];
    let visible: Vec<_> = paragraphs(slice)
        .into_iter()
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .collect();
    let has_run = visible
        .first()
        .map(|paragraph| !paragraph.runs.is_empty())
        .unwrap_or(false);
    let text = visible
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .collect::<Vec<_>>()
        .join("\n");
    TableCellText {
        text,
        has_run,
        start: base + start,
        end: base + end,
    }
}

fn row_blocks(frame: &str, from: usize) -> Vec<(usize, usize)> {
    blocks(frame, from, "<a:tr", "</a:tr>")
}

fn cell_blocks(frame: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    blocks(frame, from, "<a:tc", "</a:tc>")
        .into_iter()
        .filter(|(start, _)| *start < to)
        .collect()
}

/// Byte ranges of every `tag` block between `from` and the end of the string.
fn blocks(xml: &str, from: usize, tag: &str, close_tag: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = from;
    while let Some(start) = find_open(xml, cursor, tag) {
        let Some(close) = xml[start..].find(close_tag) else {
            break;
        };
        let end = start + close + close_tag.len();
        out.push((start, end));
        cursor = end;
    }
    out
}
