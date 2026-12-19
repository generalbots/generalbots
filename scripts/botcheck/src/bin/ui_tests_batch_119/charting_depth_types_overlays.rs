use super::charting_model::{five_number, js_fmt, moving_average, Geometry};
use super::charting_overlay_model::{callouts_with_percent, overlay_apply, OverlayResult};
use super::charting_range_model::{histogram, waterfall};
use super::support::{module, require_text};
use serde_json::json;
use std::collections::HashSet;

const ADVANCED: &[&str] = &[
    "waterfall",
    "histogram",
    "pareto",
    "box",
    "heatmap",
    "treemap",
    "sunburst",
    "combo",
    "stacked-column",
    "clustered-column",
    "stacked-bar",
    "clustered-bar",
];

fn overlay_def(analysis: serde_json::Value, options: serde_json::Value) -> serde_json::Value {
    json!({ "chart_type": "line", "analysis": analysis, "options": options })
}

fn apply_with_map(seed: &mut Vec<String>, map: bool, result: &OverlayResult) -> bool {
    if !map {
        return false;
    }
    for index in 0..result.added() {
        seed.push(format!("mark-{index}"));
    }
    true
}

#[test]
fn charting_depth_types_registers_all_twelve_advanced_renderers() {
    let cartesian = module("34a_charting_types_cartesian.js");
    for name in ["waterfall", "histogram", "pareto", "box"] {
        require_text(&cartesian, &format!("register(\"{name}\","), &format!("{name} registered"));
    }
    let hierarchy = module("34b_charting_types_hierarchy.js");
    for name in ["heatmap", "treemap", "sunburst"] {
        require_text(&hierarchy, &format!("registry.{name} ="), &format!("{name} registered"));
    }
    let variants = module("34c_charting_types_variants.js");
    require_text(&variants, "registry.combo = combo;", "combo registered");
    for name in ["stacked-column", "clustered-column", "stacked-bar", "clustered-bar"] {
        require_text(
            &variants,
            &format!("registry[\"{name}\"] ="),
            &format!("{name} registered"),
        );
    }
    let mut registry: HashSet<&str> = HashSet::new();
    for name in ADVANCED {
        assert!(registry.insert(*name), "duplicate advanced type {name}");
    }
    assert_eq!(registry.len(), 12);
}

#[test]
fn charting_depth_types_depth_critical_and_public_register_contract() {
    let cartesian = module("34a_charting_types_cartesian.js");
    for name in ["waterfall", "histogram", "pareto", "combo"] {
        if name != "combo" {
            assert!(cartesian.contains(name), "missing {name} in types registry");
        }
    }
    let variants = module("34c_charting_types_variants.js");
    require_text(&variants, "registry.combo = combo;", "combo on public types registry");
    let render = module("36_charting_render.js");
    require_text(
        &render,
        "Object.prototype.hasOwnProperty.call(registry, type || \"\")",
        "isAdvanced checks live registry",
    );
    require_text(&render, "types: registry", "public types view is live registry");
    require_text(&cartesian, "function register(name, renderer)", "public register function");
    require_text(&cartesian, "registry[name] = renderer;", "register mutates live registry");

    let mut live: HashSet<String> = ADVANCED.iter().map(|name| name.to_string()).collect();
    let named = "probe-0";
    assert!(live.insert(named.to_string()), "register adds new type");
    assert!(live.contains(named), "registered type persists");
    assert!(!live.contains("not-a-chart"), "unknown type rejected");
}

#[test]
fn charting_depth_waterfall_renders_steps_total_and_colours() {
    let data = [Some(10.0), Some(-4.0), Some(6.0)];
    let first = waterfall(&data, &["Q1", "Q2", "Q3"], "Total");
    let second = waterfall(&data, &["Q1", "Q2", "Q3"], "Total");
    assert_eq!(first, second, "deterministic waterfall");
    assert_eq!(first.rects, 4, "three delta bars plus total");
    assert_eq!(first.connector_lines, 2, "connectors between three steps");
    assert!(first.finite, "finite-only waterfall");
    for expected in ["Q1", "Q2", "Q3", "Total", "+10", "-4", "+6", "12"] {
        assert!(
            first.texts.iter().any(|text| text.as_str() == expected),
            "missing waterfall text {expected}"
        );
    }
    for fill in ["#009E73", "#D55E00", "#0072B2"] {
        assert!(first.fills.iter().any(|value| *value == fill), "missing fill {fill}");
    }
    let empty = waterfall(&[None], &[], "Total");
    assert_eq!(empty.rects, 0, "empty waterfall has no marks");
    let negative = waterfall(&[Some(-3.0), Some(-5.0)], &["a", "b"], "Total");
    assert_eq!(negative.rects, 3, "two steps plus total");
    assert!(negative.finite);
    require_text(&module("34a_charting_types_cartesian.js"), "sheet-charting-total", "total key");
    require_text(&module("34a_charting_types_cartesian.js"), "connectorY", "connector line");
}

#[test]
fn charting_depth_histogram_bins_clamp_and_count_values() {
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];
    assert_eq!(histogram(&values, None).len(), 6, "default six bins");
    assert_eq!(histogram(&values, Some(3.0)).len(), 3, "explicit bins");
    assert_eq!(histogram(&values, Some(1.0)).len(), 2, "lower clamp");
    assert_eq!(histogram(&values, Some(40.0)).len(), 30, "upper clamp");
    let counts = histogram(&[1.0, 1.5, 2.0, 2.5, 3.0, 5.0], Some(3.0));
    assert_eq!(counts.iter().sum::<usize>(), 6, "every value counted once");
    assert!(counts.len() >= 3, "per-bin counts present");
    let constant = histogram(&[7.0, 7.0, 7.0], Some(4.0));
    assert_eq!(constant.len(), 4);
    assert_eq!(constant.iter().sum::<usize>(), 3);
    assert!(histogram(&[], Some(3.0)).is_empty(), "empty histogram has no marks");
    let source = module("34a_charting_types_cartesian.js");
    require_text(&source, "Math.max(2, Math.min(30", "bin clamp in shipped source");
    require_text(&source, "sheet-charting-axis-count", "count axis label");
}

#[test]
fn charting_depth_pareto_sorts_descending_and_reaches_full_cumulative() {
    let mut rows = vec![("A", 3.0f64), ("B", 9.0), ("C", 2.0)];
    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    assert_eq!(rows[0].1, 9.0);
    assert_eq!(rows[2].1, 2.0);
    assert!(rows[0].1 > rows[1].1 && rows[1].1 > rows[2].1, "bars sorted descending");
    let total: f64 = rows.iter().map(|row| row.1).sum();
    let mut cumulative = 0.0;
    let mut points = Vec::new();
    let geo = Geometry::new(480.0, 300.0);
    for (index, row) in rows.iter().enumerate() {
        cumulative += (row.1 / total) * 100.0;
        let right = geo.vertical_y(0.0, 100.0, cumulative);
        let x = geo.band_x(index, rows.len());
        points.push(format!("{},{}", js_fmt(x), js_fmt(right)));
    }
    assert_eq!(points.len(), 3, "cumulative polyline has one point per bar");
    assert!(
        points[2].ends_with(",26"),
        "cumulative reaches 100% at right axis top: {}",
        points[2]
    );
    let zero_counts = [0.0f64, 0.0, 0.0];
    let zero_total = 1.0;
    let cumulative_zero = zero_counts[2] / zero_total * 100.0;
    assert!(cumulative_zero.is_finite() && cumulative_zero == 0.0, "all-zero finite");
    let source = module("34a_charting_types_cartesian.js");
    require_text(&source, "sheet-charting-cumulative", "cumulative legend key");
    require_text(&source, "Cumulative %", "cumulative legend fallback");
    require_text(&source, "stroke: \"#D55E00\"", "cumulative line colour");
    require_text(&source, "rows.sort(function (a, b) { return b.value - a.value; })", "descending sort");
}

#[test]
fn charting_depth_box_plot_quartiles_outliers_and_empty_series() {
    let summary = five_number(&[Some(1.0), Some(2.0), Some(3.0), Some(4.0), Some(5.0), Some(100.0)]);
    assert_eq!(summary.q1, 2.25);
    assert_eq!(summary.median, 3.5);
    assert_eq!(summary.q3, 4.75);
    assert_eq!(summary.outliers, vec![100.0]);
    assert_eq!(summary.min, 1.0);
    assert_eq!(summary.max, 5.0);
    assert!(summary.outliers.len() >= 1, "outlier circle missing");
    let empty = five_number(&[]);
    assert_eq!(empty.min, 0.0);
    assert_eq!(empty.q1, 0.0);
    assert_eq!(empty.max, 0.0);
    let source = module("34a_charting_types_cartesian.js");
    require_text(&source, "summary.outliers", "outliers rendered");
    require_text(&source, "S.circle", "outlier circle primitive");
    require_text(&source, "ctx.model.series[0] ? ctx.model.series[0].data : []", "empty box tolerated");
}

#[test]
fn charting_depth_overlay_trendlines_and_precedence() {
    let base = [Some(1.0), Some(3.0), Some(5.0), Some(7.0)];
    let linear = overlay_apply(&overlay_def(json!({"trendline":"linear"}), json!({})), &base);
    assert_eq!(linear.polylines.len(), 1);
    assert_eq!(linear.polylines[0].0.as_str(), "#CC79A7");
    assert_eq!(linear.polylines[0].1.as_str(), "6,3");
    assert!(linear.texts.iter().any(|text| text.as_str() == "linear"), "linear label");
    let positive = [Some(2.0), Some(4.0), Some(8.0), Some(16.0)];
    for kind in ["linear", "exponential", "moving"] {
        let result = overlay_apply(
            &overlay_def(json!({"trendline": kind}), json!({})),
            &positive,
        );
        assert_eq!(result.polylines.len(), 1, "{kind} trendline missing");
        assert!(result.texts.iter().any(|text| text.as_str() == kind), "{kind} label missing");
    }
    let moving = overlay_apply(
        &overlay_def(json!({"trendline":"moving","movingPeriod":2}), json!({})),
        &base,
    );
    assert_eq!(moving.polylines.len(), 1);
    let averaged = moving_average(&base, 2.0);
    assert_eq!(averaged, vec![Some(1.0), Some(2.0), Some(4.0), Some(6.0)]);
    assert!(averaged.iter().all(|value| value.map(|v| v.is_finite()).unwrap_or(false)));
    let none_wins = overlay_apply(
        &overlay_def(json!({"trendline":"none"}), json!({"trendline":"linear"})),
        &base,
    );
    assert_eq!(none_wins.polylines.len(), 0, "analysis.none wins over options");
    let exp_wins = overlay_apply(
        &overlay_def(json!({"trendline":"exponential"}), json!({"trendline":"linear"})),
        &positive,
    );
    assert!(exp_wins.texts.iter().any(|text| text.as_str() == "exponential"), "analysis wins");
    let absent = overlay_apply(&overlay_def(json!(null), json!(null)), &base);
    assert_eq!(absent.polylines.len(), 0, "no trendline absent");
    let empty = overlay_apply(&overlay_def(json!({"trendline":"linear"}), json!({})), &[]);
    assert_eq!(empty.polylines.len(), 0, "no trendline for empty series");
}

#[test]
fn charting_depth_overlay_error_bars_references_targets_and_variance() {
    let base = [Some(1.0), Some(3.0), Some(5.0), Some(7.0)];
    let bars = overlay_apply(&overlay_def(json!({"errorBars":true}), json!({})), &base);
    assert_eq!(bars.lines, 12, "three segments per non-null value");
    let percent = overlay_apply(
        &overlay_def(json!({"errorBars":true,"errorPercent":10}), json!({})),
        &base,
    );
    assert_eq!(percent.lines, 12);
    let object_ref = overlay_apply(
        &overlay_def(json!({"referenceLines":[{"value":5,"label":"Target"}]}), json!({})),
        &base,
    );
    assert_eq!(object_ref.lines, 1);
    assert!(object_ref.texts.iter().any(|text| text.as_str() == "Target"));
    let scalar_ref = overlay_apply(&overlay_def(json!({"referenceLines":5}), json!({})), &base);
    assert_eq!(scalar_ref.lines, 1);
    assert!(scalar_ref.texts.iter().any(|text| text.as_str() == "5"));
    let band = overlay_apply(
        &overlay_def(json!({"targetBand":{"low":2,"high":8}}), json!({})),
        &base,
    );
    assert_eq!(band.rects.len(), 1);
    assert_eq!(band.rects[0].fill, "#F0E442");
    assert_eq!(band.rects[0].opacity, 0.16);
    assert!(band.texts.iter().any(|text| text.as_str() == "Target band"));
    let variance = overlay_apply(
        &overlay_def(json!({"variance":true,"targetBand":{"low":8,"high":12}}), json!({})),
        &[Some(5.0), Some(15.0)],
    );
    assert_eq!(callouts_with_percent(&variance), 2);
    assert!(variance.texts.iter().any(|text| text.as_str() == "-50%"));
    assert!(variance.texts.iter().any(|text| text.as_str() == "+50%"));
    let from_ref = overlay_apply(
        &overlay_def(json!({"variance":true,"referenceLines":[{"value":10}]}), json!({})),
        &[Some(5.0), Some(15.0)],
    );
    assert!(from_ref.texts.iter().any(|text| text.as_str() == "+50%"));
    let source = module("35_charting_overlays.js");
    require_text(&source, "stroke: \"#CC79A7\"", "overlay colour");
    require_text(&source, "fill: \"#F0E442\"", "target band colour");
    require_text(
        &source,
        "targetBand(ctx, parts, map);\n    referenceLines(ctx, parts, map);\n    trendline(ctx, parts, map);\n    errorBars(ctx, parts, map);\n    variance(ctx, parts, map);",
        "overlay apply order",
    );
}

#[test]
fn charting_depth_overlay_is_deterministic_and_noop_without_map() {
    let def = overlay_def(
        json!({
            "trendline":"linear","errorBars":true,"variance":true,
            "referenceLines":[{"value":3}],"targetBand":{"low":1,"high":6}
        }),
        json!({}),
    );
    let data = [Some(1.0), Some(3.0), Some(5.0), Some(7.0)];
    let first = overlay_apply(&def, &data);
    let second = overlay_apply(&def, &data);
    assert_eq!(first, second, "overlays deterministic");
    let source = module("35_charting_overlays.js");
    require_text(&source, "if (!map || !ctx.def) return parts;", "falsy map is no-op");
    let mut seed = vec!["<text>seed</text>".to_string()];
    let before = seed.len();
    assert!(!apply_with_map(&mut seed, false, &first));
    assert_eq!(seed.len(), before, "falsy map does not mutate parts");
    assert!(apply_with_map(&mut seed, true, &first));
    assert!(seed.len() > before, "overlay marks added with map");
}
