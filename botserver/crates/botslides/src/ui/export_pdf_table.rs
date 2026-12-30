//! Native table painting for the offline PDF exporter.

use crate::types::{PresentationTheme, SlideElement};

use super::draw::{draw_text_box, paint_path, TextBox};
use super::{begin_rotation, parse_pdf_color, pdf_number};

fn effective_sizes(provided: &[f64], count: usize, total: f64) -> Vec<f32> {
    let count = count.max(1);
    let total = if total.is_finite() && total > 0.0 {
        total as f32
    } else {
        count as f32 * 40.0
    };
    let mut values: Vec<f32> = (0..count)
        .map(|index| {
            provided
                .get(index)
                .copied()
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| value as f32)
                .unwrap_or(0.0)
        })
        .collect();
    let positive_sum: f32 = values.iter().filter(|value| **value > 0.0).sum();
    let positive_count = values.iter().filter(|value| **value > 0.0).count();
    let fallback = if positive_count > 0 {
        positive_sum / positive_count as f32
    } else {
        total / count as f32
    };
    for value in &mut values {
        if *value <= 0.0 {
            *value = fallback;
        }
    }
    let sum: f32 = values.iter().sum();
    if sum > 0.0 && sum.is_finite() {
        for value in &mut values {
            *value = *value * total / sum;
        }
    }
    values
}

pub(super) fn draw_table_commands(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
    theme: &PresentationTheme,
) {
    let Some(data) = element.content.table_data.as_ref() else {
        return;
    };
    let rows = data.rows.max(data.cells.len()).max(1);
    let cols = data
        .cols
        .max(data.cells.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);
    let widths = effective_sizes(&data.col_widths, cols, element.width);
    let heights = effective_sizes(&data.row_heights, rows, element.height);
    let mut x_edges = Vec::with_capacity(cols + 1);
    x_edges.push(element.x as f32);
    for width in &widths {
        let next = x_edges.last().copied().unwrap_or(element.x as f32) + *width;
        x_edges.push(next);
    }
    let mut y_edges = Vec::with_capacity(rows + 1);
    y_edges.push(element.y as f32);
    for height in &heights {
        let next = y_edges.last().copied().unwrap_or(element.y as f32) + *height;
        y_edges.push(next);
    }
    let rotated = begin_rotation(out, element, page_height);
    let mut covered = vec![vec![false; cols]; rows];
    for row in 0..rows {
        for col in 0..cols {
            if covered[row][col] {
                continue;
            }
            let cell = data.cells.get(row).and_then(|line| line.get(col));
            let colspan = cell
                .map(|value| value.colspan.max(1))
                .unwrap_or(1)
                .min(cols - col);
            let rowspan = cell
                .map(|value| value.rowspan.max(1))
                .unwrap_or(1)
                .min(rows - row);
            for covered_row in covered.iter_mut().skip(row).take(rowspan) {
                for slot in covered_row.iter_mut().skip(col).take(colspan) {
                    *slot = true;
                }
            }
            let cell_x = x_edges[col];
            let cell_y = y_edges[row];
            let cell_w = x_edges[col + colspan] - cell_x;
            let cell_h = y_edges[row + rowspan] - cell_y;
            let cell_style = cell.and_then(|value| value.style.as_ref());
            let fill = cell_style
                .and_then(|style| style.fill.as_deref())
                .and_then(parse_pdf_color)
                .or_else(|| {
                    if row == 0 {
                        parse_pdf_color(&theme.colors.primary)
                    } else {
                        Some((1.0, 1.0, 1.0))
                    }
                });
            let stroke = cell_style
                .and_then(|style| style.stroke.as_deref())
                .and_then(parse_pdf_color)
                .unwrap_or((0.851, 0.851, 0.851));
            let stroke_width = cell_style
                .and_then(|style| style.stroke_width)
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| value.clamp(0.5, 12.0) as f32)
                .unwrap_or(0.75);
            let bottom = page_height - (cell_y + cell_h);
            let path = format!(
                "{} {} {} {} re ",
                pdf_number(cell_x),
                pdf_number(bottom),
                pdf_number(cell_w),
                pdf_number(cell_h)
            );
            paint_path(out, &path, fill, Some(stroke), stroke_width);
            let text = cell.map(|value| value.content.as_str()).unwrap_or("");
            if !text.trim().is_empty() {
                let default_color = if row == 0 {
                    (1.0, 1.0, 1.0)
                } else {
                    parse_pdf_color(&theme.colors.text).unwrap_or((0.0, 0.0, 0.0))
                };
                let color = cell_style
                    .and_then(|style| style.color.as_deref())
                    .and_then(parse_pdf_color)
                    .unwrap_or(default_color);
                let boxed = TextBox {
                    text,
                    x: cell_x,
                    y: cell_y,
                    width: cell_w,
                    height: cell_h,
                    font_size: cell_style
                        .and_then(|style| style.font_size)
                        .or(element.style.font_size)
                        .unwrap_or(12.0) as f32,
                    color,
                    bold: row == 0
                        || cell_style
                            .and_then(|style| style.font_weight.as_deref())
                            .is_some_and(|weight| weight.eq_ignore_ascii_case("bold")),
                    align: cell_style
                        .and_then(|style| style.text_align.as_deref())
                        .or(element.style.text_align.as_deref())
                        .unwrap_or("left"),
                    valign: "middle",
                    padding: 4.0,
                };
                draw_text_box(out, &boxed, page_height);
            }
        }
    }
    if rotated {
        out.push_str("Q\n");
    }
}
