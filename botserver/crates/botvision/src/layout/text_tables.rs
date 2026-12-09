//! Table recovery from engine text (#3091).
//!
//! When the OCR engine answers with plain text and no boxes, a table is still
//! usually visible: either the engine kept the column alignment (a run of two
//! or more spaces is a column boundary) or it wrote markdown pipe tables. The
//! max-tier OCR backend returns markdown tables, the min-tier one keeps the
//! spacing; both are read here into the same structured cells, with the boxes
//! laid out from the character offsets — honest, because they are marked
//! `BboxSource::Reconstructed`.

use super::types::{BboxSource, Block, BlockKind, BoundingBox, TableCell};

/// Minimum spaces that count as a column boundary.
const COLUMN_GAP_SPACES: usize = 2;
/// Minimum rows and columns before text counts as a table.
const MIN_ROWS: usize = 2;
const MIN_COLUMNS: usize = 2;
/// Lines read from one engine answer, so a runaway answer cannot loop.
const MAX_LINES: usize = 5000;

/// A table found in text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextTable {
    /// Index of the table's first line inside [`lines`].
    pub first_line: usize,
    /// Index of the table's last line inside [`lines`], separator rows
    /// included.
    pub last_line: usize,
    /// Row-major cell text.
    pub rows: Vec<Vec<String>>,
    /// Start of every cell as a fraction of the longest line, row-major.
    pub column_offsets: Vec<Vec<f32>>,
}

/// The lines the engine answer is read as: trailing space removed, blank lines
/// dropped, bounded.
pub fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim_end().to_string())
        .filter(|line| !line.trim().is_empty())
        .take(MAX_LINES)
        .collect()
}

/// Splits one line at runs of two or more spaces, keeping each cell's start.
fn split_line(line: &str) -> Vec<(String, usize)> {
    let mut cells: Vec<(String, usize)> = Vec::new();
    let mut current = String::new();
    let mut start = 0usize;
    let mut spaces = 0usize;
    for (index, character) in line.chars().enumerate() {
        if character == ' ' {
            spaces += 1;
            continue;
        }
        if spaces >= COLUMN_GAP_SPACES && !current.trim().is_empty() {
            cells.push((current.trim().to_string(), start));
            current = String::new();
        }
        if current.is_empty() {
            start = index;
        }
        current.push(character);
        spaces = 0;
    }
    if !current.trim().is_empty() {
        cells.push((current.trim().to_string(), start));
    }
    cells
}

/// Splits a markdown table row (`| a | b |`) into its cells, or returns `None`
/// when the line is not one. The offsets are character positions inside the
/// trimmed line, the same unit [`split_line`] reports.
fn split_markdown(line: &str) -> Option<Vec<(String, usize)>> {
    let trimmed = line.trim();
    if trimmed.len() < 3 || !trimmed.starts_with('|') || !trimmed.ends_with('|') {
        return None;
    }
    let mut cells: Vec<(String, usize)> = Vec::new();
    let mut start = 1usize;
    for (index, character) in trimmed.char_indices() {
        if character != '|' || index == 0 {
            continue;
        }
        let segment = &trimmed[start..index];
        let text = segment.trim();
        // An empty markdown cell still holds its column, so it is kept with the
        // column start; dropping it would shift every later cell.
        let lead = segment.len() - segment.trim_start().len();
        cells.push((text.to_string(), trimmed[..start + lead].chars().count()));
        start = index + 1;
    }
    if cells.len() >= MIN_COLUMNS {
        Some(cells)
    } else {
        None
    }
}

/// True for the `| --- | :---: |` line that separates a markdown header from
/// its body. It carries no content and must not become a row.
fn is_separator_row(row: &[(String, usize)]) -> bool {
    !row.is_empty()
        && row.iter().all(|(text, _)| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|character| character == '-' || character == ':')
        })
}

/// Finds tables among the engine's lines.
pub fn scan(lines: &[String]) -> Vec<TextTable> {
    let splits = lines
        .iter()
        .map(|line| split_markdown(line).unwrap_or_else(|| split_line(line)))
        .collect::<Vec<_>>();
    let separators = splits
        .iter()
        .map(|row| is_separator_row(row))
        .collect::<Vec<bool>>();
    let longest = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let mut tables: Vec<TextTable> = Vec::new();
    let mut index = 0usize;
    while index < splits.len() {
        let columns = splits[index].len();
        if columns < MIN_COLUMNS {
            index += 1;
            continue;
        }
        let mut end = index;
        while end + 1 < splits.len()
            && splits[end + 1].len() >= MIN_COLUMNS
            && (splits[end + 1].len() as i32 - splits[end].len() as i32).abs() <= 1
        {
            end += 1;
        }
        let rows = (index..=end)
            .filter(|line| !separators[*line])
            .map(|line| &splits[line])
            .collect::<Vec<_>>();
        if rows.len() >= MIN_ROWS {
            let offsets = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|(_, offset)| *offset as f32 / longest)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            tables.push(TextTable {
                first_line: index,
                last_line: end,
                rows: rows
                    .iter()
                    .map(|row| row.iter().map(|(text, _)| text.clone()).collect())
                    .collect(),
                column_offsets: offsets,
            });
        }
        index = end + 1;
    }
    tables
}

/// Builds a table block from a [`TextTable`].
pub fn to_block(table: &TextTable, line_count: usize) -> Block {
    let total = line_count.max(1) as f32;
    let rows = table.rows.len().max(1);
    let columns = table
        .rows
        .iter()
        .map(|row| row.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let top = table.first_line as f32 / total;
    // The table owns every line of its span, separator rows included.
    let height = (table.last_line.saturating_sub(table.first_line) + 1) as f32 / total;
    let row_height = height / rows as f32;

    let mut cells: Vec<TableCell> = Vec::new();
    let mut text_rows: Vec<String> = Vec::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut joined = String::new();
        let row_offsets = table.column_offsets.get(row_index);
        for (column, cell) in row.iter().enumerate() {
            let offset = row_offsets
                .and_then(|offsets| offsets.get(column))
                .copied()
                .unwrap_or(column as f32 / columns as f32);
            let next = row_offsets
                .and_then(|offsets| offsets.get(column + 1))
                .copied()
                .unwrap_or(1.0);
            let cell_width = (next - offset).max(0.02);
            cells.push(TableCell {
                row: row_index as u32,
                column: column as u32,
                text: cell.clone(),
                bbox: BoundingBox::new(
                    offset,
                    top + row_height * row_index as f32,
                    cell_width,
                    row_height,
                ),
                row_span: 1,
                column_span: 1,
            });
            if column > 0 {
                joined.push_str(" | ");
            }
            joined.push_str(cell);
        }
        text_rows.push(joined);
    }

    Block {
        id: String::new(),
        kind: BlockKind::Table,
        text: text_rows.join("\n"),
        bbox: BoundingBox::new(0.0, top, 1.0, height),
        reading_order: 0,
        confidence: 0.8,
        bbox_source: BboxSource::Reconstructed,
        cells: Some(cells),
        latex: None,
    }
}

/// Builds a plain text block for one engine line.
pub fn to_text_block(text: &str, line: usize, line_count: usize) -> Block {
    let total = line_count.max(1) as f32;
    Block {
        id: String::new(),
        kind: BlockKind::Text,
        text: text.trim().to_string(),
        bbox: BoundingBox::new(0.0, line as f32 / total, 1.0, 1.0 / total),
        reading_order: 0,
        confidence: 0.7,
        bbox_source: BboxSource::Reconstructed,
        cells: None,
        latex: None,
    }
}

/// True when the line belongs to one of the detected tables.
pub fn is_table_line(tables: &[TextTable], line: usize) -> bool {
    tables
        .iter()
        .any(|table| line >= table.first_line && line <= table.last_line)
}
