//! `word/styles.xml` table styles, conditional formatting and theme colours.

use std::collections::{HashMap, HashSet};

use crate::math_omml_scan::next_tag;

use super::model::{BorderSet, CellMargin, CellMargins, Shading, TableWidth};
use super::style_color::{apply_tint_shade, parse_theme_colors};
use super::style_parse::parse_table_style;
use super::xml::element_inner;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeColors {
    pub colors: HashMap<String, String>,
}

impl ThemeColors {
    pub fn parse(xml: &str) -> Self {
        Self {
            colors: parse_theme_colors(xml),
        }
    }

    pub fn resolve(
        &self,
        theme_color: &str,
        tint: Option<&str>,
        shade: Option<&str>,
    ) -> Option<String> {
        let key = theme_color.trim();
        let base = self.colors.get(key).or_else(|| {
            self.colors
                .iter()
                .find(|entry| entry.0.eq_ignore_ascii_case(key))
                .map(|entry| entry.1)
        })?;
        Some(apply_tint_shade(base, tint, shade))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub color: Option<String>,
    pub font_size_half_points: Option<u32>,
    pub font_family: Option<String>,
    pub all_caps: Option<bool>,
    pub small_caps: Option<bool>,
    pub alignment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyleProps {
    pub width: Option<TableWidth>,
    pub justification: Option<String>,
    pub indent: Option<CellMargin>,
    pub cell_spacing: Option<CellMargin>,
    pub layout: Option<String>,
    pub borders: BorderSet,
    pub cell_margins: CellMargins,
    pub row_band_size: Option<usize>,
    pub col_band_size: Option<usize>,
    pub shading: Option<Shading>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellStyleProps {
    pub borders: BorderSet,
    pub shading: Option<Shading>,
    pub margins: CellMargins,
    pub vertical_align: Option<String>,
    pub text_direction: Option<String>,
    pub no_wrap: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleConditional {
    pub table: TableStyleProps,
    pub cell: CellStyleProps,
    pub text: TextStyle,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyleDef {
    pub id: String,
    pub name: String,
    pub based_on: Option<String>,
    pub default: bool,
    pub table: TableStyleProps,
    pub cell: CellStyleProps,
    pub text: TextStyle,
    pub conditionals: HashMap<String, StyleConditional>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedTableStyle {
    pub id: String,
    pub table: TableStyleProps,
    pub cell: CellStyleProps,
    pub text: TextStyle,
    pub conditionals: HashMap<String, StyleConditional>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleSheet {
    pub theme: ThemeColors,
    pub styles: HashMap<String, TableStyleDef>,
    pub default_table_style: Option<String>,
}

impl StyleSheet {
    pub fn parse(styles_xml: Option<&str>, theme_xml: Option<&str>) -> Self {
        let theme = theme_xml.map(ThemeColors::parse).unwrap_or_default();
        let mut styles = HashMap::new();
        let mut default_table_style = None;
        if let Some(xml_text) = styles_xml {
            let mut pos = 0usize;
            while let Some(tag) = next_tag(xml_text, pos) {
                if tag.local == "style" && tag.opening {
                    if let Some((inner, after)) = element_inner(xml_text, &tag) {
                        if let Some(def) = parse_table_style(&tag.body, inner, &theme) {
                            if def.default {
                                default_table_style = Some(def.id.clone());
                            }
                            styles.insert(def.id.clone(), def);
                        }
                        pos = after;
                        continue;
                    }
                }
                pos = tag.end;
            }
        }
        Self {
            theme,
            styles,
            default_table_style,
        }
    }

    pub fn resolve(&self, id: &str) -> Option<ResolvedTableStyle> {
        let mut seen = HashSet::new();
        let mut out = ResolvedTableStyle {
            id: id.to_string(),
            ..Default::default()
        };
        if self.apply_chain(id, &mut seen, &mut out) {
            Some(out)
        } else {
            None
        }
    }

    fn apply_chain(
        &self,
        id: &str,
        seen: &mut HashSet<String>,
        out: &mut ResolvedTableStyle,
    ) -> bool {
        if !seen.insert(id.to_string()) {
            return false;
        }
        let Some(def) = self.styles.get(id) else {
            return false;
        };
        if let Some(base) = &def.based_on {
            self.apply_chain(base, seen, out);
        }
        out.id = def.id.clone();
        overlay_table(&mut out.table, &def.table);
        overlay_cell(&mut out.cell, &def.cell);
        overlay_text(&mut out.text, &def.text);
        for (kind, conditional) in &def.conditionals {
            let merged = out.conditionals.entry(kind.clone()).or_default();
            overlay_table(&mut merged.table, &conditional.table);
            overlay_cell(&mut merged.cell, &conditional.cell);
            overlay_text(&mut merged.text, &conditional.text);
        }
        true
    }
}

fn overlay_table(base: &mut TableStyleProps, over: &TableStyleProps) {
    if over.width.is_some() {
        base.width = over.width;
    }
    if over.justification.is_some() {
        base.justification = over.justification.clone();
    }
    if over.indent.is_some() {
        base.indent = over.indent.clone();
    }
    if over.cell_spacing.is_some() {
        base.cell_spacing = over.cell_spacing.clone();
    }
    if over.layout.is_some() {
        base.layout = over.layout.clone();
    }
    if !over.borders.is_empty() {
        base.borders = base.borders.overlay(&over.borders);
    }
    if !over.cell_margins.is_empty() {
        base.cell_margins = base.cell_margins.overlay(&over.cell_margins);
    }
    if over.row_band_size.is_some() {
        base.row_band_size = over.row_band_size;
    }
    if over.col_band_size.is_some() {
        base.col_band_size = over.col_band_size;
    }
    if over.shading.is_some() {
        base.shading = over.shading.clone();
    }
}

fn overlay_cell(base: &mut CellStyleProps, over: &CellStyleProps) {
    if !over.borders.is_empty() {
        base.borders = base.borders.overlay(&over.borders);
    }
    if over.shading.is_some() {
        base.shading = over.shading.clone();
    }
    if !over.margins.is_empty() {
        base.margins = base.margins.overlay(&over.margins);
    }
    if over.vertical_align.is_some() {
        base.vertical_align = over.vertical_align.clone();
    }
    if over.text_direction.is_some() {
        base.text_direction = over.text_direction.clone();
    }
    if over.no_wrap.is_some() {
        base.no_wrap = over.no_wrap;
    }
}

fn overlay_text(base: &mut TextStyle, over: &TextStyle) {
    if over.bold.is_some() {
        base.bold = over.bold;
    }
    if over.italic.is_some() {
        base.italic = over.italic;
    }
    if over.underline.is_some() {
        base.underline = over.underline;
    }
    if over.strike.is_some() {
        base.strike = over.strike;
    }
    if over.color.is_some() {
        base.color = over.color.clone();
    }
    if over.font_size_half_points.is_some() {
        base.font_size_half_points = over.font_size_half_points;
    }
    if over.font_family.is_some() {
        base.font_family = over.font_family.clone();
    }
    if over.all_caps.is_some() {
        base.all_caps = over.all_caps;
    }
    if over.small_caps.is_some() {
        base.small_caps = over.small_caps;
    }
    if over.alignment.is_some() {
        base.alignment = over.alignment.clone();
    }
}
