//! Native chart painting for the offline PDF exporter.

use crate::types::{PresentationTheme, SlideElement};

use super::chart_series::{
    draw_line_series, draw_pie, draw_value_label, fill_rect, finite_value, format_value,
    is_area_series, is_line_series, series_color, stroke_segment, PieArea, DEFAULT_TEXT, Rgb,
};
use super::draw::{draw_text_box, TextBox};
use super::{begin_rotation, parse_pdf_color, pdf_number};

const GRID_COLOR: Rgb = (0.85, 0.85, 0.85);
const AXIS_COLOR: Rgb = (0.55, 0.55, 0.55);

pub(super) fn draw_chart_commands(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
    theme: &PresentationTheme,
) {
    let Some(data) = element.content.chart_data.as_ref() else {
        return;
    };
    let x = element.x as f32;
    let y = element.y as f32;
    let w = element.width.max(0.0) as f32;
    let h = element.height.max(0.0) as f32;
    let rotated = begin_rotation(out, element, page_height);
    let text_color = parse_pdf_color(element.style.color.as_deref().unwrap_or(""))
        .or_else(|| parse_pdf_color(&theme.colors.text))
        .unwrap_or(DEFAULT_TEXT);
    let mut cursor_y = y + 4.0;
    let title = element.content.text.as_deref().map(str::trim).unwrap_or("");
    if !title.is_empty() {
        let boxed = TextBox {
            text: title,
            x: x + 4.0,
            y: cursor_y,
            width: (w - 8.0).max(10.0),
            height: 18.0,
            font_size: 13.0,
            color: text_color,
            bold: true,
            align: "left",
            valign: "top",
            padding: 0.0,
        };
        draw_text_box(out, &boxed, page_height);
        cursor_y += 20.0;
    }
    if let Some(boundary) = data
        .boundary
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let boxed = TextBox {
            text: boundary,
            x: x + 4.0,
            y: cursor_y,
            width: (w - 8.0).max(10.0),
            height: 18.0,
            font_size: 8.0,
            color: (0.57, 0.25, 0.05),
            bold: false,
            align: "left",
            valign: "top",
            padding: 0.0,
        };
        draw_text_box(out, &boxed, page_height);
        cursor_y += 18.0;
    }
    let legend_height = if data.datasets.is_empty() { 0.0 } else { 16.0 };
    let plot_x = x + 30.0;
    let plot_y = cursor_y + 2.0;
    let plot_w = (x + w - 6.0 - plot_x).max(10.0);
    let plot_h = (y + h - legend_height - 16.0 - plot_y).max(10.0);
    if data.chart_type == "pie" || data.chart_type == "doughnut" {
        draw_pie(
            out,
            data,
            PieArea {
                x: plot_x,
                y: plot_y,
                w: plot_w,
                h: plot_h,
            },
            theme,
            page_height,
        );
    } else {
        let categories = data
            .labels
            .len()
            .max(
                data.datasets
                    .iter()
                    .map(|dataset| dataset.data.len())
                    .max()
                    .unwrap_or(0),
            )
            .max(1);
        let mut max = 0.0_f32;
        let mut min = 0.0_f32;
        for dataset in &data.datasets {
            for value in &dataset.data {
                let value = finite_value(*value);
                if value > max {
                    max = value;
                }
                if value < min {
                    min = value;
                }
            }
        }
        if max <= min {
            max = min + 1.0;
        }
        let span = max - min;
        let map_y = |value: f32| plot_y + ((max - value) / span) * plot_h;
        let map_x = |value: f32| plot_x + ((value - min) / span) * plot_w;
        let baseline = map_y(0.0);
        for step in 0..=4 {
            let value = max - span * step as f32 / 4.0;
            let gy = map_y(value);
            stroke_segment(out, plot_x, gy, plot_x + plot_w, gy, GRID_COLOR, 0.5);
            let label = format_value(value);
            let boxed = TextBox {
                text: &label,
                x: x,
                y: page_height - (gy + 5.0),
                width: plot_x - x - 2.0,
                height: 10.0,
                font_size: 8.0,
                color: AXIS_COLOR,
                bold: false,
                align: "right",
                valign: "middle",
                padding: 0.0,
            };
            draw_text_box(out, &boxed, page_height);
        }
        stroke_segment(out, plot_x, plot_y, plot_x, plot_y + plot_h, AXIS_COLOR, 0.75);
        stroke_segment(
            out,
            plot_x,
            plot_y + plot_h,
            plot_x + plot_w,
            plot_y + plot_h,
            AXIS_COLOR,
            0.75,
        );
        let horizontal = data.chart_type == "horizontal";
        let category_width = plot_w / categories as f32;
        let category_height = plot_h / categories as f32;
        let line_count = (0..data.datasets.len())
            .filter(|index| is_line_series(data, *index))
            .count();
        let bar_count = data.datasets.len().saturating_sub(line_count).max(1);
        let mut bar_slot = 0usize;
        for (series_index, dataset) in data.datasets.iter().enumerate() {
            let color = series_color(data, series_index, theme);
            if is_line_series(data, series_index) {
                let mut points = Vec::new();
                for cat_index in 0..categories {
                    let value = dataset
                        .data
                        .get(cat_index)
                        .map(|value| finite_value(*value))
                        .unwrap_or(0.0);
                    let px = plot_x + (cat_index as f32 + 0.5) * category_width;
                    let py = map_y(value);
                    points.push((px, py, value));
                }
                draw_line_series(
                    out,
                    points.as_slice(),
                    baseline,
                    color,
                    text_color,
                    page_height,
                    is_area_series(data, dataset),
                );
            } else if horizontal {
                let slot_height = (category_height * 0.72) / bar_count as f32;
                for cat_index in 0..categories {
                    let value = dataset
                        .data
                        .get(cat_index)
                        .map(|value| finite_value(*value))
                        .unwrap_or(0.0);
                    let zero_x = map_x(0.0);
                    let value_x = map_x(value);
                    let left = zero_x.min(value_x);
                    let width = (value_x - zero_x).abs().max(1.0);
                    let top = plot_y
                        + cat_index as f32 * category_height
                        + category_height * 0.14
                        + bar_slot as f32 * slot_height;
                    fill_rect(
                        out,
                        left,
                        top,
                        width,
                        slot_height * 0.82,
                        color,
                        page_height,
                    );
                    let label_x = if value >= 0.0 { left + width } else { left - 30.0 };
                    draw_value_label(
                        out,
                        value,
                        label_x,
                        top - 1.0,
                        30.0,
                        text_color,
                        page_height,
                    );
                }
                bar_slot += 1;
            } else {
                let group_width = category_width * 0.72;
                let slot_width = group_width / bar_count as f32;
                let bar_width = slot_width * 0.82;
                for cat_index in 0..categories {
                    let value = dataset
                        .data
                        .get(cat_index)
                        .map(|value| finite_value(*value))
                        .unwrap_or(0.0);
                    let center = plot_x + (cat_index as f32 + 0.5) * category_width;
                    let bar_x = center - group_width / 2.0
                        + bar_slot as f32 * slot_width
                        + slot_width * 0.09;
                    let value_y = map_y(value);
                    let top = value_y.min(baseline);
                    let height = (value_y - baseline).abs().max(1.0);
                    fill_rect(out, bar_x, top, bar_width, height, color, page_height);
                    draw_value_label(
                        out,
                        value,
                        bar_x - 14.0,
                        top - 11.0,
                        bar_width + 28.0,
                        text_color,
                        page_height,
                    );
                }
                bar_slot += 1;
            }
        }
        for cat_index in 0..categories {
            let label = data.labels.get(cat_index).cloned().unwrap_or_default();
            if label.trim().is_empty() {
                continue;
            }
            let boxed = if horizontal {
                TextBox {
                    text: &label,
                    x: x,
                    y: plot_y + cat_index as f32 * category_height,
                    width: plot_x - x - 2.0,
                    height: category_height,
                    font_size: 8.0,
                    color: text_color,
                    bold: false,
                    align: "right",
                    valign: "middle",
                    padding: 0.0,
                }
            } else {
                TextBox {
                    text: &label,
                    x: plot_x + cat_index as f32 * category_width,
                    y: plot_y + plot_h + 2.0,
                    width: category_width,
                    height: 12.0,
                    font_size: 9.0,
                    color: text_color,
                    bold: false,
                    align: "center",
                    valign: "top",
                    padding: 0.0,
                }
            };
            draw_text_box(out, &boxed, page_height);
        }
    }
    if !data.datasets.is_empty() {
        let item_width = w / data.datasets.len().max(1) as f32;
        let legend_y = y + h - legend_height + 2.0;
        for (index, dataset) in data.datasets.iter().enumerate() {
            let color = series_color(data, index, theme);
            let item_x = x + index as f32 * item_width;
            fill_rect(
                out,
                item_x + 2.0,
                legend_y + 3.0,
                8.0,
                8.0,
                color,
                page_height,
            );
            if dataset.label.trim().is_empty() {
                continue;
            }
            let boxed = TextBox {
                text: &dataset.label,
                x: item_x + 12.0,
                y: legend_y,
                width: (item_width - 14.0).max(8.0),
                height: 14.0,
                font_size: 9.0,
                color: text_color,
                bold: false,
                align: "left",
                valign: "middle",
                padding: 0.0,
            };
            draw_text_box(out, &boxed, page_height);
        }
    }
    if rotated {
        out.push_str("Q\n");
    }
}
