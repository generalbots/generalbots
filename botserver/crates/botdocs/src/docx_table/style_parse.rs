use crate::math_omml_scan::next_tag;

use super::model::{Border, BorderSet, CellMargin, CellMargins, Shading, TableWidth, WidthKind};
use super::style::{
    CellStyleProps, StyleConditional, TableStyleDef, TableStyleProps, TextStyle, ThemeColors,
};
use super::style_color::resolve_color;
use super::xml::{self, attr, attr_u32, element_inner, on_value};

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
        match tag.local {
            "name" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    def.name = xml::text_content(content);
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
                    if let Some(kind) = attr(&tag.body, "type").filter(|kind| !kind.is_empty()) {
                        let conditional = parse_conditional(content, theme);
                        let entry = def.conditionals.entry(kind).or_default();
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

fn parse_conditional(inner: &str, theme: &ThemeColors) -> StyleConditional {
    let mut conditional = StyleConditional::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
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
    if over.table.layout.is_some() {
        base.table.layout = over.table.layout.clone();
    }
    if !over.table.borders.is_empty() {
        base.table.borders = base.table.borders.overlay(&over.table.borders);
    }
    if !over.table.cell_margins.is_empty() {
        base.table.cell_margins = base.table.cell_margins.overlay(&over.table.cell_margins);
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
            "tblW" => props.width = parse_width(&tag.body),
            "jc" => props.justification = attr(&tag.body, "val"),
            "tblInd" => {
                if let Some(w) = attr_u32(&tag.body, "w") {
                    let kind = WidthKind::parse(&attr(&tag.body, "type").unwrap_or_default());
                    props.indent = Some(CellMargin { kind, value: w });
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

fn parse_cell_props(inner: &str, theme: &ThemeColors) -> CellStyleProps {
    let mut props = CellStyleProps::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "tcBorders" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    props.borders = parse_border_set(content, theme);
                    pos = after;
                    continue;
                }
            }
            "shd" => props.shading = parse_shading(&tag.body, theme),
            "tcMar" => {
                if let Some((content, after)) = element_inner(inner, &tag) {
                    props.margins = parse_cell_margins(content);
                    pos = after;
                    continue;
                }
            }
            "vAlign" => props.vertical_align = attr(&tag.body, "val"),
            "textDirection" => props.text_direction = attr(&tag.body, "val"),
            "noWrap" => props.no_wrap = Some(on_value(attr(&tag.body, "val").as_deref())),
            _ => {}
        }
        pos = tag.end;
    }
    props
}

fn parse_text_style(inner: &str, theme: &ThemeColors) -> TextStyle {
    let mut style = TextStyle::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        match tag.local {
            "b" => style.bold = Some(on_value(attr(&tag.body, "val").as_deref())),
            "i" => style.italic = Some(on_value(attr(&tag.body, "val").as_deref())),
            "u" => style.underline = Some(on_value(attr(&tag.body, "val").as_deref())),
            "strike" | "dstrike" => {
                style.strike = Some(on_value(attr(&tag.body, "val").as_deref()));
            }
            "color" => {
                style.color = resolve_color(
                    attr(&tag.body, "val").as_deref(),
                    attr(&tag.body, "themeColor").as_deref(),
                    attr(&tag.body, "themeTint").as_deref(),
                    attr(&tag.body, "themeShade").as_deref(),
                    theme,
                );
            }
            "sz" => style.font_size_half_points = attr_u32(&tag.body, "val"),
            "rFonts" => {
                style.font_family = attr(&tag.body, "ascii").or_else(|| attr(&tag.body, "hAnsi"));
            }
            "caps" => style.all_caps = Some(on_value(attr(&tag.body, "val").as_deref())),
            "smallCaps" => style.small_caps = Some(on_value(attr(&tag.body, "val").as_deref())),
            _ => {}
        }
        pos = tag.end;
    }
    style
}

fn paragraph_alignment(inner: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.local == "jc" {
            return attr(&tag.body, "val");
        }
        pos = tag.end;
    }
    None
}

pub(crate) fn parse_border_set(inner: &str, theme: &ThemeColors) -> BorderSet {
    let mut borders = BorderSet::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        let border = parse_border(&tag.body, theme);
        match tag.local {
            "top" => borders.top = Some(border),
            "left" | "start" => borders.left = Some(border),
            "bottom" => borders.bottom = Some(border),
            "right" | "end" => borders.right = Some(border),
            "insideH" => borders.inside_h = Some(border),
            "insideV" => borders.inside_v = Some(border),
            _ => {}
        }
        pos = tag.end;
    }
    borders
}

fn parse_border(body: &str, theme: &ThemeColors) -> Border {
    let style = attr(body, "val").unwrap_or_else(|| "single".to_string());
    let size = attr_u32(body, "sz").unwrap_or(4);
    let space = attr_u32(body, "space").unwrap_or(0);
    let color = resolve_color(
        attr(body, "color").as_deref(),
        attr(body, "themeColor").as_deref(),
        attr(body, "themeTint").as_deref(),
        attr(body, "themeShade").as_deref(),
        theme,
    )
    .unwrap_or_else(|| "000000".to_string());
    Border {
        style,
        size,
        color,
        space,
    }
}

pub(crate) fn parse_shading(body: &str, theme: &ThemeColors) -> Option<Shading> {
    let pattern = attr(body, "val");
    let fill_direct = attr(body, "fill");
    let theme_fill = attr(body, "themeFill");
    let fill = if theme_fill.is_some() {
        resolve_color(
            fill_direct.as_deref(),
            theme_fill.as_deref(),
            attr(body, "themeFillTint").as_deref(),
            attr(body, "themeFillShade").as_deref(),
            theme,
        )
    } else {
        match fill_direct.as_deref().map(str::trim) {
            None | Some("") | Some("auto") | Some("AUTO") => None,
            Some(_) => resolve_color(fill_direct.as_deref(), None, None, None, theme),
        }
    };
    let color = resolve_color(
        attr(body, "color").as_deref(),
        attr(body, "themeColor").as_deref(),
        attr(body, "themeTint").as_deref(),
        attr(body, "themeShade").as_deref(),
        theme,
    );
    if pattern.is_none() && fill.is_none() && color.is_none() {
        None
    } else {
        Some(Shading {
            pattern,
            color,
            fill,
        })
    }
}

pub(crate) fn parse_cell_margins(inner: &str) -> CellMargins {
    let mut margins = CellMargins::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if let Some(value) = attr_u32(&tag.body, "w") {
            let kind = WidthKind::parse(&attr(&tag.body, "type").unwrap_or_default());
            let margin = Some(CellMargin { kind, value });
            match tag.local {
                "top" => margins.top = margin,
                "left" | "start" => margins.left = margin,
                "bottom" => margins.bottom = margin,
                "right" | "end" => margins.right = margin,
                _ => {}
            }
        }
        pos = tag.end;
    }
    margins
}

pub(crate) fn parse_width(body: &str) -> Option<TableWidth> {
    let value = attr_u32(body, "w")?;
    let kind = WidthKind::parse(&attr(body, "type").unwrap_or_default());
    Some(TableWidth::new(kind, value))
}
