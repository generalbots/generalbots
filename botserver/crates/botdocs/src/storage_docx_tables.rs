//! Renders docx-rs table cell content using the raw OOXML table layout.

use std::collections::HashMap;

use docx_rs::{Table, TableCellContent, TableChild, TableRowChild};

use crate::docx_table::{build_layout, grid_gap_cell, TableRenderCursor};
use crate::storage_core::escape_html;

/// Renders a table and its nested tables. Cell paragraphs keep one `<p>` per
/// `w:p` (#3811); spans, grids, borders, fills, margins and header semantics
/// come from the downloaded raw OOXML table model.
pub(crate) fn push_table_html(
    html: &mut String,
    table: &Table,
    images: &HashMap<String, String>,
    cursor: &mut TableRenderCursor<'_>,
    styles: &crate::docx_fidelity::StyleTable,
) {
    let raw = cursor.take();
    let layout: Option<crate::docx_table::TableLayout> = raw.map(|raw| build_layout(raw, cursor.styles));
    if let Some(layout) = &layout {
        html.push_str(&layout.table_open);
    } else {
        html.push_str(r#"<table class="docs-table" style="border-collapse:collapse;width:auto">"#);
    }

    let total_rows = table.rows.len();
    let header_rows = layout
        .as_ref()
        .map(|layout| layout.header_rows)
        .unwrap_or(0)
        .min(total_rows);
    if header_rows > 0 {
        html.push_str("<thead>");
    } else {
        html.push_str("<tbody>");
    }

    for (row_index, row) in table.rows.iter().enumerate() {
        let TableChild::TableRow(tr) = row;
        if header_rows > 0 && row_index == header_rows {
            html.push_str("</thead><tbody>");
        }
        let row_layout = layout
            .as_ref()
            .and_then(|layout| layout.rows.get(row_index));
        if let Some(row_layout) = row_layout {
            html.push_str(&row_layout.open);
            for gap_index in 0..row_layout.grid_before {
                html.push_str(&grid_gap_cell("before", gap_index));
            }
        } else {
            html.push_str("<tr>");
        }
        for (cell_index, cell) in tr.cells.iter().enumerate() {
            let TableRowChild::TableCell(tc) = cell;
            let cell_layout = row_layout.and_then(|row| row.cells.get(cell_index));
            if cell_layout.map(|cell| cell.continuation).unwrap_or(false) {
                if let Some(raw_table) = raw {
                    if let Some(raw_cell) = raw_table
                        .rows
                        .get(row_index)
                        .and_then(|row| row.cells.get(cell_index))
                    {
                        cursor.skip_nested_tables(&raw_cell.nested_tables);
                    }
                }
                continue;
            }
            let tag = match cell_layout {
                Some(cell_layout) => {
                    html.push_str(&cell_layout.open);
                    if cell_layout.open.starts_with("<th") {
                        "th"
                    } else {
                        "td"
                    }
                }
                None => {
                    html.push_str("<td>");
                    "td"
                }
            };
            let mut wrote = false;
            for content in &tc.children {
                match content {
                    TableCellContent::Paragraph(para) => {
                        html.push_str(&crate::storage_docx::paragraph_block_html(
                            para, images, "", styles,
                        ));
                        wrote = true;
                    }
                    TableCellContent::Table(nested) => {
                        push_table_html(html, nested, images, cursor, styles);
                        wrote = true;
                    }
                    TableCellContent::StructuredDataTag(tag) => {
                        push_data_tag_html(html, tag, images, cursor, styles);
                        wrote = true;
                    }
                    _ => {}
                }
            }
            if !wrote {
                html.push_str("<p><br></p>");
            }
            html.push_str("</");
            html.push_str(tag);
            html.push('>');
        }
        if let Some(row_layout) = row_layout {
            for gap_index in 0..row_layout.grid_after {
                html.push_str(&grid_gap_cell(
                    "after",
                    row_layout.grid_after_start + gap_index,
                ));
            }
        }
        html.push_str("</tr>");
    }

    if header_rows > 0 {
        if total_rows > header_rows {
            html.push_str("</tbody>");
        } else {
            html.push_str("</thead>");
        }
    } else {
        html.push_str("</tbody>");
    }
    html.push_str("</table>");

    if let Some(note) = layout
        .as_ref()
        .and_then(|layout| layout.compatibility_note.as_ref())
    {
        let codes = layout
            .as_ref()
            .map(|layout| layout.table_open.as_str())
            .unwrap_or_default();
        let codes = compatibility_codes(codes);
        html.push_str(&format!(
            r#"<div class="gb-docx-compat-note" data-docx-compat="{}" data-docx-compat-note="1">{}</div>"#,
            escape_html(&codes),
            escape_html(note)
        ));
    }
}

/// Paragraphs wrapped in a structured document tag keep their own blocks.
pub(crate) fn push_data_tag_html(
    html: &mut String,
    tag: &docx_rs::StructuredDataTag,
    images: &HashMap<String, String>,
    cursor: &mut TableRenderCursor<'_>,
    styles: &crate::docx_fidelity::StyleTable,
) {
    for child in &tag.children {
        match child {
            docx_rs::StructuredDataTagChild::Paragraph(para) => {
                html.push_str(&crate::storage_docx::paragraph_block_html(
                    para, images, "", styles,
                ));
            }
            docx_rs::StructuredDataTagChild::Table(table) => {
                push_table_html(html, table, images, cursor, styles);
            }
            docx_rs::StructuredDataTagChild::StructuredDataTag(nested) => {
                push_data_tag_html(html, nested, images, cursor, styles);
            }
            _ => {}
        }
    }
}

fn compatibility_codes(table_open: &str) -> String {
    let marker = r#"data-docx-compat=""#;
    let Some(start) = table_open.find(marker) else {
        return String::new();
    };
    let rest = &table_open[start + marker.len()..];
    let Some(end) = rest.find('"') else {
        return String::new();
    };
    rest[..end].to_string()
}
