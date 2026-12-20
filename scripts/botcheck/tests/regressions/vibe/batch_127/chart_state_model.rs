//! Pure-Rust model of the shipped slides chart state/linking helpers.
//! Mirrors botui/ui/suite/slides/modules/75_charts_state.js for offline tests.

use super::support::{json_number, suite};
use serde_json::{json, Value};

const STATE_MODULE: &str = "slides/modules/75_charts_state.js";
pub const TYPES: &[&str] = &[
    "column", "bar", "column-stacked", "line", "area", "pie", "donut",
    "scatter", "bubble", "combo", "waterfall",
];
pub const NUMBER_FORMATS: &[&str] = &["0", "0.0", "#,##0", "0%", "currency"];
pub const AXES: &[&str] = &["primary", "secondary"];

pub fn state_source() -> String {
    suite(STATE_MODULE)
}

pub fn js_number(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => {
            if *flag { 1.0 } else { 0.0 }
        }
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                trimmed.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Some(_) => f64::NAN,
    }
}

pub fn js_num(value: Option<&Value>, fallback: f64) -> f64 {
    let n = js_number(value);
    if n.is_finite() { n } else { fallback }
}

pub fn num_float(n: f64, fallback: f64) -> f64 {
    if n.is_finite() { n } else { fallback }
}

fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().map(|v| v != 0.0 && !v.is_nan()).unwrap_or(false),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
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

fn field<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value.and_then(|v| v.get(key))
}

pub fn fresh() -> Value {
    json!({ "version": 1, "charts": {}, "order": [] })
}

fn str_array(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(Some(other)),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn one_of(value: Option<&Value>, allowed: &[&str], fallback: &str) -> String {
    if let Some(Value::String(text)) = value {
        if allowed.iter().any(|item| *item == text) {
            return text.clone();
        }
    }
    fallback.to_string()
}

pub fn normalize(input: &Value) -> Value {
    let empty_input = json!({});
    let raw = if input.is_object() { input } else { &empty_input };
    let categories = str_array(raw.get("categories"));
    let raw_series = match raw.get("series") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut series: Vec<Value> = raw_series
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let empty_item = json!({});
            let source = if item.is_object() { item } else { &empty_item };
            let mut values: Vec<Value> = match source.get("values") {
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|v| json_number(js_num(Some(v), 0.0)))
                    .collect(),
                _ => Vec::new(),
            };
            while values.len() < categories.len() {
                values.push(json!(0));
            }
            let keep = categories.len().max(1);
            values.truncate(keep);
            let id = if js_truthy(source.get("id")) {
                js_string(source.get("id"))
            } else {
                format!("s{}", index + 1)
            };
            let name = match source.get("name") {
                None | Some(Value::Null) => String::new(),
                value => js_string(value),
            };
            let color = if js_truthy(source.get("color")) {
                js_string(source.get("color"))
            } else {
                String::new()
            };
            json!({
                "id": id,
                "name": name,
                "values": values,
                "color": color,
                "axis": one_of(source.get("axis"), AXES, "primary"),
            })
        })
        .collect();
    if series.is_empty() {
        let zeros: Vec<Value> = categories.iter().map(|_| json!(0)).collect();
        series.push(json!({
            "id": "s1", "name": "Series 1", "values": zeros, "color": "", "axis": "primary"
        }));
    }
    let options = match raw.get("options") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    let a11y = match raw.get("a11y") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    let link = match raw.get("link") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    let axis_titles = match raw.get("axisTitles") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    let id = if js_truthy(raw.get("id")) { js_string(raw.get("id")) } else { String::new() };
    let title = match raw.get("title") {
        None | Some(Value::Null) => String::new(),
        value => js_string(value),
    };
    let axis_title = |key: &str| match axis_titles.get(key) {
        None => String::new(),
        Some(value) => js_string(Some(value)),
    };
    let option_flag = |key: &str| matches!(options.get(key), Some(Value::Bool(true)));
    let hole = js_num(options.get("holeSize"), 0.55).min(0.85).max(0.15);
    let combo_secondary = !matches!(options.get("comboSecondary"), Some(Value::Bool(false)));
    let alt_text = match a11y.get("altText") {
        None => String::new(),
        Some(value) => js_string(Some(value)),
    };
    let range = match link.get("range") {
        None => String::new(),
        Some(value) => js_string(Some(value)),
    };
    json!({
        "id": id,
        "slideIndex": json_number(js_num(raw.get("slideIndex"), 0.0)),
        "type": one_of(raw.get("type"), TYPES, "column"),
        "categories": categories,
        "series": series,
        "title": title,
        "legend": !matches!(raw.get("legend"), Some(Value::Bool(false))),
        "dataLabels": matches!(raw.get("dataLabels"), Some(Value::Bool(true))),
        "gridlines": !matches!(raw.get("gridlines"), Some(Value::Bool(false))),
        "numberFormat": one_of(raw.get("numberFormat"), NUMBER_FORMATS, "0"),
        "axisTitles": { "x": axis_title("x"), "y": axis_title("y"), "y2": axis_title("y2") },
        "options": {
            "stacked": option_flag("stacked"),
            "holeSize": json_number(hole),
            "trendline": option_flag("trendline"),
            "errorBars": option_flag("errorBars"),
            "comboSecondary": combo_secondary,
            "bubbleIndex": json_number(js_num(options.get("bubbleIndex"), 2.0))
        },
        "a11y": {
            "altText": alt_text,
            "showDataTable": matches!(a11y.get("showDataTable"), Some(Value::Bool(true))),
            "colorBlindSafe": matches!(a11y.get("colorBlindSafe"), Some(Value::Bool(true))),
            "contrastCheck": !matches!(a11y.get("contrastCheck"), Some(Value::Bool(false)))
        },
        "link": {
            "range": range,
            "refreshOnOpen": matches!(link.get("refreshOnOpen"), Some(Value::Bool(true))),
            "lastRefreshed": json_number(js_num(link.get("lastRefreshed"), 0.0)),
            "stale": matches!(link.get("stale"), Some(Value::Bool(true)))
        },
        "createdAt": json_number(js_num(raw.get("createdAt"), 0.0)),
        "updatedAt": json_number(js_num(raw.get("updatedAt"), 0.0))
    })
}

pub fn serialize(def: &Value) -> String {
    serde_json::to_string(&normalize(def)).unwrap_or_default()
}

pub fn deserialize(text: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(parsed) => Some(normalize(&parsed)),
        Err(_) => None,
    }
}

pub fn verify_round_trip(source: &Value, reopened: &Value) -> (bool, Vec<(String, bool)>) {
    let mut checks: Vec<(String, bool)> = Vec::new();
    let check = |checks: &mut Vec<(String, bool)>, name: String, ok: bool| {
        checks.push((name, ok));
    };
    check(
        &mut checks,
        "type".to_string(),
        source.get("type") == reopened.get("type"),
    );
    let source_series = source.get("series").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let reopened_series = reopened.get("series").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    check(
        &mut checks,
        "series-count".to_string(),
        source_series.len() == reopened_series.len(),
    );
    if reopened.is_object() && reopened.get("series").is_some() {
        for (index, series) in source_series.iter().enumerate() {
            let other = reopened_series.get(index);
            let id = js_string(series.get("id"));
            check(
                &mut checks,
                format!("axis-{id}"),
                other.and_then(|o| o.get("axis")) == series.get("axis"),
            );
            check(
                &mut checks,
                format!("values-{id}"),
                other.and_then(|o| o.get("values")) == series.get("values"),
            );
            check(
                &mut checks,
                format!("name-{id}"),
                other.and_then(|o| o.get("name")) == series.get("name"),
            );
        }
        check(
            &mut checks,
            "categories".to_string(),
            reopened.get("categories") == source.get("categories"),
        );
    }
    let pass = checks.iter().all(|(_, ok)| *ok);
    (pass, checks)
}

pub fn self_check() -> (bool, Vec<(String, bool)>) {
    let source = normalize(&json!({
        "type": "combo",
        "categories": ["Q1", "Q2", "Q3", "Q4"],
        "series": [
            { "id": "rev", "name": "Revenue", "values": [10, 20, 15, 30], "axis": "primary" },
            { "id": "margin", "name": "Margin", "values": [2, 4, 3, 6], "axis": "secondary" }
        ],
        "options": { "comboSecondary": true }
    }));
    let reopened = deserialize(&serialize(&source));
    match reopened {
        Some(value) => verify_round_trip(&source, &value),
        None => (false, Vec::new()),
    }
}

pub fn create_in(state: &mut Value, patch: &Value, uid: &mut usize) -> Value {
    let mut def = normalize(patch);
    let needs_id = match def.get("id") {
        Some(Value::String(text)) => text.is_empty(),
        _ => true,
    };
    if needs_id {
        *uid += 1;
        if let Some(map) = def.as_object_mut() {
            map.insert("id".to_string(), json!(format!("chart_{uid}")));
        }
    }
    let id = js_string(def.get("id"));
    if let Some(root) = state.as_object_mut() {
        if !root.get("charts").map(|v| v.is_object()).unwrap_or(false) {
            root.insert("charts".to_string(), json!({}));
        }
        if let Some(map) = root.get_mut("charts").and_then(|v| v.as_object_mut()) {
            map.insert(id.clone(), def.clone());
        }
        if !root.get("order").map(|v| v.is_array()).unwrap_or(false) {
            root.insert("order".to_string(), json!([]));
        }
        if let Some(items) = root.get_mut("order").and_then(|v| v.as_array_mut()) {
            if !items.iter().any(|v| v.as_str() == Some(id.as_str())) {
                items.push(json!(id));
            }
        }
    }
    def
}

pub fn list(state: &Value) -> Vec<Value> {
    let charts = match state.get("charts").and_then(|v| v.as_object()) {
        Some(map) => map,
        None => return Vec::new(),
    };
    let order = match state.get("order").and_then(|v| v.as_array()) {
        Some(items) => items,
        None => return Vec::new(),
    };
    order
        .iter()
        .filter_map(|id| id.as_str().and_then(|key| charts.get(key).cloned()))
        .collect()
}

pub fn for_slide(state: &Value, index: i64) -> Vec<Value> {
    list(state)
        .into_iter()
        .filter(|chart| js_num(chart.get("slideIndex"), 0.0) == index as f64)
        .collect()
}

pub fn get(state: &Value, id: &str) -> Option<Value> {
    state
        .get("charts")
        .and_then(|v| v.get(id))
        .map(normalize)
}

