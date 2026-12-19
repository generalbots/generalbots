//! Table-level HTML opening tag serialization.

use crate::storage_core::escape_html;

use super::html_style::{hex_color_str, num, width_css};
use super::model::{CellMargin, DocxTable, Shading, TableWidth, WidthKind};

pub(crate) struct TableOpenSpec<'a> {
    pub(crate) table: &'a DocxTable,
    pub(crate) width: Option<TableWidth>,
    pub(crate) justification: Option<&'a str>,
    pub(crate) indent: Option<&'a CellMargin>,
    pub(crate) cell_spacing: Option<&'a CellMargin>,
    pub(crate) layout: Option<&'a str>,
    pub(crate) grid: &'a [u32],
    pub(crate) col_count: usize,
    pub(crate) header_rows: usize,
    pub(crate) repeat_header: bool,
    pub(crate) style_id: Option<&'a str>,
    pub(crate) any_visible_border: bool,
    pub(crate) shading: Option<&'a Shading>,
    pub(crate) unsupported: &'a [String],
}

fn direct_table_properties(table: &DocxTable) -> Vec<&'static str> {
    let mut direct = Vec::new();
    if table.style_id.is_some() {
        direct.push("style");
    }
    if table.width.is_some() {
        direct.push("width");
    }
    if table.justification.is_some() {
        direct.push("justification");
    }
    if table.indent.is_some() {
        direct.push("indent");
    }
    if table.cell_spacing.is_some() {
        direct.push("cellSpacing");
    }
    if table.layout.is_some() {
        direct.push("layout");
    }
    if table.shading.is_some() {
        direct.push("shading");
    }
    if !table.borders.is_empty() {
        direct.push("borders");
    }
    if !table.cell_margins.is_empty() {
        direct.push("cellMargins");
    }
    if table.bidi_visual {
        direct.push("bidi");
    }
    direct
}

pub(crate) fn table_open_tag(spec: TableOpenSpec<'_>) -> String {
    let mut classes = String::from("docs-table");
    if !spec.any_visible_border {
        classes.push_str(" docs-tbl-noborders");
    }
    let mut style = String::new();
    if let Some(spacing) = spec.cell_spacing {
        if spacing.kind == WidthKind::Dxa && spacing.value > 0 {
            style.push_str("border-collapse:separate;");
            style.push_str(&format!(
                "border-spacing:{}px;",
                num(spacing.value as f32 / 15.0)
            ));
        } else {
            style.push_str("border-collapse:collapse;");
        }
    } else {
        style.push_str("border-collapse:collapse;");
    }
    match spec.width {
        Some(width) => style.push_str(&format!("width:{};", width_css(width))),
        None => style.push_str("width:auto;"),
    }
    if spec
        .layout
        .map(|value| value.eq_ignore_ascii_case("fixed"))
        .unwrap_or(false)
    {
        style.push_str("table-layout:fixed;");
    }
    if let Some(justification) = spec.justification {
        match justification.to_ascii_lowercase().as_str() {
            "center" => style.push_str("margin-left:auto;margin-right:auto;"),
            "right" | "end" => style.push_str("margin-left:auto;margin-right:0;"),
            "left" | "start" => {}
            _ => {}
        }
    }
    if let Some(indent) = spec.indent {
        match indent.kind {
            WidthKind::Dxa => style.push_str(&format!(
                "margin-left:{}px;",
                num(indent.value as f32 / 15.0)
            )),
            WidthKind::Pct => style.push_str(&format!(
                "margin-left:{}%;",
                num(indent.value as f32 / 50.0)
            )),
            _ => {}
        }
    }
    if spec.table.bidi_visual {
        style.push_str("direction:rtl;");
    }
    if let Some(shading) = spec.shading {
        if let Some(fill) = shading.visible_fill() {
            if let Some(hex) = hex_color_str(fill) {
                style.push_str(&format!("background-color:#{hex};"));
            }
        }
    }
    let grid_text = spec
        .grid
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let mut open = format!(
        r#"<table class="{}" style="{}" data-table-style="{}" data-width-type="{}" data-width="{}" data-layout="{}" data-grid="{}" data-grid-cols="{}" data-tbl-header-rows="{}" data-tbl-look="{:04X}""#,
        escape_html(&classes),
        escape_html(&style),
        escape_html(spec.style_id.unwrap_or("")),
        escape_html(
            spec.width
                .map(|width| width.kind.as_str())
                .unwrap_or("auto")
        ),
        spec.width.map(|width| width.value).unwrap_or(0),
        escape_html(spec.layout.unwrap_or("auto")),
        escape_html(&grid_text),
        spec.col_count,
        spec.header_rows,
        spec.table.look.bits,
    );
    if spec.repeat_header {
        open.push_str(r#" data-docs-tbl-repeat="1""#);
    }
    if spec.table.look.first_row {
        open.push_str(r#" data-tbl-look-first-row="1""#);
    }
    if spec.table.look.last_row {
        open.push_str(r#" data-tbl-look-last-row="1""#);
    }
    if spec.table.look.first_column {
        open.push_str(r#" data-tbl-look-first-column="1""#);
    }
    if spec.table.look.last_column {
        open.push_str(r#" data-tbl-look-last-column="1""#);
    }
    if spec.table.look.no_h_band {
        open.push_str(r#" data-tbl-look-no-h-band="1""#);
    }
    if spec.table.look.no_v_band {
        open.push_str(r#" data-tbl-look-no-v-band="1""#);
    }
    if spec.table.bidi_visual {
        open.push_str(r#" dir="rtl""#);
    }
    if let Some(caption) = &spec.table.caption {
        open.push_str(&format!(r#" aria-label="{}""#, escape_html(caption)));
    }
    if let Some(description) = &spec.table.description {
        open.push_str(&format!(
            r#" data-table-description="{}" aria-description="{}" title="{}""#,
            escape_html(description),
            escape_html(description),
            escape_html(description)
        ));
    }
    if let Some(style_id) = spec.style_id {
        if !style_id.is_empty() {
            open.push_str(&format!(
                r#" data-docx-table-style="{}" data-docx-tbl-style="{}""#,
                escape_html(style_id),
                escape_html(style_id)
            ));
        }
    }
    if !spec.unsupported.is_empty() {
        open.push_str(&format!(
            r#" data-docx-compat="{}""#,
            escape_html(&spec.unsupported.join(","))
        ));
    }
    let direct = direct_table_properties(spec.table);
    if direct.is_empty() {
        open.push_str(r#" data-docx-inherited="1""#);
    } else {
        open.push_str(&format!(r#" data-docx-direct="{}""#, direct.join(" ")));
    }
    if let Some(justification) = spec.justification {
        open.push_str(&format!(
            r#" data-justification="{}""#,
            escape_html(justification)
        ));
    }
    if let Some(indent) = spec.indent {
        open.push_str(&format!(
            r#" data-indent="{}" data-indent-type="{}""#,
            indent.value,
            indent.kind.as_str()
        ));
    }
    if let Some(spacing) = spec.cell_spacing {
        open.push_str(&format!(
            r#" data-cell-spacing="{}" data-cell-spacing-type="{}""#,
            spacing.value,
            spacing.kind.as_str()
        ));
    }
    open.push('>');
    if let Some(caption) = &spec.table.caption {
        open.push_str("<caption>");
        open.push_str(&escape_html(caption));
        open.push_str("</caption>");
    }
    if spec.grid.iter().any(|twips| *twips > 0) {
        open.push_str("<colgroup>");
        for twips in spec.grid {
            if *twips > 0 {
                let px = *twips as f32 / 15.0;
                open.push_str(&format!(
                    r#"<col data-twips="{}" data-width="{}" style="width:{}px" />"#,
                    twips,
                    twips,
                    num(px)
                ));
            } else {
                open.push_str("<col />");
            }
        }
        open.push_str("</colgroup>");
    }
    open
}
