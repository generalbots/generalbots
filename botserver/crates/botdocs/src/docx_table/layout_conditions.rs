//! Conditional table-style resolution (headers, banding and corners).

use std::collections::HashMap;

use super::model::{BorderSet, CellMargins, DocxTableCell, Shading, TableLook};
use super::style::{CellStyleProps, StyleConditional, TextStyle};

#[derive(Clone, Default)]
pub(crate) struct CellFormat {
    pub(crate) borders: BorderSet,
    pub(crate) shading: Option<Shading>,
    pub(crate) margins: CellMargins,
    pub(crate) vertical_align: Option<String>,
    pub(crate) text_direction: Option<String>,
    pub(crate) no_wrap: bool,
    pub(crate) text: TextStyle,
    pub(crate) text_align: Option<String>,
    pub(crate) rtl: bool,
}

pub(crate) struct ConditionalContext<'a> {
    pub(crate) conditionals: &'a HashMap<String, StyleConditional>,
    pub(crate) look: &'a TableLook,
    pub(crate) row_count: usize,
    pub(crate) col_count: usize,
    pub(crate) row_band_size: usize,
    pub(crate) col_band_size: usize,
}

pub(crate) fn apply_conditionals(
    format: &mut CellFormat,
    context: &ConditionalContext<'_>,
    row: usize,
    col: usize,
    rowspan: usize,
    colspan: usize,
) {
    let conditionals = context.conditionals;
    let look = context.look;
    let row_count = context.row_count;
    let col_count = context.col_count;
    let row_band_size = context.row_band_size;
    let col_band_size = context.col_band_size;
    apply_conditional_key(format, conditionals, "wholeTable");
    if !look.no_v_band {
        let start = usize::from(look.first_column);
        let end = col_count.saturating_sub(usize::from(look.last_column));
        if col >= start && col < end {
            let band = (col - start) / col_band_size;
            let key = if band % 2 == 0 {
                "band1Vert"
            } else {
                "band2Vert"
            };
            apply_conditional_key(format, conditionals, key);
        }
    }
    if !look.no_h_band {
        let start = usize::from(look.first_row);
        let end = row_count.saturating_sub(usize::from(look.last_row));
        if row >= start && row < end {
            let band = (row - start) / row_band_size;
            let key = if band % 2 == 0 {
                "band1Horz"
            } else {
                "band2Horz"
            };
            apply_conditional_key(format, conditionals, key);
        }
    }
    if look.first_column && col == 0 {
        apply_conditional_key(format, conditionals, "firstCol");
    }
    if look.last_column && col + colspan >= col_count {
        apply_conditional_key(format, conditionals, "lastCol");
    }
    if look.first_row && row == 0 {
        apply_conditional_key(format, conditionals, "firstRow");
    }
    if look.last_row && row + rowspan >= row_count {
        apply_conditional_key(format, conditionals, "lastRow");
    }
    if look.first_row && look.first_column && row == 0 && col == 0 {
        apply_conditional_key(format, conditionals, "nwCell");
    }
    if look.first_row && look.last_column && row == 0 && col + colspan >= col_count {
        apply_conditional_key(format, conditionals, "neCell");
    }
    if look.last_row && look.first_column && row + rowspan >= row_count && col == 0 {
        apply_conditional_key(format, conditionals, "swCell");
    }
    if look.last_row
        && look.last_column
        && row + rowspan >= row_count
        && col + colspan >= col_count
    {
        apply_conditional_key(format, conditionals, "seCell");
    }
}

fn apply_conditional_key(
    format: &mut CellFormat,
    conditionals: &HashMap<String, StyleConditional>,
    key: &str,
) {
    let Some(conditional) = conditionals.get(key) else {
        return;
    };
    if !conditional.table.borders.is_empty() {
        format.borders = format.borders.overlay(&conditional.table.borders);
    }
    if let Some(shading) = &conditional.table.shading {
        format.shading = Some(shading.clone());
    }
    if !conditional.table.cell_margins.is_empty() {
        format.margins = format.margins.overlay(&conditional.table.cell_margins);
    }
    apply_cell_props(format, &conditional.cell);
    merge_text(&mut format.text, &conditional.text);
}

fn apply_cell_props(format: &mut CellFormat, props: &CellStyleProps) {
    if !props.borders.is_empty() {
        format.borders = format.borders.overlay(&props.borders);
    }
    if props.shading.is_some() {
        format.shading = props.shading.clone();
    }
    if !props.margins.is_empty() {
        format.margins = format.margins.overlay(&props.margins);
    }
    if props.vertical_align.is_some() {
        format.vertical_align = props.vertical_align.clone();
    }
    if props.text_direction.is_some() {
        format.text_direction = props.text_direction.clone();
    }
    if let Some(no_wrap) = props.no_wrap {
        format.no_wrap = no_wrap;
    }
}

pub(crate) fn apply_direct_cell(format: &mut CellFormat, cell: &DocxTableCell) {
    let no_wrap = if cell.no_wrap_specified || cell.no_wrap {
        Some(cell.no_wrap)
    } else {
        None
    };
    apply_cell_props(
        format,
        &CellStyleProps {
            borders: cell.borders.clone(),
            shading: cell.shading.clone(),
            margins: cell.margins.clone(),
            vertical_align: cell.vertical_align.clone(),
            text_direction: cell.text_direction.clone(),
            no_wrap,
        },
    );
    if cell.text_align.is_some() {
        format.text_align = cell.text_align.clone();
    }
    if cell.rtl {
        format.rtl = true;
    }
}

fn merge_text(base: &mut TextStyle, over: &TextStyle) {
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
