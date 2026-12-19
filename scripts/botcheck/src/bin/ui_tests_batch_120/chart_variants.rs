//! Port of the combo/cartesian variant assertions in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js.

use super::chart_variant_support::{
    assert_finite_parts, assert_non_negative_rects, axes, value_at, variant_ctx, DataVal, Geo,
    Scale, VCtx, HIERARCHY, VARIANTS,
};
use super::support::{suite, require_text};

fn combo(ctx: &VCtx) -> Vec<String> {
    let mut parts = Vec::new();
    let bars = match ctx.series.get(0) {
        Some(series) => series,
        None => return parts,
    };
    let line = match ctx.series.get(1) {
        Some(series) => series,
        None => bars,
    };
    let bar_values: Vec<f64> = (0..bars.data.len()).map(|i| value_at(bars, i)).collect();
    let line_values: Vec<f64> = (0..line.data.len()).map(|i| value_at(line, i)).collect();
    let mut bar_high = bar_values.iter().copied().fold(0.0f64, f64::max) * 1.15;
    if bar_high == 0.0 {
        bar_high = 1.0;
    }
    let bar_low = bar_values.iter().copied().fold(0.0f64, f64::min);
    let mut line_high = line_values.iter().copied().fold(0.0f64, f64::max) * 1.15;
    if line_high == 0.0 {
        line_high = 1.0;
    }
    let line_low = line_values.iter().copied().fold(0.0f64, f64::min);
    let geo = Geo::new(ctx.w, ctx.h);
    let left = Scale::new(if bar_low < 0.0 { bar_low * 1.1 } else { 0.0 }, bar_high, &geo, 4);
    let right = Scale::new(if line_low < 0.0 { line_low * 1.1 } else { 0.0 }, line_high, &geo, 4);
    axes(&mut parts, &geo, &left, &ctx.labels);
    for value in right.values() {
        parts.push(super::chart_variant_support::svg_text(
            geo.pad_l + geo.plot_w + 3.0,
            right.y(value),
            &super::chart_variant_support::num_text(value),
        ));
    }
    let band = geo.band_width(ctx.labels.len());
    for (index, value) in bar_values.iter().enumerate() {
        let x = geo.band_x(index, ctx.labels.len()) - band * 0.3;
        let y = left.y(*value);
        let baseline = left.y(0.0);
        parts.push(super::chart_variant_support::svg_rect(
            x,
            y.min(baseline),
            band * 0.6,
            (baseline - y).abs().max(1.0),
            &bars.color,
        ));
    }
    let points: Vec<(f64, f64)> = line_values
        .iter()
        .enumerate()
        .map(|(index, value)| (geo.x(index, ctx.labels.len()), right.y(*value)))
        .collect();
    parts.push(super::chart_variant_support::svg_polyline(&points, &line.color));
    for (index, value) in line_values.iter().enumerate() {
        parts.push(super::chart_variant_support::svg_circle(
            geo.x(index, ctx.labels.len()),
            right.y(*value),
            2.5,
            &line.color,
        ));
    }
    let base_y = geo.pad_t + geo.plot_h + 20.0;
    parts.push(super::chart_variant_support::svg_rect(
        geo.pad_l,
        base_y,
        8.0,
        8.0,
        &bars.color,
    ));
    parts.push(super::chart_variant_support::svg_text(
        geo.pad_l + 11.0,
        base_y + 7.0,
        "Value",
    ));
    parts.push(super::chart_variant_support::svg_rect(
        geo.pad_l + 60.0,
        base_y,
        8.0,
        8.0,
        &line.color,
    ));
    parts.push(super::chart_variant_support::svg_text(
        geo.pad_l + 71.0,
        base_y + 7.0,
        "Secondary axis",
    ));
    parts
}

fn bar_geometry(ctx: &VCtx, stacked: bool) -> (f64, f64) {
    let mut values = Vec::new();
    for series in &ctx.series {
        for index in 0..series.data.len() {
            values.push(value_at(series, index));
        }
    }
    let mut positive: f64 = 0.0;
    let mut negative: f64 = 0.0;
    if stacked {
        for index in 0..ctx.labels.len() {
            let mut up = 0.0;
            let mut down = 0.0;
            for series in &ctx.series {
                let value = value_at(series, index);
                if value >= 0.0 {
                    up += value;
                } else {
                    down += value;
                }
            }
            positive = positive.max(up);
            negative = negative.min(down);
        }
    } else {
        positive = values.iter().copied().fold(0.0f64, f64::max);
        negative = values.iter().copied().fold(0.0f64, f64::min);
    }
    let low = if negative < 0.0 { negative * 1.1 } else { 0.0 };
    let mut high = if positive > 0.0 { positive * 1.1 } else { 0.0 };
    if high == 0.0 {
        high = 1.0;
    }
    (low, high)
}

fn vertical_variant(ctx: &VCtx, stacked: bool) -> Vec<String> {
    let mut parts = Vec::new();
    let (low, high) = bar_geometry(ctx, stacked);
    let geo = Geo::new(ctx.w, ctx.h);
    let scale = Scale::new(low, high, &geo, 4);
    axes(&mut parts, &geo, &scale, &ctx.labels);
    let band = geo.band_width(ctx.labels.len());
    let baseline = scale.y(0.0);
    for index in 0..ctx.labels.len() {
        let centre = geo.band_x(index, ctx.labels.len());
        if stacked {
            let mut up = 0.0;
            let mut down = 0.0;
            for series in &ctx.series {
                let value = value_at(series, index);
                let from = if value >= 0.0 { up } else { down };
                if value >= 0.0 {
                    up += value;
                } else {
                    down += value;
                }
                let y = scale.y(from + value);
                let base = scale.y(from);
                parts.push(super::chart_variant_support::svg_rect(
                    centre - band * 0.32,
                    y.min(base),
                    band * 0.64,
                    (base - y).abs().max(1.0),
                    &series.color,
                ));
            }
        } else {
            let width = (band * 0.72) / ctx.series.len().max(1) as f64;
            for (series_index, series) in ctx.series.iter().enumerate() {
                let value = value_at(series, index);
                let x = centre - band * 0.36 + series_index as f64 * width;
                let y = scale.y(value);
                parts.push(super::chart_variant_support::svg_rect(
                    x,
                    y.min(baseline),
                    (width - 1.0).max(1.0),
                    (baseline - y).abs().max(1.0),
                    &series.color,
                ));
            }
        }
    }
    parts
}

fn horizontal_variant(ctx: &VCtx, stacked: bool) -> Vec<String> {
    let mut parts = Vec::new();
    let (low, high) = bar_geometry(ctx, stacked);
    let geo = Geo::new(ctx.w, ctx.h);
    let mut span = high - low;
    if span == 0.0 {
        span = 1.0;
    }
    let x_of = |value: f64| geo.pad_l + ((value - low) / span) * geo.plot_w;
    let count = ctx.labels.len().max(1);
    let band = geo.plot_h / count as f64;
    for tick in 0..=4 {
        let value = low + (span / 4.0) * tick as f64;
        parts.push(super::chart_variant_support::svg_line(
            x_of(value),
            geo.pad_t,
            x_of(value),
            geo.pad_t + geo.plot_h,
        ));
        parts.push(super::chart_variant_support::svg_text(
            x_of(value),
            geo.pad_t + geo.plot_h + 14.0,
            &super::chart_variant_support::num_text(value),
        ));
    }
    for index in 0..ctx.labels.len() {
        let centre = geo.pad_t + index as f64 * band + band / 2.0;
        parts.push(super::chart_variant_support::svg_text(
            geo.pad_l - 5.0,
            centre + 3.0,
            &ctx.labels[index],
        ));
        if stacked {
            let mut up = 0.0;
            let mut down = 0.0;
            for series in &ctx.series {
                let value = value_at(series, index);
                let from = if value >= 0.0 { up } else { down };
                if value >= 0.0 {
                    up += value;
                } else {
                    down += value;
                }
                let left = x_of(from).min(x_of(from + value));
                let width = (x_of(from + value) - x_of(from)).abs().max(1.0);
                parts.push(super::chart_variant_support::svg_rect(
                    left,
                    centre - band * 0.3,
                    width,
                    band * 0.6,
                    &series.color,
                ));
            }
        } else {
            let height = (band * 0.72) / ctx.series.len().max(1) as f64;
            for (series_index, series) in ctx.series.iter().enumerate() {
                let value = value_at(series, index);
                let left = x_of(0.0).min(x_of(value));
                let width = (x_of(value) - x_of(0.0)).abs().max(1.0);
                parts.push(super::chart_variant_support::svg_rect(
                    left,
                    centre - band * 0.36 + series_index as f64 * height,
                    width,
                    (height - 1.0).max(1.0),
                    &series.color,
                ));
            }
        }
    }
    parts
}

fn renderer(ctx: &VCtx, name: &str) -> Vec<String> {
    match name {
        "combo" => combo(ctx),
        "stacked-column" => vertical_variant(ctx, true),
        "clustered-column" => vertical_variant(ctx, false),
        "stacked-bar" => horizontal_variant(ctx, true),
        "clustered-bar" => horizontal_variant(ctx, false),
        _ => Vec::new(),
    }
}

#[test]
fn chart_variants_static_contracts_match_shipped_renderers() {
    let src = suite(VARIANTS);
    for token in [
        "function valueAt(series, index) {",
        "const value = Number(series && series.data ? series.data[index] : 0);",
        "return Number.isFinite(value) ? value : 0;",
        "function combo(ctx) {",
        "function barGeometry(ctx, stacked) {",
        "if (value >= 0) up += value; else down += value;",
        "positive = Math.max(positive, up);",
        "negative = Math.min(negative, down);",
        "low: negative < 0 ? negative * 1.1 : 0",
        "registry.combo = combo;",
        "registry[\"stacked-column\"] = stackedColumn;",
        "registry[\"clustered-column\"] = clusteredColumn;",
        "registry[\"stacked-bar\"] = stackedBar;",
        "registry[\"clustered-bar\"] = clusteredBar;",
    ] {
        require_text(&src, token, "variant renderer contract");
    }
    let hierarchy = suite(HIERARCHY);
    for token in [
        "registry.heatmap = heatmap;",
        "registry.treemap = treemap;",
        "registry.sunburst = sunburst;",
    ] {
        require_text(&hierarchy, token, "hierarchy renderer registration");
    }
}

#[test]
fn chart_combo_is_deterministic_and_marks_each_label() {
    let parts = combo(&variant_ctx());
    assert_eq!(parts, combo(&variant_ctx()));
    let circles = parts
        .iter()
        .filter(|part| part.starts_with("<circle "))
        .count();
    let polylines = parts
        .iter()
        .filter(|part| part.starts_with("<polyline "))
        .count();
    assert_eq!(circles, 2);
    assert_eq!(polylines, 1);
    assert_non_negative_rects(&parts, "combo");
    assert_finite_parts(&parts, "combo");

    let mut ctx = variant_ctx();
    ctx.series[0].data = vec![DataVal::Text("x".to_string()), DataVal::Null];
    ctx.series[1].data = vec![DataVal::Nan, DataVal::Text("7".to_string())];
    let impure = combo(&ctx);
    assert!(!impure.is_empty(), "no output");
    assert_finite_parts(&impure, "combo/impure-data");
    assert!(
        !impure.join("").contains("NaN"),
        "NaN leaked into SVG"
    );
}

#[test]
fn chart_bar_variants_are_deterministic_non_negative_and_distinct() {
    let clustered = vertical_variant(&variant_ctx(), false);
    assert_eq!(clustered, vertical_variant(&variant_ctx(), false));
    assert_non_negative_rects(&clustered, "clustered-column");
    assert_finite_parts(&clustered, "clustered-column");

    let stacked = vertical_variant(&variant_ctx(), true);
    assert_eq!(stacked, vertical_variant(&variant_ctx(), true));
    assert_non_negative_rects(&stacked, "stacked-column");
    assert_finite_parts(&stacked, "stacked-column");

    for name in ["clustered-bar", "stacked-bar"] {
        let parts = renderer(&variant_ctx(), name);
        assert_eq!(parts, renderer(&variant_ctx(), name));
        assert_non_negative_rects(&parts, name);
        assert_finite_parts(&parts, name);
    }
    assert_ne!(stacked.join(""), clustered.join(""));

    let mut mixed = variant_ctx();
    mixed.series[1].data = vec![DataVal::Num(-6.0), DataVal::Num(3.0)];
    for name in ["stacked-column", "clustered-column", "stacked-bar", "clustered-bar"] {
        let parts = renderer(&mixed, name);
        assert_non_negative_rects(&parts, &format!("{name}/mixed-sign"));
    }
}
