//! Native table frames (`p:graphicFrame` → `a:tbl`), addressed on their own
//! (#3268).
//!
//! The editor model holds a table as `TableData`; the package holds it as a
//! graphic frame whose grid is `a:tblGrid` + `a:tr`/`a:tc`. A cell text edit can
//! be patched in place — only the runs of that one cell change. A grid edit
//! (row/column added or removed) is rebuilt from cloned slots instead: the
//! `<a:tblGrid>` columns and the row list are re-emitted from the source XML
//! with the model's texts, so every surviving cell keeps its fill, border and
//! font byte for byte. A cell that spans rows/columns is refused: a rebuilt grid
//! would break the span.

use super::scan::{attribute_text, attribute_value_range, find_open, paragraphs};

/// One `<a:gridCol>` of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridColumn {
    /// Element range of `<a:gridCol …/>`.
    pub start: usize,
    pub end: usize,
    /// `@w` in EMU, when it parses.
    pub width: Option<i64>,
}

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
    /// `gridSpan` on the cell (1 when absent).
    pub grid_span: usize,
    /// `rowSpan` on the cell (1 when absent).
    pub row_span: usize,
    /// `hMerge="1"` continuation marker.
    pub h_merge: bool,
    /// `vMerge="1"` continuation marker.
    pub v_merge: bool,
}

/// One `<p:graphicFrame>` carrying an `a:tbl`.
#[derive(Debug, Clone)]
pub struct TableFrame {
    pub start: usize,
    pub end: usize,
    /// Rows of cells, in document order.
    pub rows: Vec<Vec<TableCellText>>,
    /// Element range of every `<a:tr>`.
    pub row_ranges: Vec<(usize, usize)>,
    /// Height of every row (`a:tr/@h`) in EMU, when it parses.
    pub row_heights: Vec<Option<i64>>,
    /// The `<a:gridCol>` elements of `<a:tblGrid>`.
    pub grid: Vec<GridColumn>,
    /// Element range of `<a:tblGrid>…</a:tblGrid>`.
    pub grid_range: Option<(usize, usize)>,
    /// The `<a:tr>` list: first row start to last row end. `None` when the table
    /// has no rows at all, so a rebuild can still write fresh ones.
    pub rows_range: Option<(usize, usize)>,
    /// `a:ext/@cx` and `@cy` value ranges of the graphic frame.
    pub frame_ext: Option<((usize, usize), (usize, usize))>,
    /// A cell carries `gridSpan`/`rowSpan`/`hMerge`/`vMerge`: rebuilding the
    /// grid would break the span, so a structural edit is refused.
    pub merged: bool,
    /// Authored frame rotation in degrees (`p:xfrm/@rot`).
    pub rotation: f64,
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
        let row_blocks = row_blocks(frame, table_start);
        let rows = row_blocks
            .iter()
            .map(|(row_start, row_end)| {
                cell_blocks(frame, *row_start, *row_end)
                    .into_iter()
                    .map(|(cell_start, cell_end)| cell_text(frame, cell_start, cell_end, start))
                    .collect()
            })
            .collect();
        out.push(TableFrame {
            start,
            end,
            rows,
            row_ranges: row_blocks
                .iter()
                .map(|(from, to)| (start + from, start + to))
                .collect(),
            row_heights: row_blocks
                .iter()
                .map(|(from, _)| row_height(&frame[*from..]))
                .collect(),
            grid: grid_columns(frame, start),
            grid_range: element_range(frame, "<a:tblGrid", "</a:tblGrid>")
                .map(|(from, to)| (start + from, start + to)),
            rows_range: row_blocks
                .first()
                .zip(row_blocks.last())
                .map(|(first, last)| (start + first.0, start + last.1)),
            frame_ext: frame_ext(frame, start),
            merged: ["gridSpan=", "rowSpan=", "hMerge=", "vMerge="]
                .iter()
                .any(|needle| frame.contains(needle)),
            rotation: super::scan::xfrm_rotation(frame),
        });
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
        grid_span: span_attribute(slice, "gridSpan").unwrap_or(1),
        row_span: span_attribute(slice, "rowSpan").unwrap_or(1),
        h_merge: merge_attribute(slice, "hMerge"),
        v_merge: merge_attribute(slice, "vMerge"),
    }
}

/// Value of `name` on `<a:tc>` or its `<a:tcPr>` child. Producers put merge
/// attributes on either element; a present but unparseable span reads as 0 so
/// the planner refuses it instead of silently treating it as unmerged.
fn span_attribute(slice: &str, name: &str) -> Option<usize> {
    let value = cell_attribute(slice, name)?;
    Some(value.trim().parse::<usize>().unwrap_or(0))
}

fn merge_attribute(slice: &str, name: &str) -> bool {
    cell_attribute(slice, name)
        .map(|value| {
            let normalised = value.trim().to_ascii_lowercase();
            normalised == "1" || normalised == "true" || normalised == "on"
        })
        .unwrap_or(false)
}

fn cell_attribute(slice: &str, name: &str) -> Option<String> {
    if let Some(end) = slice.find('>') {
        if let Some(value) = attribute_text(slice.get(..=end)?, name) {
            return Some(value);
        }
    }
    let tcpr = find_open(slice, 0, "<a:tcPr")?;
    let rest = slice.get(tcpr..)?;
    let end = rest.find('>')?;
    attribute_text(rest.get(..=end)?, name)
}

/// The `<a:gridCol>` elements and widths of a frame's table.
fn grid_columns(frame: &str, base: usize) -> Vec<GridColumn> {
    let Some((grid_start, grid_end)) = element_range(frame, "<a:tblGrid", "</a:tblGrid>") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cursor = grid_start;
    while let Some(open) = find_open(frame, cursor, "<a:gridCol") {
        if open >= grid_end {
            break;
        }
        let Some(tag_end) = frame[open..].find('>') else {
            break;
        };
        let end = open + tag_end + 1;
        out.push(GridColumn {
            start: base + open,
            end: base + end,
            width: attribute_text(&frame[open..end], "w").and_then(|w| w.trim().parse().ok()),
        });
        cursor = end;
    }
    out
}

/// `a:ext/@cx` and `a:ext/@cy` value ranges of the frame's own `p:xfrm`.
fn frame_ext(frame: &str, base: usize) -> Option<((usize, usize), (usize, usize))> {
    let xfrm = find_open(frame, 0, "<p:xfrm")?;
    let xfrm_close = frame[xfrm..].find("</p:xfrm>")? + xfrm;
    let area = &frame[xfrm..xfrm_close];
    let ext = find_open(area, 0, "<a:ext")?;
    Some((
        attribute_value_range(area, ext, "cx")
            .map(|(from, to)| (base + xfrm + from, base + xfrm + to))?,
        attribute_value_range(area, ext, "cy")
            .map(|(from, to)| (base + xfrm + from, base + xfrm + to))?,
    ))
}

fn row_height(tr: &str) -> Option<i64> {
    let tag_end = tr.find('>')?;
    attribute_text(&tr[..=tag_end], "h").and_then(|h| h.trim().parse().ok())
}

/// Element range of the first block that opens with `open` and closes with
/// `close`, in source coordinates.
fn element_range(xml: &str, open: &str, close: &str) -> Option<(usize, usize)> {
    let start = find_open(xml, 0, open)?;
    let close_at = xml[start..].find(close)? + start;
    Some((start, close_at + close.len()))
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
