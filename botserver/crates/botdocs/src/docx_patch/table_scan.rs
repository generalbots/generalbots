//! Parsing of editor HTML tables and stored OOXML tables for #4210.
//!
//! The editor HTML produced by `convert_docx_to_html` carries the table's
//! imported style (`data-docx-tbl-style`, widths, borders, header rows, cell
//! spans and empty rows/cells). Those imported attributes are the baseline, not
//! edits. This module therefore keeps two views of each HTML table:
//!
//! * a normalized style/structure signature, compared with the signature of
//!   the same package re-imported as HTML (any difference is an edit);
//! * the legacy style checks, used as a fallback when the package cannot be
//!   converted to HTML and only the hand-built/legacy table markup is present.

use super::scan::qualified_name;
use super::table_attrs::{
    cell_attrs_unsupported, cell_structure_signature, normalized_attrs, parse_attrs,
    table_attrs_unsupported, CELL_STRUCTURE_ATTRS,
};
use crate::math_omml_scan::next_tag;
use crate::storage_core::{decode_html_entities, strip_html};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HtmlTable {
    pub(super) style: String,
    pub(super) col_styles: Vec<String>,
    pub(super) row_styles: Vec<String>,
    pub(super) cell_styles: Vec<Vec<String>>,
    pub(super) structure: Vec<RowShape>,
    pub(super) empty_rows: Vec<Vec<bool>>,
    pub(super) legacy_style_edit: bool,
    pub(super) legacy_structure_edit: bool,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) col_attrs: Vec<Vec<(String, String)>>,
    pub(super) cell_attrs: Vec<Vec<Vec<(String, String)>>>,
    pub(super) cell_inner: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RowShape {
    pub(super) section: String,
    pub(super) cells: Vec<CellShape>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CellShape {
    pub(super) tag: String,
    pub(super) span: String,
    pub(super) empty: bool,
}

pub(super) struct XmlTable {
    pub(super) rows: Vec<Vec<bool>>,
    pub(super) open_end: usize,
    pub(super) close_start: usize,
}

struct HtmlTableBuilder {
    style: String,
    attrs: Vec<(String, String)>,
    legacy_style_edit: bool,
    open_end: usize,
    close_start: usize,
}

struct RowBuilder {
    style: String,
    section: String,
    cells: Vec<CellShape>,
    cell_styles: Vec<String>,
    cell_attrs: Vec<Vec<(String, String)>>,
    cell_inner: Vec<String>,
    empty: Vec<bool>,
}

struct PendingCell {
    attrs: Vec<(String, String)>,
    tag: String,
    start: usize,
}

fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    let bytes = haystack.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }
    bytes.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle.iter())
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

pub(super) fn parse_html_tables(html: &str) -> Vec<HtmlTable> {
    // #4833 — a table-free virtualized body must not pay a full HTML tag
    // walk on every autosave.
    if !contains_ascii_ci(html, b"<table") {
        return Vec::new();
    }
    let mut builders: Vec<HtmlTableBuilder> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut pos = 0;
    while let Some(tag) = next_tag(html, pos) {
        pos = tag.end;
        if !tag.local.eq_ignore_ascii_case("table") {
            continue;
        }
        if tag.opening {
            let attrs = parse_attrs(tag.body);
            let index = builders.len();
            let legacy_style_edit = table_attrs_unsupported(&attrs);
            builders.push(HtmlTableBuilder {
                style: normalized_attrs(&attrs, &[]),
                attrs,
                legacy_style_edit,
                open_end: tag.end,
                close_start: html.len(),
            });
            stack.push(index);
        } else if tag.closing {
            if let Some(index) = stack.pop() {
                if let Some(builder) = builders.get_mut(index) {
                    builder.close_start = tag.start;
                }
            }
        }
    }
    builders
        .into_iter()
        .map(|builder| parse_html_table_body(html, builder))
        .collect()
}

fn parse_html_table_body(html: &str, builder: HtmlTableBuilder) -> HtmlTable {
    let mut table = HtmlTable {
        style: builder.style,
        col_styles: Vec::new(),
        row_styles: Vec::new(),
        cell_styles: Vec::new(),
        structure: Vec::new(),
        empty_rows: Vec::new(),
        legacy_style_edit: builder.legacy_style_edit,
        legacy_structure_edit: false,
        attrs: builder.attrs,
        col_attrs: Vec::new(),
        cell_attrs: Vec::new(),
        cell_inner: Vec::new(),
    };
    let mut nested_tables = 0usize;
    let mut section = String::new();
    let mut row: Option<RowBuilder> = None;
    let mut cell: Option<PendingCell> = None;
    let mut pos = builder.open_end;
    while let Some(tag) = next_tag(html, pos) {
        if tag.start >= builder.close_start {
            break;
        }
        pos = tag.end;
        let name = tag.local.to_ascii_lowercase();
        if name == "table" {
            if tag.opening {
                nested_tables += 1;
            } else if tag.closing {
                nested_tables = nested_tables.saturating_sub(1);
            }
            continue;
        }
        if nested_tables > 0 {
            continue;
        }
        match name.as_str() {
            "col" => {
                if tag.opening || tag.self_closing {
                    let attrs = parse_attrs(tag.body);
                    table.col_styles.push(normalized_attrs(&attrs, &[]));
                    table.col_attrs.push(attrs);
                }
            }
            "thead" | "tbody" | "tfoot" => {
                if tag.self_closing {
                    continue;
                }
                let attrs = parse_attrs(tag.body);
                if !attrs.is_empty() {
                    table.legacy_style_edit = true;
                }
                if tag.opening {
                    if name == "thead" || name == "tfoot" {
                        table.legacy_structure_edit = true;
                    }
                    section = name;
                } else if tag.closing {
                    section.clear();
                }
            }
            "tr" => {
                if tag.opening || tag.self_closing {
                    let attrs = parse_attrs(tag.body);
                    if !attrs.is_empty() {
                        table.legacy_style_edit = true;
                    }
                    row = Some(RowBuilder {
                        style: normalized_attrs(&attrs, &[]),
                        section: section.clone(),
                        cells: Vec::new(),
                        cell_styles: Vec::new(),
                        cell_attrs: Vec::new(),
                        cell_inner: Vec::new(),
                        empty: Vec::new(),
                    });
                } else if tag.closing {
                    if let Some(finished) = row.take() {
                        push_row(&mut table, finished);
                    }
                }
                if tag.self_closing {
                    if let Some(finished) = row.take() {
                        push_row(&mut table, finished);
                    }
                }
            }
            "td" | "th" => {
                if tag.opening || tag.self_closing {
                    if name == "th" {
                        table.legacy_structure_edit = true;
                    }
                    let attrs = parse_attrs(tag.body);
                    let (style, structure) = cell_attrs_unsupported(&attrs);
                    table.legacy_style_edit |= style;
                    table.legacy_structure_edit |= structure;
                    if tag.self_closing {
                        if let Some(current) = row.as_mut() {
                            push_cell(current, &attrs, &name, true, String::new());
                        }
                    } else {
                        cell = Some(PendingCell {
                            attrs,
                            tag: name,
                            start: tag.end,
                        });
                    }
                } else if tag.closing {
                    if let Some(pending) = cell.take() {
                        let inner = &html[pending.start..tag.start];
                        if let Some(current) = row.as_mut() {
                            push_cell(
                                current,
                                &pending.attrs,
                                &pending.tag,
                                has_no_visible_text(inner),
                                inner.to_string(),
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(finished) = row.take() {
        push_row(&mut table, finished);
    }
    table
}

fn push_row(table: &mut HtmlTable, row: RowBuilder) {
    table.row_styles.push(row.style);
    table.cell_styles.push(row.cell_styles);
    table.cell_attrs.push(row.cell_attrs);
    table.cell_inner.push(row.cell_inner);
    table.empty_rows.push(row.empty);
    table.structure.push(RowShape {
        section: row.section,
        cells: row.cells,
    });
}

fn push_cell(
    row: &mut RowBuilder,
    attrs: &[(String, String)],
    tag: &str,
    empty: bool,
    inner: String,
) {
    row.cells.push(CellShape {
        tag: tag.to_string(),
        span: cell_structure_signature(attrs),
        empty,
    });
    row.cell_styles
        .push(normalized_attrs(attrs, CELL_STRUCTURE_ATTRS));
    row.cell_attrs.push(attrs.to_vec());
    row.cell_inner.push(inner);
    row.empty.push(empty);
}

pub(super) fn parse_xml_tables(xml: &str) -> Vec<XmlTable> {
    if !xml.contains("<w:tbl") {
        return Vec::new();
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut pos = 0;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if qualified_name(tag.body) != "w:tbl" {
            continue;
        }
        if tag.opening {
            let index = ranges.len();
            ranges.push((tag.end, xml.len()));
            stack.push(index);
        } else if tag.closing {
            if let Some(index) = stack.pop() {
                if let Some(range) = ranges.get_mut(index) {
                    range.1 = tag.start;
                }
            }
        }
    }
    ranges
        .into_iter()
        .map(|(open_end, close_start)| XmlTable {
            rows: parse_xml_table_body(xml, open_end, close_start),
            open_end,
            close_start,
        })
        .collect()
}

fn parse_xml_table_body(xml: &str, start: usize, end: usize) -> Vec<Vec<bool>> {
    let mut rows: Vec<Vec<bool>> = Vec::new();
    let mut row: Option<Vec<bool>> = None;
    let mut cell_start: Option<usize> = None;
    let mut nested_tables = 0usize;
    let mut pos = start;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= end {
            break;
        }
        pos = tag.end;
        let name = qualified_name(tag.body);
        if name == "w:tbl" {
            if tag.opening {
                nested_tables += 1;
            } else if tag.closing {
                nested_tables = nested_tables.saturating_sub(1);
            }
            continue;
        }
        if nested_tables > 0 {
            continue;
        }
        match name {
            "w:tr" => {
                if tag.opening {
                    row = Some(Vec::new());
                } else if tag.closing {
                    if let Some(finished) = row.take() {
                        rows.push(finished);
                    }
                }
            }
            "w:tc" => {
                if tag.opening {
                    cell_start = Some(tag.end);
                } else if tag.closing {
                    if let Some(cell_start) = cell_start.take() {
                        let inner = &xml[cell_start..tag.start];
                        if let Some(cells) = row.as_mut() {
                            cells.push(has_no_visible_text(inner));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(cells) = row {
        rows.push(cells);
    }
    rows
}

fn has_no_visible_text(fragment: &str) -> bool {
    let text = decode_html_entities(&strip_html(fragment));
    text.trim().is_empty()
}
