//! Renderers for the layout parser (#3091).
//!
//! Two outputs from the same block list: markdown for a human (tables as pipe
//! tables, formulas as display math) and flattened text in reading order for
//! the search index. Both are produced from the ordered blocks, so they can
//! never disagree with the JSON export.

use super::types::{Block, BlockKind, PageLayout, TableCell};

/// Renders every page to markdown and to searchable text.
pub fn render(pages: &[PageLayout]) -> (String, String) {
    let mut markdown: Vec<String> = Vec::with_capacity(pages.len());
    let mut searchable: Vec<String> = Vec::with_capacity(pages.len());
    for page in pages {
        let page_markdown = page
            .blocks
            .iter()
            .map(render_block)
            .filter(|rendered| !rendered.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if !page_markdown.is_empty() {
            markdown.push(page_markdown);
        }
        let page_text = page
            .blocks
            .iter()
            .map(|block| block.text.trim().to_string())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !page_text.is_empty() {
            searchable.push(page_text);
        }
    }
    (markdown.join("\n\n"), searchable.join("\n"))
}

/// Markdown for one block.
fn render_block(block: &Block) -> String {
    let text = collapse(&block.text);
    match block.kind {
        BlockKind::Title => format!("# {text}"),
        BlockKind::Heading => format!("## {text}"),
        BlockKind::ListItem => text
            .lines()
            .map(|line| format!("- {}", line.trim()))
            .collect::<Vec<_>>()
            .join("\n"),
        BlockKind::Table => render_table(block),
        BlockKind::Formula => {
            let latex = block.latex.clone().unwrap_or_else(|| text.clone());
            format!("$${latex}$$")
        }
        BlockKind::Image => String::new(),
        BlockKind::Caption | BlockKind::Stamp => format!("*{text}*"),
        _ => text,
    }
}

/// Pipe table for a table block; the first row becomes the header.
fn render_table(block: &Block) -> String {
    let Some(cells) = block.cells.as_ref() else {
        return collapse(&block.text);
    };
    if cells.is_empty() {
        return collapse(&block.text);
    }
    let rows = cells
        .iter()
        .map(|cell| cell.row)
        .max()
        .map(|max| max + 1)
        .unwrap_or(1);
    let columns = cells
        .iter()
        .map(|cell| cell.column)
        .max()
        .map(|max| max + 1)
        .unwrap_or(1);

    let mut grid: Vec<Vec<&TableCell>> = vec![Vec::with_capacity(columns as usize); rows as usize];
    for cell in cells {
        let row = cell.row as usize;
        let column = cell.column as usize;
        if row < grid.len() && column < columns as usize {
            grid[row].push(cell);
        }
    }
    let Some(header) = grid.first() else {
        return collapse(&block.text);
    };
    let mut lines: Vec<String> = Vec::with_capacity(rows as usize + 1);
    lines.push(format_table_row(header, columns));
    lines.push(format!("|{}", " --- |".repeat(columns as usize)));
    for row in &grid[1..] {
        lines.push(format_table_row(row, columns));
    }
    lines.join("\n")
}

fn format_table_row(row: &[&TableCell], columns: u32) -> String {
    let mut cells: Vec<String> = vec![String::new(); columns as usize];
    for cell in row {
        if (cell.column as usize) < cells.len() {
            cells[cell.column as usize] = escape(&collapse(&cell.text));
        }
    }
    format!("| {} |", cells.join(" | "))
}

/// Joins a block's lines into one paragraph.
fn collapse(text: &str) -> String {
    text.lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Escapes the characters a markdown table cell cannot carry.
fn escape(text: &str) -> String {
    text.replace('|', "\\|")
}
