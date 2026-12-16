//! Parse `word/document.xml` table structure and direct formatting.

use crate::math_omml_scan::next_tag;

use super::model::{
    DocxTable, DocxTableRow, DocxTableCell, TableLook, VerticalMerge, WidthKind,
};
use super::style::ThemeColors;
use super::style_parse::{parse_border_set, parse_cell_margins, parse_shading, parse_width};
use super::xml::{self, attr, attr_u32, element_inner, matching_close, on_value};

/// Every table in document order, with nested tables kept inside their cell.
pub(crate) fn parse_document_tables(xml: &str, theme: &ThemeColors) -> Vec<DocxTable> {
    let mut tables = Vec::new();
    collect_tables(xml, 0, xml.len(), theme, &mut tables);
    tables
}

fn collect_tables(
    xml: &str,
    from: usize,
    until: usize,
    theme: &ThemeColors,
    out: &mut Vec<DocxTable>,
) {
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= until {
            break;
        }
        if tag.local == "p" && tag.opening {
            if let Some(close) = matching_close(xml, tag.end, "p") {
                if close.end > pos {
                    pos = close.end;
                    continue;
                }
            }
        }
        if tag.local == "tbl" && tag.opening {
            if let Some(close) = matching_close(xml, tag.end, "tbl") {
                if close.end <= until {
                    let inner = &xml[tag.end..close.start];
                    out.push(parse_table(&tag.body, inner, theme));
                    pos = close.end;
                    continue;
                }
            }
        }
        pos = tag.end;
    }
}

fn parse_table(tag_body: &str, inner: &str, theme: &ThemeColors) -> DocxTable {
    let mut table = DocxTable {
        caption: attr(tag_body, "tblCaption").filter(|value| !value.trim().is_empty()),
        description: attr(tag_body, "tblDescription").filter(|value| !value.trim().is_empty()),
        ..Default::default()
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "tblPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    parse_table_props(content, &mut table, theme);
                    pos = after;
                    continue;
                }
            }
            "tblGrid" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    table.grid = parse_grid(content);
                    pos = after;
                    continue;
                }
            }
            "tr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    table.rows.push(parse_row(content, theme));
                    pos = after;
                    continue;
                }
            }
            "tblCaption" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    let value = xml::text_content(content);
                    if !value.trim().is_empty() {
                        table.caption = Some(value);
                    }
                    pos = after;
                    continue;
                }
            }
            "tblDescription" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    let value = xml::text_content(content);
                    if !value.trim().is_empty() {
                        table.description = Some(value);
                    }
                    pos = after;
                    continue;
                }
            }
            "tblPrChange" | "tblGridChange" => {
                if let Some((_, after)) = element_inner(inner, &tag) {
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
    table
}

fn parse_grid(inner: &str) -> Vec<u32> {
    let mut grid = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.local == "gridCol" {
            if let Some(value) = attr_u32(&tag.body, "w") {
                grid.push(value);
            }
        }
        pos = tag.end;
    }
    grid
}

fn parse_table_props(inner: &str, table: &mut DocxTable, theme: &ThemeColors) {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "tblStyle" => table.style_id = attr(&tag.body, "val"),
            "tblW" => table.width = parse_width(&tag.body),
            "jc" => table.justification = attr(&tag.body, "val"),
            "tblInd" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    let kind = WidthKind::parse(&attr(&tag.body, "type").unwrap_or_default());
                    table.indent = Some(CellMargin { kind, value: w });
                }
            }
            "tblCellSpacing" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    let kind = WidthKind::parse(&attr(&tag.body, "type").unwrap_or_default());
                    table.cell_spacing = Some(CellMargin { kind, value: w });
                }
            }
            "tblLayout" => table.layout = attr(&tag.body, "type"),
            "tblLook" => table.look = parse_look(&tag.body),
            "tblStyleRowBandSize" => {
                table.row_band_size = attr_u32(&tag.body, "val").map(|v| v as usize);
            }
            "tblStyleColBandSize" => {
                table.col_band_size = attr_u32(&tag.body, "val").map(|v| v as usize);
            }
            "bidiVisual" => table.bidi_visual = on_value(attr(&tag.body, "val").as_deref()),
            "tblBorders" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    table.borders = parse_border_set(content, theme);
                    pos = after;
                    continue;
                }
            }
            "tblCellMar" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    table.cell_margins = parse_cell_margins(content);
                    pos = after;
                    continue;
                }
            }
            "tblpPr" | "tblOverlap" => {
                table.unsupported.push(tag.local.to_string());
            }
            _ => {}
        }
        pos = tag.end;
    }
}

fn parse_look(body: &str) -> TableLook {
    let attributes = xml::attributes(body);
    let val = xml::attr_from(&attributes, "val")
        .and_then(|raw| u32::from_str_radix(raw.trim().trim_start_matches("0x"), 16).ok())
        .unwrap_or(0);
    let flag = |name: &str, bit: u32| -> bool {
        match xml::attr_from(&attributes, name) {
            Some(value) => on_value(Some(&value)),
            None => val & bit != 0,
        }
    };
    let first_row = flag("firstRow", 0x0020);
    let last_row = flag("lastRow", 0x0040);
    let first_column = flag("firstColumn", 0x0080);
    let last_column = flag("lastColumn", 0x0100);
    let no_h_band = flag("noHBand", 0x0200);
    let no_v_band = flag("noVBand", 0x0400);
    let bits = (if first_row { 0x0020u16 } else { 0 })
        | (if last_row { 0x0040u16 } else { 0 })
        | (if first_column { 0x0080u16 } else { 0 })
        | (if last_column { 0x0100u16 } else { 0 })
        | (if no_h_band { 0x0200u16 } else { 0 })
        | (if no_v_band { 0x0400u16 } else { 0 });
    TableLook {
        first_row,
        last_row,
        first_column,
        last_column,
        no_h_band,
        no_v_band,
        bits,
    }
}

fn parse_row(inner: &str, theme: &ThemeColors) -> DocxTableRow {
    let mut row = DocxTableRow::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "trPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    parse_row_props(content, &mut row);
                    pos = after;
                    continue;
                }
            }
            "tc" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    row.cells.push(parse_cell(content, theme));
                    pos = after;
                    continue;
                }
            }
            "trPrChange" => {
                if let Some((_, after)) = element_inner(inner, &tag) {
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
    row
}

fn parse_row_props(inner: &str, row: &mut DocxTableRow) {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "trHeight" => {
                row.height = attr_u32(&tag.body, "val");
                row.height_rule = attr(&tag.body, "hRule");
            }
            "tblHeader" => row.header = on_value(attr(&tag.body, "val").as_deref()),
            "gridBefore" => {
                row.grid_before = attr_u32(&tag.body, "val").unwrap_or(0) as usize;
            }
            "gridAfter" => {
                row.grid_after = attr_u32(&tag.body, "val").unwrap_or(0) as usize;
            }
            "cantSplit" => row.cant_split = on_value(attr(&tag.body, "val").as_deref()),
            "tblCellSpacing" => row.unsupported.push(tag.local.to_string()),
            _ => {}
        }
        pos = tag.end;
    }
}

fn parse_cell(inner: &str, theme: &ThemeColors) -> DocxTableCell {
    let mut cell = DocxTableCell {
        grid_span: 1,
        ..Default::default()
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "tcPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    parse_cell_props(content, &mut cell, theme);
                    pos = after;
                    continue;
                }
            }
            "p" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    let (alignment, bidi) = paragraph_properties(content);
                    if cell.text_align.is_none() {
                        cell.text_align = alignment;
                    }
                    if bidi {
                        cell.rtl = true;
                    }
                    pos = after;
                    continue;
                }
            }
            "tbl" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    cell.nested_tables
                        .push(parse_table(&tag.body, content, theme));
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
    cell
}

fn parse_cell_props(inner: &str, cell: &mut DocxTableCell, theme: &ThemeColors) {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "tcW" => cell.width = parse_width(&tag.body),
            "gridSpan" => {
                cell.grid_span = attr_u32(&tag.body, "val").unwrap_or(1).max(1) as usize;
            }
            "vMerge" => {
                let value = attr(&tag.body, "val").unwrap_or_default();
                cell.v_merge = Some(if value.eq_ignore_ascii_case("restart") {
                    VerticalMerge::Restart
                } else {
                    VerticalMerge::Continue
                });
            }
            "shd" => cell.shading = parse_shading(&tag.body, theme),
            "tcMar" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    cell.margins = parse_cell_margins(content);
                    pos = after;
                    continue;
                }
            }
            "tcBorders" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    cell.borders = parse_border_set(content, theme);
                    pos = after;
                    continue;
                }
            }
            "vAlign" => cell.vertical_align = attr(&tag.body, "val"),
            "textDirection" => cell.text_direction = attr(&tag.body, "val"),
            "noWrap" => cell.no_wrap = on_value(attr(&tag.body, "val").as_deref()),
            "hMerge" | "tcFitText" | "cells" => {
                cell.unsupported.push(tag.local.to_string());
            }
            "tcPrChange" => {
                if let Some((_, after)) = element_inner(inner, &tag) {
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
}

fn paragraph_properties(p_inner: &str) -> (Option<String>, bool) {
    let mut alignment = None;
    let mut bidi = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(p_inner, pos) {
        if tag.local == "pPr" && tag.opening {
            if let Some((content, after)) = element_inner(p_inner, &tag) {
                let mut inner_pos = 0usize;
                while let Some(child) = next_tag(content, inner_pos) {
                    if child.local == "jc" {
                        alignment = attr(&child.body, "val");
                    } else if child.local == "bidi" {
                        bidi = on_value(attr(&child.body, "val").as_deref());
                    }
                    inner_pos = child.end;
                }
                pos = after;
                continue;
            }
        }
        pos = tag.end;
    }
    (alignment, bidi)
}
