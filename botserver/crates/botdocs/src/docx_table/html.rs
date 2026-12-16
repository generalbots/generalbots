//! HTML serialization of resolved table layouts.

use crate::storage_core::escape_html;

use super::layout::CellFormat;
use super::model::{
    Border, CellMargin, CellMargins, DocxTable, DocxTableCell, Shading, TableWidth, WidthKind,
};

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
    pub(crate) unsupported: &'a [String],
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
        if indent.kind == WidthKind::Dxa {
            style.push_str(&format!("margin-left:{}px;", num(indent.value as f32 / 15.0)));
        }
    }
    if spec.table.bidi_visual {
        style.push_str("direction:rtl;");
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
    if !spec.grid.is_empty() {
        open.push_str("<colgroup>");
        for twips in spec.grid {
            let px = *twips as f32 / 15.0;
            open.push_str(&format!(
                r#"<col data-twips="{}" data-width="{}" style="width:{}px" />"#,
                twips,
                twips,
                num(px)
            ));
        }
        open.push_str("</colgroup>");
    }
    open
}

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
        open.push_str(&format!(
            r#" style="height:{}px""#,
            num(height as f32 / 15.0)
        ));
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
    if let Some(width) = cell.width {
        open.push_str(&format!(
            r#" data-width="{}" data-width-type="{}""#,
            width.value,
            width.kind.as_str()
        ));
    } else {
        let grid_width: u32 = spec
            .grid
            .iter()
            .skip(spec.start_col)
            .take(spec.span)
            .copied()
            .sum();
        if grid_width > 0 {
            open.push_str(&format!(
                r#" data-width="{}" data-width-type="dxa""#,
                grid_width
            ));
        }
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

    let mut style = String::new();
    if format.rtl {
        style.push_str("direction:rtl;");
    }
    if let Some(width) = cell.width {
        let css = width_css(width);
        if !css.is_empty() && css != "auto" {
            style.push_str(&format!("width:{};", css));
        }
    } else if spec
        .layout
        .map(|value| value.eq_ignore_ascii_case("fixed"))
        .unwrap_or(false)
    {
        let grid_width: u32 = spec
            .grid
            .iter()
            .skip(spec.start_col)
            .take(spec.span)
            .copied()
            .sum();
        if grid_width > 0 {
            style.push_str(&format!("width:{}px;", num(grid_width as f32 / 15.0)));
        }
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
            style.push_str(&format!("background-color:#{};", escape_html(fill)));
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
            if margin.kind == WidthKind::Dxa {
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
    if let Some(direction) = format.text_direction.as_deref() {
        match direction.to_ascii_lowercase().as_str() {
            "tbrl" | "tbrlv" | "btlr" => style.push_str("writing-mode:vertical-rl;"),
            "tblr" => style.push_str("writing-mode:vertical-lr;"),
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

fn push_text_style(style: &mut String, text: &super::style::TextStyle) {
    super::html_style::push_text_style(style, text);
}

fn width_css(width: TableWidth) -> String {
    super::html_style::width_css(width)
}

fn num(value: f32) -> String {
    super::html_style::num(value)
}
