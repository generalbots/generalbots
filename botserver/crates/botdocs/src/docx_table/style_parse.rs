use crate::math_omml_scan::next_tag;

use super::model::CellMargin;
use super::style::{StyleConditional, TableStyleDef, TableStyleProps, ThemeColors};
use super::style_parse_cell::{parse_cell_props, paragraph_alignment, parse_text_style};
use super::xml::{self, attr, attr_u32, element_inner, on_value};

pub(crate) use super::style_parse_cell::{
    parse_border_set, parse_cell_margins, parse_shading, parse_width, width_kind,
};

pub(crate) fn parse_table_style(
    tag_body: &str,
    inner: &str,
    theme: &ThemeColors,
) -> Option<TableStyleDef> {
    if attr(tag_body, "type").as_deref() != Some("table") {
        return None;
    }
    let id = attr(tag_body, "styleId")?;
    let mut def = TableStyleDef {
        id,
        default: attr(tag_body, "default")
            .as_deref()
            .map(|value| on_value(Some(value)))
            .unwrap_or(false),
        ..Default::default()
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
        match tag.local {
            "name" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    def.name = attr(&tag.body, "val")
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or_else(|| xml::text_content(content));
                    pos = after;
                    continue;
                }
            }
            "basedOn" => {
                def.based_on = attr(&tag.body, "val");
            }
            "tblPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    def.table = parse_table_props(content, theme);
                    pos = after;
                    continue;
                }
            }
            "tcPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    def.cell = parse_cell_props(content, theme);
                    pos = after;
                    continue;
                }
            }
            "rPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    def.text = parse_text_style(content, theme);
                    pos = after;
                    continue;
                }
            }
            "pPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(alignment) = paragraph_alignment(content) {
                        def.text.alignment = Some(alignment);
                    }
                    pos = after;
                    continue;
                }
            }
            "tblStylePr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(kind) = attr(&tag.body, "type").filter(|kind| !kind.trim().is_empty()) {
                        let conditional = parse_conditional(content, theme);
                        let entry = def
                            .conditionals
                            .entry(normalise_conditional_kind(&kind))
                            .or_default();
                        overlay_conditional(entry, &conditional);
                    }
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
    Some(def)
}

fn normalise_conditional_kind(kind: &str) -> String {
    let key = kind.trim();
    let known = [
        ("wholetable", "wholeTable"),
        ("firstrow", "firstRow"),
        ("lastrow", "lastRow"),
        ("firstcol", "firstCol"),
        ("lastcol", "lastCol"),
        ("band1horz", "band1Horz"),
        ("band2horz", "band2Horz"),
        ("band1vert", "band1Vert"),
        ("band2vert", "band2Vert"),
        ("nwcell", "nwCell"),
        ("necell", "neCell"),
        ("swcell", "swCell"),
        ("secell", "seCell"),
    ];
    for (lower, canonical) in known {
        if key.eq_ignore_ascii_case(lower) {
            return canonical.to_string();
        }
    }
    key.to_string()
}

fn parse_conditional(inner: &str, theme: &ThemeColors) -> StyleConditional {
    let mut conditional = StyleConditional::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
        match tag.local {
            "tblPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    conditional.table = parse_table_props(content, theme);
                    pos = after;
                    continue;
                }
            }
            "tcPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    conditional.cell = parse_cell_props(content, theme);
                    pos = after;
                    continue;
                }
            }
            "rPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    conditional.text = parse_text_style(content, theme);
                    pos = after;
                    continue;
                }
            }
            "pPr" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    if let Some(alignment) = paragraph_alignment(content) {
                        conditional.text.alignment = Some(alignment);
                    }
                    pos = after;
                    continue;
                }
            }
            _ => {}
        }
        pos = tag.end;
    }
    conditional
}

fn overlay_conditional(base: &mut StyleConditional, over: &StyleConditional) {
    if over.table.width.is_some() {
        base.table.width = over.table.width;
    }
    if over.table.justification.is_some() {
        base.table.justification = over.table.justification.clone();
    }
    if over.table.indent.is_some() {
        base.table.indent = over.table.indent.clone();
    }
    if over.table.cell_spacing.is_some() {
        base.table.cell_spacing = over.table.cell_spacing.clone();
    }
    if over.table.layout.is_some() {
        base.table.layout = over.table.layout.clone();
    }
    if !over.table.borders.is_empty() {
        base.table.borders = base.table.borders.overlay(&over.table.borders);
    }
    if !over.table.cell_margins.is_empty() {
        base.table.cell_margins = base.table.cell_margins.overlay(&over.table.cell_margins);
    }
    if over.table.row_band_size.is_some() {
        base.table.row_band_size = over.table.row_band_size;
    }
    if over.table.col_band_size.is_some() {
        base.table.col_band_size = over.table.col_band_size;
    }
    if over.table.shading.is_some() {
        base.table.shading = over.table.shading.clone();
    }
    if !over.cell.borders.is_empty() {
        base.cell.borders = base.cell.borders.overlay(&over.cell.borders);
    }
    if over.cell.shading.is_some() {
        base.cell.shading = over.cell.shading.clone();
    }
    if !over.cell.margins.is_empty() {
        base.cell.margins = base.cell.margins.overlay(&over.cell.margins);
    }
    if over.cell.vertical_align.is_some() {
        base.cell.vertical_align = over.cell.vertical_align.clone();
    }
    if over.cell.text_direction.is_some() {
        base.cell.text_direction = over.cell.text_direction.clone();
    }
    if over.cell.no_wrap.is_some() {
        base.cell.no_wrap = over.cell.no_wrap;
    }
    if over.text.bold.is_some() {
        base.text.bold = over.text.bold;
    }
    if over.text.italic.is_some() {
        base.text.italic = over.text.italic;
    }
    if over.text.underline.is_some() {
        base.text.underline = over.text.underline;
    }
    if over.text.strike.is_some() {
        base.text.strike = over.text.strike;
    }
    if over.text.color.is_some() {
        base.text.color = over.text.color.clone();
    }
    if over.text.font_size_half_points.is_some() {
        base.text.font_size_half_points = over.text.font_size_half_points;
    }
    if over.text.font_family.is_some() {
        base.text.font_family = over.text.font_family.clone();
    }
    if over.text.all_caps.is_some() {
        base.text.all_caps = over.text.all_caps;
    }
    if over.text.small_caps.is_some() {
        base.text.small_caps = over.text.small_caps;
    }
    if over.text.alignment.is_some() {
        base.text.alignment = over.text.alignment.clone();
    }
}

fn parse_table_props(inner: &str, theme: &ThemeColors) -> TableStyleProps {
    let mut props = TableStyleProps::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
        match tag.local {
            "tblBorders" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    props.borders = parse_border_set(content, theme);
                    pos = after;
                    continue;
                }
            }
            "tblCellMar" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    props.cell_margins = parse_cell_margins(content);
                    pos = after;
                    continue;
                }
            }
            "shd" => props.shading = parse_shading(&tag.body, theme),
            "tblW" => props.width = parse_width(&tag.body),
            "jc" => props.justification = attr(&tag.body, "val"),
            "tblInd" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    props.indent = Some(CellMargin {
                        kind: width_kind(&tag.body),
                        value: w,
                    });
                }
            }
            "tblCellSpacing" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    props.cell_spacing = Some(CellMargin {
                        kind: width_kind(&tag.body),
                        value: w,
                    });
                }
            }
            "tblLayout" => props.layout = attr(&tag.body, "type"),
            "tblStyleRowBandSize" => {
                props.row_band_size = attr_u32(&tag.body, "val").map(|v| v as usize);
            }
            "tblStyleColBandSize" => {
                props.col_band_size = attr_u32(&tag.body, "val").map(|v| v as usize);
            }
            _ => {}
        }
        pos = tag.end;
    }
    props
}
