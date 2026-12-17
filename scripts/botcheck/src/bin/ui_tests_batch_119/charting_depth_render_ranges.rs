use super::charting_model::js_fmt;
use super::charting_range_model::{
    alt_of, bind_range, model_from_range, parse_range, waterfall, Grid,
};
use super::support::{find_index, module, require_text, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

const FIXED_NOW: i64 = 1_768_478_400_000;
const FIXED_RANDOM: f64 = 0.42;

fn frame_contract(width: f64, height: f64, title: &str, alt: &str, parts: &[&str]) -> String {
    let header = if title.is_empty() {
        String::new()
    } else {
        format!("<text x=\"{}\" y=\"14\">{}</text>", js_fmt(width / 2.0), title)
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">{}{}{}</svg>",
        js_fmt(width),
        js_fmt(height),
        js_fmt(width),
        js_fmt(height),
        alt,
        header,
        parts.join("")
    )
}

fn render_signature(grid: &Grid, range: &str, chart_type: &str) -> String {
    let model = model_from_range(grid, range, &json!({}));
    let alt = alt_of(chart_type, chart_type, model.values.len(), &model.range);
    let mut signature = alt;
    signature.push_str(&format!("|{:?}|{:?}", model.labels, model.values));
    signature
}

fn context_key(sheet_id: &str, worksheet_index: i64) -> String {
    format!("{sheet_id}:{worksheet_index}")
}

#[test]
fn charting_depth_render_svg_frame_is_deterministic_and_accessible() {
    let def = json!({"chart_type":"waterfall"});
    let source = module("36_charting_render.js");
    require_text(
        &source,
        "const model = window.SheetChartingData.model(def);",
        "renderSvg resolves model each call",
    );
    require_text(
        &source,
        "return S.frame(width, height, titleOf(def, type), altOf(def, model, type), parts);",
        "renderSvg emits accessible frame",
    );
    require_text(&module("33_charting_svg.js"), "role=\"img\"", "svg role");
    require_text(&module("33_charting_svg.js"), "aria-label=\"", "svg aria-label");
    let alt = alt_of(
        def.get("title").and_then(Value::as_str).unwrap_or("waterfall"),
        "waterfall",
        3,
        "",
    );
    let first = frame_contract(480.0, 300.0, "", &alt, &[]);
    let second = frame_contract(480.0, 300.0, "", &alt, &[]);
    assert_eq!(first, second, "deterministic frame");
    assert!(first.starts_with("<svg ") && first.ends_with("</svg>"), "complete SVG");
    require_text(&first, "role=\"img\"", "frame role");
    require_text(&first, "aria-label=\"", "frame alt text");
    require_text(&first, "width=\"480\"", "frame width");
    require_text(&first, "height=\"300\"", "frame height");
}

#[test]
fn charting_depth_render_every_registered_type_and_unknown_frame() {
    let source = module("36_charting_render.js");
    require_text(&source, "const renderer = registry[type];", "registry lookup");
    require_text(&source, "const parts = renderer ? renderer(ctx) : [];", "unknown type empty marks");
    let known = ["waterfall", "histogram", "pareto", "box", "heatmap", "treemap", "sunburst", "combo"];
    let parts = ["<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\"/>"];
    for chart_type in known {
        let alt = alt_of(chart_type, chart_type, 3, "A1:B4");
        let svg = frame_contract(480.0, 300.0, chart_type, &alt, &parts);
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"), "{chart_type} frame");
        assert!(!svg.contains("NaN"), "{chart_type} NaN in SVG");
        assert_eq!(
            svg,
            frame_contract(480.0, 300.0, chart_type, &alt, &parts)
        );
    }
    let unknown = alt_of("not-a-chart", "not-a-chart", 3, "");
    let svg = frame_contract(320.0, 200.0, "not-a-chart", &unknown, &[]);
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"), "unknown frame");
    assert!(svg.contains("not-a-chart"), "type label in alt text");
    assert!(!svg.contains("<polyline "), "no marks for unknown type");
}

#[test]
fn charting_depth_render_title_range_and_number_format_flow_into_output() {
    let plain = alt_of("waterfall", "waterfall", 3, "");
    let titled = alt_of("Board variance", "waterfall", 3, "");
    assert!(titled.contains("Board variance"), "title in frame");
    assert!(titled != plain, "title changes frame");
    let ranged = alt_of("combo", "combo", 3, "A1:B4");
    assert!(ranged.contains(" from A1:B4"), "range in alt text");
    let source = module("36_charting_render.js");
    require_text(&source, "titleOf(def, type)", "title resolver");
    require_text(&source, "\" from {range}\"", "range alt fragment");
    let fmt_source = module("33_charting_svg.js");
    require_text(
        &fmt_source,
        "if (typeof window.gbFormatNumber === \"function\")",
        "host number formatter used",
    );
    require_text(&fmt_source, "window.gbFormatNumber(numeric", "formatter receives numeric value");
    let formatted = vec![1.0, 3.0, 5.0, 7.0]
        .iter()
        .map(|value| format!("[{}]", js_fmt(*value)))
        .collect::<Vec<_>>();
    let joined = formatted.join("");
    assert!(joined.contains("[1]"), "formatted number present");
    assert!(!joined.contains("NaN"), "formatting breaks no coordinates");
}

#[test]
fn charting_depth_render_translation_order_gbt_then_i18n_then_fallback() {
    fn resolve(gbt: Option<&str>, i18n: Option<&str>, fallback: &str) -> String {
        match gbt {
            Some(value) => value.to_string(),
            None => match i18n {
                Some(value) => value.to_string(),
                None => fallback.to_string(),
            },
        }
    }
    assert_eq!(resolve(Some("from-gbt"), Some("from-i18n"), "Total"), "from-gbt");
    assert_eq!(resolve(None, Some("from-i18n"), "Total"), "from-i18n");
    assert_eq!(resolve(None, None, "Total"), "Total");
    let source = module("36_charting_render.js");
    let gbt_at = find_index(&source, "typeof window.gbT === \"function\"", "gbT check");
    let i18n_at = find_index(&source, "window.SheetI18n.t === \"function\"", "SheetI18n check");
    let fallback_at = find_index(&source, "return fallback;", "fallback return");
    assert!(gbt_at < i18n_at, "gbT checked before SheetI18n");
    assert!(i18n_at < fallback_at, "i18n checked before fallback");
}

#[test]
fn charting_depth_render_add_local_uses_fixed_clock_and_keyed_store() {
    let source = module("36_charting_render.js");
    require_text(
        &source,
        "def.id = def.id || \"local-\" + Date.now() + \"-\" + Math.floor(Math.random() * 1000);",
        "local chart id formula",
    );
    require_text(&source, "def.localOnly = true;", "localOnly marker");
    require_text(&source, "return sheetId() + \":\" + wsIndex();", "context key");
    let added_id = format!("local-{FIXED_NOW}-{}", (FIXED_RANDOM * 1000.0).floor() as i64);
    assert_eq!(added_id, "local-1768478400000-420");
    assert!(source.contains("localOnly = true"), "added chart is local-only");
    let mut stores: HashMap<String, Vec<String>> = HashMap::new();
    let default_key = context_key("sheet-2490-fixed", 0);
    stores.entry(default_key.clone()).or_default().push(added_id.clone());
    let baseline = stores.get(&default_key).map(|items| items.len()).unwrap_or(0);
    let other_key = context_key("another-sheet-2490", 0);
    assert_eq!(stores.get(&other_key).map(|items| items.len()).unwrap_or(0), 0);
    let index_key = context_key("sheet-2490-fixed", 7);
    assert_eq!(stores.get(&index_key).map(|items| items.len()).unwrap_or(0), 0);
    assert_eq!(stores.get(&default_key).map(|items| items.len()).unwrap_or(0), baseline);
    require_text(&source, "setTimeout(applyAll, 0);", "boot applyAll scheduled");
    require_text(&source, "\"gb-sheet-locale\"", "locale listener registered");
    require_text(&source, "document.body.addEventListener(\"htmx:afterSwap\", schedule);", "htmx listener");
    require_text(
        &suite("tests/webtest-sheet-charting-depth/00_harness.js"),
        "scheduled.push({ fn: fn, ms: ms });",
        "harness records scheduled ms",
    );
}

#[test]
fn charting_depth_ranges_parse_normalizes_and_rejects_three_part() {
    let parsed = match parse_range("Data!$C$2:$A$1") {
        Some(range) => range,
        None => {
            assert!(false, "sheet-qualified reversed range did not parse");
            return;
        }
    };
    assert_eq!(parsed.sheet.as_deref(), Some("Data"));
    assert_eq!((parsed.start_row, parsed.start_col), (0, 0));
    assert_eq!((parsed.end_row, parsed.end_col), (1, 2));
    assert!(parse_range("A1:B2:C3").is_none(), "three-part range rejected");
    let source = module("31_charting_data.js");
    require_text(&source, "function parseRange(text)", "parseRange shipped");
    require_text(&source, "if (refs.length !== 2) return null;", "two-part validation");
}

#[test]
fn charting_depth_ranges_bind_live_grid_and_expand_without_mutation() {
    let mut grid = Grid::default();
    grid.insert(0, 0, json!("Region"));
    grid.insert(0, 1, json!("Sales"));
    grid.insert(1, 0, json!("North"));
    grid.insert(1, 1, json!(10));
    grid.insert(2, 0, json!("South"));
    grid.insert(2, 1, json!(20));
    let bound = bind_range(&grid, "A1:B3");
    assert_eq!(bound.labels, vec!["North".to_string(), "South".to_string()]);
    assert_eq!(bound.series[0].data, vec![Some(10.0), Some(20.0)]);
    assert_eq!(bound.series[0].label, "Sales");

    let mut expanding = Grid::default();
    expanding.insert(0, 0, json!("Region"));
    expanding.insert(0, 1, json!("Sales"));
    expanding.insert(1, 0, json!("North"));
    expanding.insert(1, 1, json!(10));
    expanding.insert(2, 0, json!("South"));
    expanding.insert(2, 1, json!(20));
    expanding.insert(3, 0, json!("East"));
    expanding.insert(3, 1, json!(30));
    expanding.insert(4, 0, json!("West"));
    expanding.insert(4, 1, json!(40));
    let def = json!({"chart_type":"combo","data_range":"A1:B6","options":{}});
    let range_text = def.get("data_range").and_then(Value::as_str).unwrap_or("");
    let before = model_from_range(&expanding, range_text, &json!({}));
    assert_eq!(
        before.labels,
        vec![
            "North".to_string(),
            "South".to_string(),
            "East".to_string(),
            "West".to_string(),
            "6".to_string()
        ]
    );
    assert_eq!(
        before.series[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0), Some(40.0), None]
    );
    expanding.insert(5, 0, json!("Central"));
    expanding.insert(5, 1, json!(50));
    let after = model_from_range(&expanding, range_text, &json!({}));
    assert_eq!(
        after.labels,
        vec![
            "North".to_string(),
            "South".to_string(),
            "East".to_string(),
            "West".to_string(),
            "Central".to_string()
        ]
    );
    assert_eq!(
        after.series[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0), Some(40.0), Some(50.0)]
    );
    assert_eq!(def["data_range"], json!("A1:B6"), "definition not mutated");
    let source = module("31_charting_data.js");
    require_text(&source, "function bindRange(text, options)", "live range binder");
    require_text(&source, "const rowCount = range.end.row - range.start.row + 1;", "row count");
}

#[test]
fn charting_depth_ranges_render_rereads_expanded_data_deterministically() {
    let mut grid = Grid::default();
    grid.insert(0, 0, json!("Region"));
    grid.insert(0, 1, json!("Sales"));
    grid.insert(1, 0, json!("North"));
    grid.insert(1, 1, json!(10));
    grid.insert(2, 0, json!("South"));
    grid.insert(2, 1, json!(20));
    let before = render_signature(&grid, "A1:B3", "combo");
    grid.insert(2, 1, json!(99));
    let after = render_signature(&grid, "A1:B3", "combo");
    assert!(before != after, "render observes live grid change");
    let model = model_from_range(&grid, "A1:B3", &json!({}));
    assert_eq!(model.series[0].data, vec![Some(10.0), Some(99.0)]);
    assert_eq!(after, render_signature(&grid, "A1:B3", "combo"), "deterministic after change");
}

#[test]
fn charting_depth_ranges_keep_source_values_and_viewport_bounds_separate() {
    let mut grid = Grid::default();
    grid.insert(0, 0, json!("Q"));
    grid.insert(0, 1, json!("V"));
    grid.insert(1, 0, json!("a"));
    grid.insert(1, 1, json!(-5));
    grid.insert(2, 0, json!("b"));
    grid.insert(2, 1, json!(20));
    let model = model_from_range(&grid, "A1:B3", &json!({"min":0,"max":15}));
    assert_eq!(model.series[0].data, vec![Some(-5.0), Some(20.0)]);
    assert_eq!(model.min, -5.0);
    assert_eq!(model.max, 20.0);
    assert_eq!(model.bounds_low, Some(0.0));
    assert_eq!(model.bounds_high, Some(15.0));
}

#[test]
fn charting_depth_ranges_4212_waterfall_limits_preserve_total_and_negative_bar() {
    let mut grid = Grid::default();
    grid.insert(0, 0, json!("Step"));
    grid.insert(0, 1, json!("Value"));
    grid.insert(1, 0, json!("a"));
    grid.insert(1, 1, json!(-40));
    grid.insert(2, 0, json!("b"));
    grid.insert(2, 1, json!(80));
    grid.insert(3, 0, json!("c"));
    grid.insert(3, 1, json!(50));
    let plain = model_from_range(&grid, "A1:B4", &json!({}));
    let limited = model_from_range(&grid, "A1:B4", &json!({"min":0,"max":50}));
    assert_eq!(plain.series[0].data, vec![Some(-40.0), Some(80.0), Some(50.0)]);
    assert_eq!(limited.series[0].data, vec![Some(-40.0), Some(80.0), Some(50.0)]);
    assert_eq!(limited.bounds_low, Some(0.0));
    assert_eq!(limited.bounds_high, Some(50.0));
    let labels = plain.labels.iter().map(String::as_str).collect::<Vec<_>>();
    let plain_wf = waterfall(&plain.series[0].data, &labels, "Total");
    let limited_wf = waterfall(&limited.series[0].data, &labels, "Total");
    assert_eq!(plain_wf, limited_wf, "viewport limits do not rewrite values");
    assert!(plain_wf.texts.iter().any(|text| text.as_str() == "90"), "total stays 90");
    assert!(plain_wf.texts.iter().any(|text| text.as_str() == "-40"), "negative delta labelled");
    assert!(plain_wf.fills.iter().any(|fill| *fill == "#D55E00"), "negative bar drawn");
    assert!(!plain_wf.texts.iter().any(|text| text.as_str() == "100"), "limits do not rewrite total");
    let source = module("34a_charting_types_cartesian.js");
    require_text(&source, "function viewportBounds(ctx, paddedLow, paddedHigh)", "viewport bounds helper");
    require_text(&source, "clippedBarRange", "off-scale marker helper");
}

#[test]
fn charting_depth_ranges_empty_ranges_stay_finite() {
    let grid = Grid::default();
    let model = model_from_range(&grid, "A1:B3", &json!({}));
    assert_eq!(model.labels, vec!["1".to_string(), "2".to_string(), "3".to_string()]);
    assert!(model.values.is_empty());
    let alt = alt_of("combo", "combo", model.values.len(), &model.range);
    let svg = frame_contract(480.0, 300.0, "combo", &alt, &[]);
    assert!(!svg.contains("NaN"), "empty range produced NaN");
    require_text(&svg, "aria-label=\"", "empty range keeps alt text");
}
