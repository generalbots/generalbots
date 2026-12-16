//! #4210 — table edits that the paragraph patcher cannot express.
//!
//! `patch_docx` rewrites only the text runs of changed `<w:p>` paragraphs. That
//! keeps an untouched table's `<w:tblPr>` (including `<w:tblStyle>`) and every
//! empty `<w:tr>`/`<w:tc>` byte-identical, but it also means a save that only
//! changed a table style or added/removed an empty row/column would look
//! identical to the paragraph model and be silently dropped. This module
//! compares the HTML table structure with the stored package and reports a
//! typed refusal for any table edit the patcher does not support, so the
//! caller leaves the package untouched instead of losing the edit.

use super::scan::qualified_name;
use super::DocxPatchWarning;
use crate::math_omml_scan::next_tag;
use crate::storage_core::{decode_html_entities, strip_html};

const LEGACY_TABLE_STYLE: &str = "border-collapse:collapse;width:100%";
const LEGACY_CELL_STYLE: &str =
    "border:1pxsolid#ccc;overflow-wrap:anywhere;padding:8px;vertical-align:top";

struct HtmlTable {
    style_edit: bool,
    structure_edit: bool,
    rows: Vec<Vec<bool>>,
}

struct HtmlTableBuilder {
    style_edit: bool,
    open_end: usize,
    close_start: usize,
    rows: Vec<Vec<bool>>,
}

struct XmlTable {
    rows: Vec<Vec<bool>>,
}

/// Return the first typed warning when the HTML asks for a table edit the
/// paragraph patcher cannot write, or `None` when the table structure matches
/// (or the HTML carries no table markup at all, as the editing open path does).
pub(crate) fn check_table_edits(xml: &str, html: &str) -> Option<DocxPatchWarning> {
    let html_tables = parse_html_tables(html);
    if html_tables.is_empty() {
        return None;
    }
    let xml_tables = parse_xml_tables(xml);
    if html_tables.len() != xml_tables.len() {
        return Some(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    for (table, (html_table, xml_table)) in html_tables.iter().zip(xml_tables.iter()).enumerate() {
        if html_table.style_edit {
            return Some(DocxPatchWarning::TableStyleChange { table });
        }
        if html_table.structure_edit || html_table.rows != xml_table.rows {
            return Some(DocxPatchWarning::TableStructureChange { table });
        }
    }
    None
}

fn parse_html_tables(html: &str) -> Vec<HtmlTable> {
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
            builders.push(HtmlTableBuilder {
                style_edit: table_attrs_unsupported(&attrs),
                open_end: tag.end,
                close_start: html.len(),
                rows: Vec::new(),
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

fn parse_html_table_body(html: &str, mut builder: HtmlTableBuilder) -> HtmlTable {
    let mut nested_tables = 0usize;
    let mut row: Option<Vec<bool>> = None;
    let mut cell_start: Option<usize> = None;
    let mut structure_edit = false;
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
            "tr" => {
                if tag.opening {
                    let attrs = parse_attrs(tag.body);
                    if !attrs.is_empty() {
                        builder.style_edit = true;
                    }
                    row = Some(Vec::new());
                } else if tag.closing {
                    if let Some(finished) = row.take() {
                        builder.rows.push(finished);
                    }
                }
            }
            "thead" | "tfoot" => {
                if tag.opening {
                    let attrs = parse_attrs(tag.body);
                    if !attrs.is_empty() {
                        builder.style_edit = true;
                    }
                    structure_edit = true;
                }
            }
            "tbody" => {
                if tag.opening {
                    let attrs = parse_attrs(tag.body);
                    if !attrs.is_empty() {
                        builder.style_edit = true;
                    }
                }
            }
            "td" | "th" => {
                if tag.opening {
                    if name == "th" {
                        structure_edit = true;
                    }
                    let attrs = parse_attrs(tag.body);
                    let (style, structure) = cell_attrs_unsupported(&attrs);
                    builder.style_edit |= style;
                    structure_edit |= structure;
                    cell_start = Some(tag.end);
                } else if tag.closing {
                    if let Some(start) = cell_start.take() {
                        let inner = &html[start..tag.start];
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
        builder.rows.push(cells);
    }
    HtmlTable {
        style_edit: builder.style_edit,
        structure_edit,
        rows: builder.rows,
    }
}

fn parse_xml_tables(xml: &str) -> Vec<XmlTable> {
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
        .map(|(start, end)| XmlTable {
            rows: parse_xml_table_body(xml, start, end),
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

fn table_attrs_unsupported(attrs: &[(String, String)]) -> bool {
    attrs.iter().any(|(name, value)| match name.as_str() {
        "class" => value
            .split_whitespace()
            .any(|class| class != "docs-table"),
        "style" => {
            let style = normalize_css(value);
            !style.is_empty() && style != LEGACY_TABLE_STYLE
        }
        "data-docs-tables-id" | "data-docx-tbl-style" | "data-docx-table-style" => false,
        _ => true,
    })
}

fn cell_attrs_unsupported(attrs: &[(String, String)]) -> (bool, bool) {
    let mut style = false;
    let mut structure = false;
    for (name, value) in attrs {
        match name.as_str() {
            "style" => {
                let normalized = normalize_css(value);
                if !normalized.is_empty() && normalized != LEGACY_CELL_STYLE {
                    style = true;
                }
            }
            "class" => {
                if !value.trim().is_empty() {
                    style = true;
                }
            }
            "colspan" | "rowspan" => {
                let value = value.trim();
                if !value.is_empty() && value != "1" && value != "0" {
                    structure = true;
                }
            }
            "scope" => {
                if !value.trim().is_empty() {
                    structure = true;
                }
            }
            "data-docs-tables-id" => {}
            _ => style = true,
        }
    }
    (style, structure)
}

fn normalize_css(value: &str) -> String {
    let mut declarations: Vec<String> = value
        .split(';')
        .map(|declaration| {
            declaration
                .split_whitespace()
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .filter(|declaration| !declaration.is_empty())
        .collect();
    declarations.sort();
    declarations.join(";")
}

fn has_no_visible_text(fragment: &str) -> bool {
    let text = decode_html_entities(&strip_html(fragment));
    text.trim().is_empty()
}

fn parse_attrs(body: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'/' {
        pos += 1;
    }
    while pos < bytes.len() {
        while pos < bytes.len() && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b'/') {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let name_start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
        {
            pos += 1;
        }
        if name_start == pos {
            pos += 1;
            continue;
        }
        let name = body[name_start..pos].to_ascii_lowercase();
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let mut value = String::new();
        if pos < bytes.len() && bytes[pos] == b'=' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let quote = bytes[pos];
                pos += 1;
                let value_start = pos;
                while pos < bytes.len() && bytes[pos] != quote {
                    pos += 1;
                }
                value = body[value_start..pos].to_string();
                if pos < bytes.len() {
                    pos += 1;
                }
            } else {
                let value_start = pos;
                while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                value = body[value_start..pos].trim_end_matches('/').to_string();
            }
        }
        attrs.push((name, value));
    }
    attrs
}
