//! Parse `word/document.xml` table structure and direct formatting.

use crate::math_omml_scan::next_tag;

use super::model::DocxTable;
use super::model::TableLook;
use super::parse_cells::parse_row;
use super::style::ThemeColors;
use super::style_parse::{
    parse_border_set, parse_cell_margins, parse_shading, parse_width, width_kind,
};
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

pub(super) fn parse_table(tag_body: &str, inner: &str, theme: &ThemeColors) -> DocxTable {
    let mut table = DocxTable {
        caption: clean_alt_text(attr(tag_body, "tblCaption")),
        description: clean_alt_text(attr(tag_body, "tblDescription")),
        ..Default::default()
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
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
                    if let Some(value) = caption_text(&tag.body, content) {
                        table.caption = Some(value);
                    }
                    pos = after;
                    continue;
                }
            }
            "tblDescription" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(value) = caption_text(&tag.body, content) {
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

fn clean_alt_text(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn caption_text(tag_body: &str, inner: &str) -> Option<String> {
    clean_alt_text(attr(tag_body, "val")).or_else(|| {
        let text = xml::text_content(inner);
        clean_alt_text(Some(text))
    })
}

fn parse_grid(inner: &str) -> Vec<u32> {
    let mut grid = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if !tag.closing && tag.local == "gridCol" {
            grid.push(attr_u32(&tag.body, "w").unwrap_or(0));
        }
        pos = tag.end;
    }
    grid
}

fn parse_table_props(inner: &str, table: &mut DocxTable, theme: &ThemeColors) {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
        match tag.local {
            "tblStyle" => table.style_id = attr(&tag.body, "val"),
            "tblW" => table.width = parse_width(&tag.body),
            "jc" => table.justification = attr(&tag.body, "val"),
            "tblInd" => match attr(&tag.body, "w") {
                Some(raw) => match raw.trim().parse::<i32>() {
                    Ok(value) if value >= 0 => {
                        table.indent = Some(CellMargin {
                            kind: width_kind(&tag.body),
                            value: value as u32,
                        });
                    }
                    Ok(_) => table.unsupported.push("negative tblInd".to_string()),
                    Err(_) => {}
                },
                None => {}
            },
            "tblCellSpacing" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    table.cell_spacing = Some(CellMargin {
                        kind: width_kind(&tag.body),
                        value: w,
                    });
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
            "shd" => table.shading = parse_shading(&tag.body, theme),
            "tblCaption" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(value) = caption_text(&tag.body, content) {
                        table.caption = Some(value);
                    }
                    pos = after;
                    continue;
                }
            }
            "tblDescription" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(value) = caption_text(&tag.body, content) {
                        table.description = Some(value);
                    }
                    pos = after;
                    continue;
                }
            }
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
        .and_then(|raw| {
            let value = raw.trim();
            let digits = value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .unwrap_or(value);
            u32::from_str_radix(digits, 16).ok()
        })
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
