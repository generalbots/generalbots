//! Chart series primitives shared by the offline PDF exporter.

use crate::types::{ChartData, ChartDataset, PresentationTheme};

use super::draw::{draw_text_box, paint_path, TextBox};
use super::{parse_pdf_color, pdf_number};

pub(super) type Rgb = (f32, f32, f32);
pub(super) const DEFAULT_TEXT: Rgb = (0.0, 0.0, 0.0);
pub(super) const DEFAULT_SERIES: Rgb = (0.31, 0.506, 0.741);

pub(super) fn series_color(data: &ChartData, index: usize, theme: &PresentationTheme) -> Rgb {
    if let Some(dataset) = data.datasets.get(index) {
        if let Some(color) = parse_pdf_color(&dataset.color) {
            return color;
        }
    }
    let fallback = match index % 4 {
        0 => &theme.colors.primary,
        1 => &theme.colors.secondary,
        2 => &theme.colors.accent,
        _ => &theme.colors.text_light,
    };
    parse_pdf_color(fallback).unwrap_or(DEFAULT_SERIES)
}

pub(super) fn format_value(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let value = f64::from(value);
    if (value - value.round()).abs() < 0.001 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

pub(super) fn finite_value(value: f64) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0e12, 1.0e12) as f32
    } else {
        0.0
    }
}

pub(super) fn is_line_series(data: &ChartData, index: usize) -> bool {
    if data.chart_type == "line" || data.chart_type == "area" {
        return true;
    }
    if data.chart_type != "combo" {
        return false;
    }
    let Some(dataset) = data.datasets.get(index) else {
        return false;
    };
    let kind = dataset
        .series_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    match kind.as_str() {
        "line" | "area" => true,
        "bar" | "column" | "horizontal" => false,
        _ => dataset
            .axis
            .as_deref()
            .is_some_and(|axis| axis.eq_ignore_ascii_case("secondary")),
    }
}

pub(super) fn is_area_series(data: &ChartData, dataset: &ChartDataset) -> bool {
    if data.chart_type == "area" {
        return true;
    }
    dataset
        .series_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("area"))
}

pub(super) fn fill_rect(
    out: &mut String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: Rgb,
    page_height: f32,
) {
    let bottom = page_height - (y + height);
    let path = format!(
        "{} {} {} {} re ",
        pdf_number(x),
        pdf_number(bottom),
        pdf_number(width.max(0.5)),
        pdf_number(height.max(0.5))
    );
    paint_path(out, &path, Some(color), None, 0.0);
}

pub(super) fn stroke_segment(
    out: &mut String,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Rgb,
    width: f32,
) {
    let path = format!(
        "{} {} m {} {} l ",
        pdf_number(x1),
        pdf_number(y1),
        pdf_number(x2),
        pdf_number(y2)
    );
    paint_path(out, &path, None, Some(color), width);
}

fn fill_polygon(out: &mut String, points: &[(f32, f32)], color: Rgb) {
    let Some(first) = points.first() else {
        return;
    };
    if points.len() < 3 {
        return;
    }
    let mut path = format!("{} {} m ", pdf_number(first.0), pdf_number(first.1));
    for point in points.iter().skip(1) {
        path.push_str(&format!("{} {} l ", pdf_number(point.0), pdf_number(point.1)));
    }
    path.push_str("h ");
    paint_path(out, &path, Some(color), None, 0.0);
}

fn stroke_polyline(out: &mut String, points: &[(f32, f32)], color: Rgb, width: f32) {
    let Some(first) = points.first() else {
        return;
    };
    if points.len() < 2 {
        return;
    }
    let mut path = format!("{} {} m ", pdf_number(first.0), pdf_number(first.1));
    for point in points.iter().skip(1) {
        path.push_str(&format!("{} {} l ", pdf_number(point.0), pdf_number(point.1)));
    }
    paint_path(out, &path, None, Some(color), width);
}

pub(super) fn draw_value_label(
    out: &mut String,
    value: f32,
    x: f32,
    y: f32,
    width: f32,
    color: Rgb,
    page_height: f32,
) {
    let text = format_value(value);
    let boxed = TextBox {
        text: &text,
        x,
        y,
        width,
        height: 10.0,
        font_size: 8.0,
        color,
        bold: false,
        align: "center",
        valign: "bottom",
        padding: 0.0,
    };
    draw_text_box(out, &boxed, page_height);
}

pub(super) struct PieArea {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub(super) fn draw_pie(
    out: &mut String,
    data: &ChartData,
    area: PieArea,
    theme: &PresentationTheme,
    page_height: f32,
) {
    let cx = area.x + area.w / 2.0;
    let cy = page_height - (area.y + area.h / 2.0);
    let radius = (area.w.min(area.h) / 2.0 - 4.0).max(4.0);
    let total: f32 = data
        .datasets
        .iter()
        .flat_map(|dataset| dataset.data.iter())
        .map(|value| finite_value(*value).max(0.0))
        .sum();
    if total <= 0.0 {
        return;
    }
    let start = std::f32::consts::FRAC_PI_2;
    let tau = std::f32::consts::PI * 2.0;
    for (series_index, dataset) in data.datasets.iter().enumerate() {
        let color = series_color(data, series_index, theme);
        for value in &dataset.data {
            let share = finite_value(*value).max(0.0) / total;
            if share <= 0.0 {
                continue;
            }
            let next = start - share * tau;
            let steps = ((share * 24.0).ceil() as usize).clamp(2, 48);
            let mut path = format!("{} {} m ", pdf_number(cx), pdf_number(cy));
            for step in 0..=steps {
                let angle = start + (next - start) * step as f32 / steps as f32;
                let px = cx + radius * angle.cos();
                let py = cy + radius * angle.sin();
                path.push_str(&format!("{} {} l ", pdf_number(px), pdf_number(py)));
            }
            path.push_str("h ");
            paint_path(out, &path, Some(color), None, 0.0);
        }
    }
}

pub(super) fn draw_line_series(
    out: &mut String,
    points: &[(f32, f32, f32)],
    baseline: f32,
    color: Rgb,
    text_color: Rgb,
    page_height: f32,
    area: bool,
) {
    let Some(first) = points.first() else {
        return;
    };
    let pdf_points: Vec<(f32, f32)> = points
        .iter()
        .map(|(px, py, _)| (*px, page_height - *py))
        .collect();
    if area {
        let mut polygon = vec![(first.0, page_height - baseline)];
        polygon.extend(pdf_points.iter().copied());
        if let Some(last) = points.last() {
            polygon.push((last.0, page_height - baseline));
        }
        let light = (
            color.0 * 0.25 + 0.75,
            color.1 * 0.25 + 0.75,
            color.2 * 0.25 + 0.75,
        );
        fill_polygon(out, &polygon, light);
    }
    stroke_polyline(out, &pdf_points, color, 2.0);
    for (px, py, value) in points {
        let dot = format!(
            "{} {} {} {} re ",
            pdf_number(*px - 1.5),
            pdf_number(page_height - *py - 1.5),
            pdf_number(3.0),
            pdf_number(3.0)
        );
        paint_path(out, &dot, Some(color), None, 0.0);
        draw_value_label(
            out,
            *value,
            *px - 20.0,
            *py - 11.0,
            40.0,
            text_color,
            page_height,
        );
    }
}
