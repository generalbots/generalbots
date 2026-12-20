//! Rust port of botui/ui/suite/tests/webtest-slides-chart/10_chart.js
//! (style/colour/format assertions) plus the shipped style module contract.
use super::support::{assert_close, forbid_match, require_all, require_match, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};
const STYLE_MODULE: &str = "slides/modules/76_charts_style.js";
const PATTERNS: &[&str] = &["solid", "diagonal", "dots", "grid", "cross", "horizontal"];
fn style_source() -> String {
    suite(STYLE_MODULE)
}

fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn tokens(theme: &Value) -> Value {
    match theme.get("flat") {
        Some(flat) if theme.is_object() => flat.clone(),
        _ => json!({}),
    }
}

fn palette_from_flat(flat: &Value) -> Vec<String> {
    (1..=6)
        .filter_map(|n| flat.get(format!("color.accent{n}")).and_then(|v| v.as_str()))
        .filter(|color| !color.is_empty())
        .map(|color| color.to_string())
        .collect()
}

fn palette(theme: &Value) -> Vec<String> {
    palette_from_flat(&tokens(theme))
}

fn palette_with_master(theme: &Value, master: Option<&Value>, seen: &[Value]) -> Vec<String> {
    let flat = tokens(theme);
    let mut colors = palette_from_flat(&flat);
    let accent_empty = flat.get("color.accent1").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true);
    if accent_empty {
        if let Some(master_theme) = master {
            if !seen.iter().any(|item| item == master_theme) {
                let mut next_seen = seen.to_vec();
                next_seen.push(theme.clone());
                next_seen.push(master_theme.clone());
                colors = palette_with_master(master_theme, None, &next_seen);
            }
        }
    }
    colors
}

fn parse_color(value: Option<&Value>) -> Option<Vec<u32>> {
    let text = js_string(value).trim().to_string();
    let hex_rx = match Regex::new(r"(?i)^#([0-9a-f]{3}|[0-9a-f]{6})$") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    if let Some(caps) = hex_rx.captures(&text) {
        let mut group = caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
        if group.len() == 3 {
            let chars: Vec<char> = group.chars().collect();
            group = format!("{}{}{}{}{}{}", chars[0], chars[0], chars[1], chars[1], chars[2], chars[2]);
        }
        let r = u32::from_str_radix(&group[0..2], 16).ok()?;
        let g = u32::from_str_radix(&group[2..4], 16).ok()?;
        let b = u32::from_str_radix(&group[4..6], 16).ok()?;
        return Some(vec![r, g, b]);
    }
    let rgb_rx = match Regex::new(r"(?i)rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    let caps = rgb_rx.captures(&text)?;
    let mut out = Vec::new();
    for index in 1..=3 {
        let part = caps.get(index).map(|m| m.as_str()).unwrap_or("0");
        out.push(part.parse::<u32>().ok()?);
    }
    Some(out)
}

fn luminance(rgb: &[f64]) -> f64 {
    let channels: Vec<f64> = rgb
        .iter()
        .map(|channel| {
            let value = channel / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
        .collect();
    0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}

fn contrast(foreground: &str, background: &str) -> f64 {
    let fg = parse_color(Some(&json!(foreground))).unwrap_or_else(|| vec![0, 0, 0]);
    let bg = parse_color(Some(&json!(background))).unwrap_or_else(|| vec![255, 255, 255]);
    let a = luminance(&fg.iter().map(|v| *v as f64).collect::<Vec<f64>>());
    let b = luminance(&bg.iter().map(|v| *v as f64).collect::<Vec<f64>>());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn series_color(chart: &Value, index: usize, theme: &Value) -> Option<String> {
    if let Some(color) = chart
        .get("series")
        .and_then(|v| v.get(index))
        .and_then(|s| s.get("color"))
        .and_then(|v| v.as_str())
    {
        if !color.is_empty() {
            return Some(color.to_string());
        }
    }
    let colors = palette(theme);
    if colors.is_empty() {
        return None;
    }
    colors.get(index % colors.len()).cloned()
}

fn series_pattern(chart: &Value, index: usize) -> String {
    let safe = chart
        .get("a11y")
        .and_then(|a| a.get("colorBlindSafe"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if safe {
        PATTERNS[index % PATTERNS.len()].to_string()
    } else {
        "solid".to_string()
    }
}

fn fill_descriptor(chart: &Value, index: usize, theme: &Value) -> Value {
    let fill = series_color(chart, index, theme);
    let pattern = series_pattern(chart, index);
    let mut object = serde_json::Map::new();
    if let Some(color) = fill {
        object.insert("fill".to_string(), json!(color));
    }
    object.insert("pattern".to_string(), json!(pattern));
    if pattern != "solid" {
        object.insert("patternId".to_string(), json!(format!("gbch-pat-{pattern}")));
    }
    Value::Object(object)
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn format_number(value: f64, format: &str) -> String {
    if format == "0%" {
        return format!("{}%", js_round(value * 100.0) as i64);
    }
    if format == "currency" {
        return format!("${value:.2}");
    }
    if format == "0.0" {
        return format!("{value:.1}");
    }
    let rounded = js_round(value) as i64;
    let text = rounded.abs().to_string();
    let mut parts: Vec<String> = Vec::new();
    let mut rest = text.as_str();
    while rest.len() > 3 {
        let split = rest.len() - 3;
        parts.insert(0, rest[split..].to_string());
        rest = &rest[..split];
    }
    parts.insert(0, rest.to_string());
    let sign = if rounded < 0 { "-" } else { "" };
    format!("{sign}{}", parts.join(","))
}

fn pattern_mark(name: &str, color: &str) -> Value {
    if name == "diagonal" {
        return json!({ "tag": "path", "attrs": { "d": "M0 8 L8 0", "stroke": color, "stroke-width": 2 }, "children": [] });
    }
    if name == "horizontal" {
        return json!({ "tag": "path", "attrs": { "d": "M0 4 H8", "stroke": color, "stroke-width": 2 }, "children": [] });
    }
    if name == "cross" {
        return json!({ "tag": "path", "attrs": { "d": "M0 4 H8 M4 0 V8", "stroke": color, "stroke-width": 2 }, "children": [] });
    }
    if name == "grid" {
        return json!({ "tag": "rect", "attrs": { "x": 1, "y": 1, "width": 6, "height": 6, "fill": "none", "stroke": color, "stroke-width": 2 }, "children": [] });
    }
    json!({ "tag": "circle", "attrs": { "cx": 4, "cy": 4, "r": 1.6, "fill": color }, "children": [] })
}

fn pattern_defs(chart: &Value, theme: &Value) -> Vec<Value> {
    let safe = chart
        .get("a11y")
        .and_then(|a| a.get("colorBlindSafe"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !safe {
        return Vec::new();
    }
    PATTERNS
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let color = series_color(chart, index, theme).unwrap_or_default();
            json!({
                "tag": "pattern",
                "attrs": {
                    "id": format!("gbch-pat-{name}"),
                    "width": 8, "height": 8, "patternUnits": "userSpaceOnUse"
                },
                "children": [
                    { "tag": "rect", "attrs": { "width": 8, "height": 8, "fill": "none" }, "children": [] },
                    pattern_mark(name, &color)
                ]
            })
        })
        .collect()
}

fn contrast_warnings(chart: &Value, theme: &Value, background: &str) -> Vec<Value> {
    let check = chart
        .get("a11y")
        .and_then(|a| a.get("contrastCheck"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !check {
        return Vec::new();
    }
    let series = chart.get("series").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (index, item) in series.iter().enumerate() {
        let color = series_color(chart, index, theme).unwrap_or_default();
        let ratio = contrast(&color, background);
        if ratio < 3.0 {
            out.push(json!({
                "seriesIndex": index,
                "name": js_string(item.get("name")),
                "color": color,
                "ratio": ratio,
                "low": true
            }));
        }
    }
    out
}

#[test]
fn tokens_returns_same_flat_palette_for_fixed_theme() {
    let flat = json!({ "color.accent1": "#111111", "font.major": "Georgia" });
    let theme = json!({ "flat": flat });
    assert_eq!(tokens(&theme), flat, "tokens() did not return theme.flat");
    assert_eq!(tokens(&theme), tokens(&theme), "tokens() not stable");
    require_all(
        &style_source(),
        &[
            "function tokens(theme) {",
            "if (!theme || !theme.flat) return {};",
            "return theme.flat;",
        ],
        "tokens identity source contract",
    );
}

#[test]
fn tokens_returns_empty_for_null_and_flatless_themes() {
    assert_eq!(tokens(&json!(null)), json!({}), "null theme did not yield {{}}");
    assert_eq!(tokens(&json!({})), json!({}), "flatless theme did not yield {{}}");
}

#[test]
fn parse_color_returns_deterministic_rgb_for_short_and_long_hex() {
    assert_eq!(parse_color(Some(&json!("#abc"))), Some(vec![170, 187, 204]), "short hex wrong");
    assert_eq!(parse_color(Some(&json!("#AABBCC"))), Some(vec![170, 187, 204]), "uppercase hex wrong");
    assert_eq!(parse_color(Some(&json!("#aabbcc"))), Some(vec![170, 187, 204]), "long hex wrong");
    assert_eq!(parse_color(Some(&json!("#abc"))), parse_color(Some(&json!("#abc"))), "parseColor not deterministic");
}

#[test]
fn parse_color_parses_rgb_and_rgba() {
    assert_eq!(parse_color(Some(&json!("rgb(1, 2, 3)"))), Some(vec![1, 2, 3]), "rgb wrong");
    assert_eq!(parse_color(Some(&json!("rgba(10,20,30,0.5)"))), Some(vec![10, 20, 30]), "rgba wrong");
    require_text(
        &style_source(),
        "var rgb = /rgba?\\(\\s*(\\d+)[,\\s]+(\\d+)[,\\s]+(\\d+)/i.exec(text);",
        "rgb/rgba parser source",
    );
}

#[test]
fn parse_color_returns_null_for_invalid_input() {
    assert_eq!(parse_color(Some(&json!("nonsense"))), None, "junk did not return null");
    assert_eq!(parse_color(Some(&json!(""))), None, "empty string did not return null");
    assert_eq!(parse_color(Some(&json!(null))), None, "null did not return null");
}

#[test]
fn luminance_white_gt_black_and_deterministic() {
    let white = luminance(&[255.0, 255.0, 255.0]);
    let black = luminance(&[0.0, 0.0, 0.0]);
    assert!(white > black, "white must be brighter than black");
    assert_close(white, 1.0, 1e-9, "white luminance");
    assert_close(black, 0.0, 1e-9, "black luminance");
    assert_eq!(luminance(&[128.0, 128.0, 128.0]), luminance(&[128.0, 128.0, 128.0]), "luminance not deterministic");
}

#[test]
fn contrast_and_palette_fallbacks_are_deterministic() {
    assert!(contrast("#000000", "#ffffff") >= 20.0, "black/white contrast too low");
    let fallback = palette(&json!({}));
    assert!(fallback.is_empty(), "fallback palette should be empty without DOM");
    assert_eq!(fallback, palette(&json!({})), "fallback palette is not deterministic");
    require_all(
        &style_source(),
        &[
            "S.fallbackPalette = function () {",
            "var source = identity();",
            "return source ? source.series() : [];",
            "return colors.length ? colors : S.fallbackPalette();",
        ],
        "empty identity fallback palette source",
    );
}

#[test]
fn palette_reads_accent_tokens_from_fixed_theme() {
    let theme = json!({ "flat": {
        "color.accent1": "#111", "color.accent2": "#222", "color.accent3": "#333"
    } });
    assert_eq!(palette(&theme), vec!["#111", "#222", "#333"], "theme accents ignored");
}

#[test]
fn series_color_honours_per_series_override() {
    let overridden = json!({ "series": [{ "color": "#ff0000" }], "a11y": { "colorBlindSafe": false } });
    assert_eq!(series_color(&overridden, 0, &json!({})), Some("#ff0000".to_string()), "override ignored");
    let themed = json!({ "series": [{}], "a11y": { "colorBlindSafe": false } });
    let theme = json!({ "flat": { "color.accent1": "#abcdef" } });
    assert_eq!(series_color(&themed, 0, &theme), Some("#abcdef".to_string()), "theme colour ignored");
}

#[test]
fn series_pattern_and_fill_descriptor_are_deterministic() {
    let safe = json!({ "series": [{}], "a11y": { "colorBlindSafe": true } });
    let plain = json!({ "series": [{}], "a11y": { "colorBlindSafe": false } });
    assert_eq!(series_pattern(&plain, 0), "solid", "plain series must be solid");
    assert_eq!(series_pattern(&safe, 1), "diagonal", "pattern order wrong");
    assert_eq!(
        fill_descriptor(&plain, 0, &json!({})),
        json!({ "pattern": "solid" }),
        "solid descriptor fallback shape"
    );
    let themed = json!({ "series": [{ "color": "#123456" }], "a11y": { "colorBlindSafe": false } });
    assert_eq!(
        fill_descriptor(&themed, 0, &json!({})),
        json!({ "fill": "#123456", "pattern": "solid" }),
        "solid descriptor wrong"
    );
    let patterned = fill_descriptor(&safe, 1, &json!({}));
    assert_eq!(patterned.get("pattern"), Some(&json!("diagonal")), "pattern missing");
    assert_eq!(patterned.get("patternId"), Some(&json!("gbch-pat-diagonal")), "patternId missing");
}

#[test]
fn format_number_applies_each_format_deterministically() {
    assert_eq!(format_number(1234567.0, "0"), "1,234,567", "grouping wrong");
    assert_eq!(format_number(0.125, "0%"), "13%", "percent wrong");
    assert_eq!(format_number(5.0, "currency"), "$5.00", "currency wrong");
    assert_eq!(format_number(1.2, "0.0"), "1.2", "decimal wrong");
    require_all(
        &style_source(),
        &[
            "if (format === \"0%\") return Math.round(n * 100) + \"%\";",
            "if (format === \"currency\") return \"$\" + n.toFixed(2);",
            "if (format === \"0.0\") return n.toFixed(1);",
        ],
        "formatNumber source contract",
    );
}

#[test]
fn contrast_warnings_flag_low_contrast_and_respect_opt_out() {
    let low = json!({ "series": [{ "color": "#ffffff", "name": "A" }], "a11y": { "contrastCheck": true } });
    let warnings = contrast_warnings(&low, &json!({}), "#ffffff");
    assert_eq!(warnings.len(), 1, "low contrast not flagged");
    assert_eq!(warnings[0].get("seriesIndex"), Some(&json!(0)), "wrong series flagged");
    let off = json!({ "series": [{ "color": "#ffffff" }], "a11y": { "contrastCheck": false } });
    assert_eq!(contrast_warnings(&off, &json!({}), "#ffffff").len(), 0, "opt-out ignored");
}

#[test]
fn pattern_defs_geometry_matches_diagonal_cross_and_solid() {
    let chart = json!({ "series": [{}], "a11y": { "colorBlindSafe": true } });
    let defs = pattern_defs(&chart, &json!({}));
    assert_eq!(defs.len(), 6, "expected six pattern defs");
    let find = |id: &str| -> Option<Value> {
        defs.iter()
            .find(|def| def.pointer("/attrs/id").and_then(|v| v.as_str()) == Some(id))
            .cloned()
    };
    assert_eq!(
        find("gbch-pat-diagonal").and_then(|d| d.pointer("/children/1/attrs/d").cloned()),
        Some(json!("M0 8 L8 0")),
        "diagonal geometry wrong",
    );
    assert_eq!(
        find("gbch-pat-cross").and_then(|d| d.pointer("/children/1/attrs/d").cloned()),
        Some(json!("M0 4 H8 M4 0 V8")),
        "cross geometry wrong",
    );
    assert_eq!(
        find("gbch-pat-solid").and_then(|d| d.pointer("/children/1/tag").cloned()),
        Some(json!("circle")),
        "dots geometry wrong",
    );
    let plain = json!({ "series": [{}], "a11y": { "colorBlindSafe": false } });
    assert_eq!(pattern_defs(&plain, &json!({})).len(), 0, "patterns emitted when off");
}

#[test]
fn static_pattern_mark_is_declared_and_consumed_by_pattern_defs() {
    let source = style_source();
    require_match(&source, r"function\s+patternMark\s*\(", "patternMark declaration missing");
    require_match(&source, r"patternMark\(name,\s*S\.seriesColor", "patternMark not consumed by patternDefs");
    forbid_match(&source, r"fetch\s*\(|XMLHttpRequest", "style module must stay offline");
}

#[test]
fn palette_terminates_when_master_theme_has_no_accents() {
    let cleared = json!({ "id": "theme_default", "flat": { "color.accent1": "" } });
    let colors = palette_with_master(&cleared, Some(&cleared), &[]);
    assert_eq!(colors, palette(&json!({})), "self-referential theme did not fall back");
    require_all(
        &style_source(),
        &[
            "if (!flat[\"color.accent1\"] && typeof window.GBSlidesMasters !== \"undefined\" &&",
            "if (master && (seen || []).indexOf(master) < 0) colors = S.palette(master, (seen || []).concat([theme, master]));",
        ],
        "master palette recursion guard source",
    );
}
