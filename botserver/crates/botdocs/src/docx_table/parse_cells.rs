//! Parse `w:tr`, `w:tc` and paragraph properties inside tables.

use crate::math_omml_scan::next_tag;

use super::model::{
    DocxTableCell, DocxTableRow, VerticalMerge,
};
use super::parse::parse_table;
use super::style::ThemeColors;
use super::style_parse::{parse_border_set, parse_cell_margins, parse_shading, parse_width};
use super::xml::{attr, attr_u32, element_inner, on_value};

pub(super) fn parse_row(inner: &str, theme: &ThemeColors) -> DocxTableRow {
    let mut row = DocxTableRow::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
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
            "tblPrEx" => {
                row.unsupported.push(tag.local.to_string());
                if let Some((_, after)) = element_inner(inner, &tag) {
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
        if tag.closing {
            pos = tag.end;
            continue;
        }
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
    let mut saw_paragraph = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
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
                    if !saw_paragraph {
                        cell.text_align = alignment;
                        saw_paragraph = true;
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
        if tag.closing {
            pos = tag.end;
            continue;
        }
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
            "noWrap" => {
                cell.no_wrap = on_value(attr(&tag.body, "val").as_deref());
                cell.no_wrap_specified = true;
            }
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
        if tag.closing {
            pos = tag.end;
            continue;
        }
        if tag.local == "pPr" && tag.opening {
            if let Some((content, after)) = element_inner(p_inner, &tag) {
                let mut inner_pos = 0usize;
                while let Some(child) = next_tag(content, inner_pos) {
                    if child.closing {
                        inner_pos = child.end;
                        continue;
                    }
                    if child.local == "pPrChange" {
                        if let Some((_, child_after)) = element_inner(content, &child) {
                            inner_pos = child_after;
                            continue;
                        }
                    }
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
