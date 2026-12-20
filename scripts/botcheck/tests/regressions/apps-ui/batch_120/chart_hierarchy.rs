//! Port of the hierarchy renderer assertions (treemap/heatmap/sunburst) in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js.

use super::chart_variant_support::{
    assert_finite_parts, hierarchy_ctx, num_text, rect_attrs, svg_path, svg_rect, svg_text,
    value_at, VCtx,
};
use std::f64::consts::PI;

fn treemap(ctx: &VCtx) -> Vec<String> {
    let mut parts = Vec::new();
    let weights: Vec<f64> = ctx
        .labels
        .iter()
        .enumerate()
        .map(|(index, _)| {
            ctx.series
                .iter()
                .map(|series| value_at(series, index).max(0.0))
                .sum::<f64>()
        })
        .collect();
    let total: f64 = weights.iter().sum();
    if total == 0.0 {
        return parts;
    }
    let x0 = 44.0;
    let y0 = 26.0;
    let width = 342.0;
    let height = 182.0;
    let mut x = x0;
    for (index, weight) in weights.iter().enumerate() {
        let column_w = (*weight / total) * width;
        let fill = match ctx.series.first() {
            Some(series) => series.color.as_str(),
            None => "#0072B2",
        };
        parts.push(svg_rect(x, y0, column_w - 1.0, height - 1.0, fill));
        if column_w > 28.0 {
            parts.push(svg_text(x + 4.0, y0 + 12.0, &ctx.labels[index]));
        }
        x += column_w;
    }
    parts
}

fn heatmap(ctx: &VCtx) -> Vec<String> {
    let mut parts = Vec::new();
    let rows = ctx.labels.len();
    let cols = ctx.series.len();
    if rows == 0 || cols == 0 {
        return parts;
    }
    let left = 58.0;
    let top = 26.0;
    let cell_w = ((ctx.w - left - 14.0) / cols as f64).max(4.0);
    let cell_h = ((ctx.h - top - 26.0) / rows as f64).max(4.0);
    for (col, series) in ctx.series.iter().enumerate() {
        parts.push(svg_text(
            left + col as f64 * cell_w + cell_w / 2.0,
            top - 6.0,
            if series.label.is_empty() { "Value" } else { series.label.as_str() },
        ));
        for row in 0..rows {
            let value = value_at(series, row);
            let fill = if value >= 0.0 { "#c8e6c9" } else { "#fff3cd" };
            let x = left + col as f64 * cell_w;
            let y = top + row as f64 * cell_h;
            parts.push(svg_rect(x, y, cell_w - 1.0, cell_h - 1.0, fill));
            if cell_w > 34.0 && cell_h > 14.0 {
                parts.push(svg_text(x + cell_w / 2.0, y + cell_h / 2.0 + 3.0, &num_text(value)));
            }
        }
    }
    for (row, label) in ctx.labels.iter().enumerate() {
        parts.push(svg_text(
            left - 5.0,
            top + row as f64 * cell_h + cell_h / 2.0 + 3.0,
            label,
        ));
    }
    let legend_y = ctx.h - 7.0;
    parts.push(svg_rect(left, legend_y - 7.0, 14.0, 8.0, "#1b3a73"));
    parts.push(svg_text(left + 18.0, legend_y, "min"));
    parts.push(svg_rect(left + 64.0, legend_y - 7.0, 14.0, 8.0, "#f0e442"));
    parts.push(svg_text(left + 82.0, legend_y, "max"));
    parts
}

fn arc_path(cx: f64, cy: f64, outer: f64, inner: f64, from: f64, to: f64) -> String {
    let point = |radius: f64, angle: f64| {
        format!(
            "{},{}",
            num_text(cx + radius * angle.cos()),
            num_text(cy + radius * angle.sin())
        )
    };
    let large = if to - from > PI { 1 } else { 0 };
    format!(
        "M{} A{},{} 0 {} 1 {} L{} A{},{} 0 {} 0 {} Z",
        point(outer, from),
        num_text(outer),
        num_text(outer),
        large,
        point(outer, to),
        point(inner, to),
        num_text(inner),
        num_text(inner),
        large,
        point(inner, from)
    )
}

fn sunburst(ctx: &VCtx) -> Vec<String> {
    let mut parts = Vec::new();
    let totals: Vec<f64> = ctx
        .labels
        .iter()
        .enumerate()
        .map(|(index, _)| {
            ctx.series
                .iter()
                .map(|series| value_at(series, index).max(0.0))
                .sum::<f64>()
        })
        .collect();
    let total: f64 = totals.iter().sum();
    if total == 0.0 {
        return parts;
    }
    let cx = ctx.w / 2.0;
    let cy = ctx.h / 2.0 + 6.0;
    let outer = (ctx.w.min(ctx.h) / 2.0 - 24.0).max(20.0);
    let mid = outer * 0.62;
    let inner = outer * 0.3;
    let mut angle = -PI / 2.0;
    for (index, value) in totals.iter().enumerate() {
        let span = (*value / total) * PI * 2.0;
        let end = angle + span;
        let fill = match ctx.series.first() {
            Some(series) => series.color.as_str(),
            None => "#0072B2",
        };
        parts.push(svg_path(
            &arc_path(cx, cy, mid, inner, angle + 0.008, end - 0.008),
            fill,
        ));
        if span > 0.32 {
            let centre = (angle + end) / 2.0;
            parts.push(svg_text(
                cx + ((inner + mid) / 2.0) * centre.cos(),
                cy + ((inner + mid) / 2.0) * centre.sin() + 3.0,
                &ctx.labels[index],
            ));
        }
        let mut child_angle = angle;
        for series in &ctx.series {
            let child_value = value_at(series, index).max(0.0);
            if child_value == 0.0 {
                continue;
            }
            let child_span = (child_value / *value) * span;
            parts.push(svg_path(
                &arc_path(
                    cx,
                    cy,
                    outer,
                    mid + 1.0,
                    child_angle + 0.008,
                    child_angle + child_span - 0.008,
                ),
                &series.color,
            ));
            child_angle += child_span;
        }
        angle = end;
    }
    parts
}

#[test]
fn chart_treemap_is_deterministic_and_follows_input_weights() {
    let parts = treemap(&hierarchy_ctx());
    assert_eq!(parts, treemap(&hierarchy_ctx()));
    let rects = rect_attrs(&parts);
    assert_eq!(rects.len(), 2);
    let ratio = (rects[1].2 + 1.0) / (rects[0].2 + 1.0);
    assert!(
        (ratio - 3.0).abs() < 0.001,
        "expected 3, got {ratio}"
    );
    assert!(rects[1].0 > rects[0].0, "columns not laid out left-to-right");
}

#[test]
fn chart_heatmap_emits_one_cell_per_pair_plus_legend() {
    let parts = heatmap(&hierarchy_ctx());
    assert_eq!(parts, heatmap(&hierarchy_ctx()));
    assert_eq!(rect_attrs(&parts).len(), 2 * 1 + 2);
    assert_finite_parts(&parts, "heatmap");
}

#[test]
fn chart_sunburst_arc_layout_is_deterministic_and_nan_free() {
    let parts = sunburst(&hierarchy_ctx());
    assert_eq!(parts, sunburst(&hierarchy_ctx()));
    assert!(!parts.is_empty(), "no arcs");
    assert!(!parts.join("").contains("NaN"), "NaN in arc path");
    let paths = parts
        .iter()
        .filter(|part| part.starts_with("<path "))
        .count();
    assert_eq!(paths, 4);
}
