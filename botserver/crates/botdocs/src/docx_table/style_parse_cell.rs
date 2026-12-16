//! Cell, text and border property helpers for table styles.

use crate::math_omml_scan::next_tag;

use super::model::{Border, BorderSet, CellMargin, CellMargins, Shading, TableWidth, WidthKind};
use super::style::{CellStyleProps, TextStyle, ThemeColors};
use super::style_color::resolve_color;
use super::xml::{attr, attr_u32, element_inner, on_value};

pub(crate) fn parse_cell_props(inner: &str, theme: &ThemeColors) -> CellStyleProps {
    let mut props = CellStyleProps::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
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

pub(crate) fn parse_text_style(inner: &str, theme: &ThemeColors) -> TextStyle {
    let mut style = TextStyle::default();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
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

pub(crate) fn paragraph_alignment(inner: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.closing {
            pos = tag.end;
            continue;
        }
        if tag.local == "pPrChange" {
            if let Some((_, after)) = element_inner(inner, &tag) {
                pos = after;
                continue;
            }
        }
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
        if tag.closing {
            pos = tag.end;
            continue;
        }
        match tag.local {
            "top" => borders.top = Some(parse_border(&tag.body, theme)),
            "left" | "start" => borders.left = Some(parse_border(&tag.body, theme)),
            "bottom" => borders.bottom = Some(parse_border(&tag.body, theme)),
            "right" | "end" => borders.right = Some(parse_border(&tag.body, theme)),
            "insideH" => borders.inside_h = Some(parse_border(&tag.body, theme)),
            "insideV" => borders.inside_v = Some(parse_border(&tag.body, theme)),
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
    let pattern = attr(body, "val")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let fill_direct = attr(body, "fill");
    let direct_fill = fill_direct
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"));
    let theme_fill = attr(body, "themeFill");
    let fill = if theme_fill.is_some() {
        resolve_color(
            direct_fill,
            theme_fill.as_deref(),
            attr(body, "themeFillTint").as_deref(),
            attr(body, "themeFillShade").as_deref(),
            theme,
        )
    } else {
        direct_fill.and_then(|value| resolve_color(Some(value), None, None, None, theme))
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
        if !tag.closing
            && matches!(
                tag.local,
                "top" | "left" | "start" | "bottom" | "right" | "end"
            )
        {
            let kind = width_kind(&tag.body);
            let value = match attr_u32(&tag.body, "w") {
                Some(value) => Some(value),
                None if kind == WidthKind::Nil => Some(0),
                None => None,
            };
            if let Some(value) = value {
                let margin = Some(CellMargin { kind, value });
                match tag.local {
                    "top" => margins.top = margin,
                    "left" | "start" => margins.left = margin,
                    "bottom" => margins.bottom = margin,
                    "right" | "end" => margins.right = margin,
                    _ => {}
                }
            }
        }
        pos = tag.end;
    }
    margins
}

pub(crate) fn width_kind(body: &str) -> WidthKind {
    match attr(body, "type") {
        Some(value) if !value.trim().is_empty() => WidthKind::parse(&value),
        _ => WidthKind::Dxa,
    }
}

pub(crate) fn parse_width(body: &str) -> Option<TableWidth> {
    let kind = width_kind(body);
    match attr_u32(body, "w") {
        Some(value) => Some(TableWidth::new(kind, value)),
        None if kind == WidthKind::Nil => Some(TableWidth::new(kind, 0)),
        None => None,
    }
}
