//! HTML serialization of resolved table layouts.

use crate::storage_core::escape_html;

use super::layout::CellFormat;
use super::model::{Border, CellMargins, DocxTableCell, Shading, TableWidth, WidthKind};

pub(crate) use super::html_table::{table_open_tag, TableOpenSpec};

pub(crate) fn row_open_tag(row: &super::model::DocxTableRow) -> String {
    let mut open = String::from("<tr");
    if row.header {
        open.push_str(r#" data-tbl-header="1""#);
    }
    if let Some(height) = row.height {
        open.push_str(&format!(r#" data-height="{}""#, height));
        if let Some(rule) = &row.height_rule {
            open.push_str(&format!(r#" data-height-rule="{}""#, escape_html(rule)));
        }
        if height > 0 {
            open.push_str(&format!(
                r#" style="height:{}px""#,
                num(height as f32 / 15.0)
            ));
        }
    }
    if row.cant_split {
        open.push_str(r#" data-cant-split="1""#);
    }
    if row.grid_before > 0 {
        open.push_str(&format!(r#" data-grid-before="{}""#, row.grid_before));
    }
    if row.grid_after > 0 {
        open.push_str(&format!(r#" data-grid-after="{}""#, row.grid_after));
    }
    open.push('>');
    open
}

pub(crate) struct CellTagSpec<'a> {
    pub(crate) cell: &'a DocxTableCell,
    pub(crate) is_header_row: bool,
    pub(crate) start_col: usize,
    pub(crate) span: usize,
    pub(crate) rowspan: usize,
    pub(crate) format: &'a CellFormat,
    pub(crate) sides: [Option<Border>; 4],
    pub(crate) table_margins: &'a CellMargins,
    pub(crate) grid: &'a [u32],
    pub(crate) layout: Option<&'a str>,
}

pub(crate) fn cell_open_tag(spec: CellTagSpec<'_>) -> String {
    let cell = spec.cell;
    let format = spec.format;
    let tag_name = if spec.is_header_row { "th" } else { "td" };
    let mut classes: Vec<&str> = Vec::new();
    if format
        .shading
        .as_ref()
        .and_then(Shading::visible_fill)
        .is_some()
    {
        classes.push("docs-cell-shade");
    }
    if let Some(align) = &format.vertical_align {
        match align.to_ascii_lowercase().as_str() {
            "middle" | "center" => classes.push("docs-cell-valign-middle"),
            "bottom" => classes.push("docs-cell-valign-bottom"),
            "top" => classes.push("docs-cell-valign-top"),
            _ => {}
        }
    }
    let mut open = format!("<{}", tag_name);
    if !classes.is_empty() {
        open.push_str(&format!(r#" class="{}""#, classes.join(" ")));
    }
    if spec.span > 1 {
        open.push_str(&format!(r#" colspan="{}""#, spec.span));
    }
    if spec.rowspan > 1 {
        open.push_str(&format!(r#" rowspan="{}""#, spec.rowspan));
    }
    if spec.is_header_row {
        open.push_str(if spec.span > 1 {
            r#" scope="colgroup""#
        } else {
            r#" scope="col""#
        });
    }
    let grid_width: u32 = spec
        .grid
        .iter()
        .skip(spec.start_col)
        .take(spec.span)
        .copied()
        .sum();
    if let Some(width) = cell.width {
        open.push_str(&format!(
            r#" data-width="{}" data-width-type="{}""#,
            width.value,
            width.kind.as_str()
        ));
    } else if grid_width > 0 {
        open.push_str(&format!(
            r#" data-width="{}" data-width-type="dxa""#,
            grid_width
        ));
    }
    open.push_str(&format!(
        r#" data-grid-col="{}" data-grid-span="{}""#,
        spec.start_col, spec.span
    ));
    if cell.v_merge == Some(super::model::VerticalMerge::Restart) {
        open.push_str(r#" data-vmerge="restart""#);
    }
    if spec.rowspan > 1 {
        open.push_str(&format!(
            r#" data-rowspan="{}" data-vmerge-continue="{}""#,
            spec.rowspan,
            spec.rowspan.saturating_sub(1)
        ));
    }
    if spec.is_header_row {
        open.push_str(r#" data-tbl-header="1""#);
    }
    if format.rtl {
        open.push_str(r#" dir="rtl""#);
    }
    let direct = direct_cell_properties(cell);
    if direct.is_empty() {
        open.push_str(r#" data-docx-inherited="1""#);
    } else {
        open.push_str(&format!(r#" data-docx-direct="{}""#, direct.join(" ")));
    }

    let mut style = String::new();
    if format.rtl {
        style.push_str("direction:rtl;");
    }
    let fixed_layout = spec
        .layout
        .map(|value| value.eq_ignore_ascii_case("fixed"))
        .unwrap_or(false);
    if let Some(width) = cell.width {
        let css = width_css(width);
        if !css.is_empty() && css != "auto" {
            style.push_str(&format!("width:{};", css));
        } else if width.kind == WidthKind::Auto && fixed_layout && grid_width > 0 {
            style.push_str(&format!("width:{}px;", num(grid_width as f32 / 15.0)));
        }
    } else if fixed_layout && grid_width > 0 {
        style.push_str(&format!("width:{}px;", num(grid_width as f32 / 15.0)));
    }
    let side_names = ["top", "right", "bottom", "left"];
    for (index, side_name) in side_names.iter().enumerate() {
        match &spec.sides[index] {
            Some(border) if border.is_visible() => style.push_str(&format!(
                "border-{}:{}px {} {};",
                side_name,
                num(border.css_width_px()),
                border.css_style(),
                border.css_color()
            )),
            _ => style.push_str(&format!("border-{}:none;", side_name)),
        }
    }
    if let Some(shading) = &format.shading {
        if let Some(fill) = shading.visible_fill() {
            if let Some(hex) = super::html_style::hex_color_str(fill) {
                style.push_str(&format!("background-color:#{hex};"));
            }
        }
    }
    let margin_sides = ["top", "right", "bottom", "left"];
    for side in margin_sides {
        let margin = match side {
            "top" => format
                .margins
                .top
                .as_ref()
                .or(spec.table_margins.top.as_ref()),
            "right" => format
                .margins
                .right
                .as_ref()
                .or(spec.table_margins.right.as_ref()),
            "bottom" => format
                .margins
                .bottom
                .as_ref()
                .or(spec.table_margins.bottom.as_ref()),
            "left" => format
                .margins
                .left
                .as_ref()
                .or(spec.table_margins.left.as_ref()),
            _ => None,
        };
        if let Some(margin) = margin {
            match margin.kind {
                WidthKind::Dxa => {
                    style.push_str(&format!(
                        "padding-{}:{}px;",
                        side,
                        num(margin.value as f32 / 15.0)
                    ));
                    open.push_str(&format!(
                        r#" data-margin-{}="{}""#,
                        side, margin.value
                    ));
                }
                WidthKind::Pct => {
                    style.push_str(&format!(
                        "padding-{}:{}%;",
                        side,
                        num(margin.value as f32 / 50.0)
                    ));
                    open.push_str(&format!(
                        r#" data-margin-{}="{}""#,
                        side, margin.value
                    ));
                }
                WidthKind::Nil => {
                    style.push_str(&format!("padding-{}:0px;", side));
                    open.push_str(&format!(r#" data-margin-{}="0""#, side));
                }
                WidthKind::Auto => {}
            }
        }
    }
    if let Some(align) = format.vertical_align.as_deref() {
        let css_align = match align.to_ascii_lowercase().as_str() {
            "center" | "middle" => "middle",
            "bottom" => "bottom",
            _ => "top",
        };
        style.push_str(&format!("vertical-align:{};", css_align));
    }
    let has_text_align = format
        .text_align
        .as_deref()
        .or(format.text.alignment.as_deref())
        .is_some();
    if let Some(align) = format
        .text_align
        .as_deref()
        .or(format.text.alignment.as_deref())
    {
        let css_align = match align.to_ascii_lowercase().as_str() {
            "both" | "justify" => "justify",
            "center" => "center",
            "right" | "end" => "right",
            "left" | "start" => "left",
            _ => "",
        };
        if !css_align.is_empty() {
            style.push_str(&format!("text-align:{};", css_align));
        }
    }
    push_text_style(&mut style, &format.text);
    if spec.is_header_row {
        if format.text.bold.is_none() {
            style.push_str("font-weight:normal;");
        }
        if !has_text_align {
            style.push_str("text-align:left;");
        }
    }
    if let Some(direction) = format.text_direction.as_deref() {
        match direction.to_ascii_lowercase().as_str() {
            "tbrl" | "tbrlv" | "btlr" => style.push_str("writing-mode:vertical-rl;"),
            "tblr" | "tblrv" => style.push_str("writing-mode:vertical-lr;"),
            _ => {}
        }
    }
    if format.no_wrap {
        style.push_str("white-space:nowrap;");
    }
    if !style.is_empty() {
        open.push_str(&format!(r#" style="{}""#, escape_html(&style)));
    }
    open.push('>');
    open
}

pub(crate) fn grid_gap_cell(gap: &str, grid_col: usize) -> String {
    format!(
        r#"<td class="docs-cell-grid-gap" data-grid-gap="{}" data-grid-col="{}" aria-hidden="true" style="border-top:none;border-right:none;border-bottom:none;border-left:none;padding-top:0;padding-right:0;padding-bottom:0;padding-left:0;"></td>"#,
        escape_html(gap),
        grid_col
    )
}

fn direct_cell_properties(cell: &DocxTableCell) -> Vec<&'static str> {
    let mut direct = Vec::new();
    if cell.width.is_some() {
        direct.push("width");
    }
    if cell.shading.is_some() {
        direct.push("shading");
    }
    if !cell.borders.is_empty() {
        direct.push("borders");
    }
    if !cell.margins.is_empty() {
        direct.push("margins");
    }
    if cell.vertical_align.is_some() {
        direct.push("verticalAlign");
    }
    if cell.text_direction.is_some() {
        direct.push("textDirection");
    }
    if cell.no_wrap || cell.no_wrap_specified {
        direct.push("noWrap");
    }
    if cell.text_align.is_some() {
        direct.push("textAlign");
    }
    if cell.rtl {
        direct.push("rtl");
    }
    direct
}

fn push_text_style(style: &mut String, text: &super::style::TextStyle) {
    super::html_style::push_text_style(style, text);
}

fn width_css(width: TableWidth) -> String {
    super::html_style::width_css(width)
}

fn num(value: f32) -> String {
    super::html_style::num(value)
}
