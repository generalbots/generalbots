//! Pure-Rust model of the shipped slides chart linking helpers.
//! Mirrors botui/ui/suite/slides/modules/80_charts_linking.js.

use super::chart_state_model::{fresh, js_num, normalize};
use super::support::{json_number, suite};
use regex::Regex;
use serde_json::{json, Value};

const LINK_MODULE: &str = "slides/modules/80_charts_linking.js";

pub fn link_source() -> String {
    suite(LINK_MODULE)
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

fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().map(|v| v != 0.0 && !v.is_nan()).unwrap_or(false),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

pub fn col_index(letters: &str) -> usize {
    let mut value = 0usize;
    for byte in letters.to_uppercase().bytes() {
        value = value * 26 + byte.saturating_sub(64) as usize;
    }
    value
}

pub fn parse_range(range: &str) -> Option<Value> {
    let rx = match Regex::new(r"(?i)^([^!]+)!([A-Z]+)(\d+):([A-Z]+)(\d+)$") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    let caps = rx.captures(range.trim())?;
    let sheet = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
    let start_col = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
    let start_row = caps.get(3).map(|m| m.as_str()).unwrap_or("").parse::<i64>().ok()?;
    let end_col = caps.get(4).map(|m| m.as_str()).unwrap_or("").to_string();
    let end_row = caps.get(5).map(|m| m.as_str()).unwrap_or("").parse::<i64>().ok()?;
    Some(json!({
        "sheet": sheet,
        "startCol": col_index(&start_col),
        "startRow": start_row,
        "endCol": col_index(&end_col),
        "endRow": end_row
    }))
}

pub fn valid_range(range: &str) -> bool {
    match parse_range(range) {
        Some(parsed) => {
            let start_col = parsed["startCol"].as_u64().unwrap_or(0);
            let end_col = parsed["endCol"].as_u64().unwrap_or(0);
            let start_row = parsed["startRow"].as_i64().unwrap_or(0);
            let end_row = parsed["endRow"].as_i64().unwrap_or(0);
            end_col >= start_col && end_row >= start_row
        }
        None => false,
    }
}

pub fn get_chart(state: &Value, id: &str) -> Option<Value> {
    let found = state.get("charts").and_then(|charts| charts.get(id))?;
    if !js_truthy(Some(found)) {
        return None;
    }
    Some(normalize(found))
}

pub fn put_chart(state: &mut Value, def: Value) {
    let id = js_string(def.get("id"));
    if let Some(root) = state.as_object_mut() {
        if let Some(charts) = root.get_mut("charts").and_then(|v| v.as_object_mut()) {
            charts.insert(id, def);
        }
    }
}

pub fn update_chart(state: &mut Value, id: &str, patch: &Value) -> Option<Value> {
    let existing = get_chart(state, id)?;
    let mut merged = match existing.as_object().cloned() {
        Some(map) => map,
        None => return None,
    };
    if let Some(patch_map) = patch.as_object() {
        for (key, value) in patch_map {
            if key == "id" || key == "createdAt" {
                continue;
            }
            merged.insert(key.clone(), value.clone());
        }
    }
    if let Some(old) = existing.as_object() {
        if let Some(id_value) = old.get("id") {
            merged.insert("id".to_string(), id_value.clone());
        }
        if let Some(created) = old.get("createdAt") {
            merged.insert("createdAt".to_string(), created.clone());
        }
    }
    let def = normalize(&Value::Object(merged));
    put_chart(state, def.clone());
    Some(def)
}

fn link_state(range: &str, refresh_on_open: bool, stale: bool, last_refreshed: f64) -> Value {
    json!({
        "range": range,
        "refreshOnOpen": refresh_on_open,
        "lastRefreshed": json_number(last_refreshed),
        "stale": stale
    })
}

pub fn set_link(state: &mut Value, id: &str, range: &str, refresh_on_open: bool) -> Option<Value> {
    if get_chart(state, id).is_none() || !valid_range(range) {
        return None;
    }
    let patch = json!({
        "link": link_state(range.trim(), refresh_on_open, false, 0.0)
    });
    update_chart(state, id, &patch)
}

pub fn clear_link(state: &mut Value, id: &str) -> Option<Value> {
    if get_chart(state, id).is_none() {
        return None;
    }
    let patch = json!({ "link": link_state("", false, false, 0.0) });
    update_chart(state, id, &patch)
}

pub fn mark_source_changed(state: &mut Value, id: &str) -> Option<Value> {
    let existing = get_chart(state, id)?;
    let range = existing["link"]["range"].as_str().unwrap_or("").to_string();
    if range.is_empty() {
        return None;
    }
    let mut link = existing["link"].clone();
    if let Some(map) = link.as_object_mut() {
        map.insert("stale".to_string(), json!(true));
    }
    update_chart(state, id, &json!({ "link": link }))
}

pub fn refresh(state: &mut Value, id: &str, timestamp: Option<f64>, now: f64) -> Option<Value> {
    let existing = get_chart(state, id)?;
    let range = existing["link"]["range"].as_str().unwrap_or("").to_string();
    if range.is_empty() {
        return None;
    }
    let ts = match timestamp {
        Some(value) if value.is_finite() => value,
        _ => now,
    };
    let mut link = existing["link"].clone();
    if let Some(map) = link.as_object_mut() {
        map.insert("lastRefreshed".to_string(), json_number(ts));
        map.insert("stale".to_string(), json!(false));
    }
    update_chart(state, id, &json!({ "link": link }))?;
    Some(json!({
        "id": id,
        "range": range,
        "lastRefreshed": json_number(ts),
        "stale": false
    }))
}

pub fn status(chart: &Value) -> Value {
    let link = chart.get("link").cloned().unwrap_or_else(|| json!({}));
    let range = link.get("range").and_then(|v| v.as_str()).unwrap_or("");
    json!({
        "linked": !range.is_empty(),
        "range": range,
        "stale": link.get("stale").and_then(|v| v.as_bool()).unwrap_or(false),
        "lastRefreshed": json_number(js_num(link.get("lastRefreshed"), 0.0)),
        "refreshOnOpen": link.get("refreshOnOpen").and_then(|v| v.as_bool()).unwrap_or(false)
    })
}

fn list_ids(state: &Value) -> Vec<String> {
    state
        .get("order")
        .and_then(|v| v.as_array())
        .map(|items| items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default()
}

pub fn refresh_on_open(state: &mut Value, now: f64) -> Vec<String> {
    let ids = list_ids(state);
    let mut changed = Vec::new();
    for id in ids {
        let chart = match get_chart(state, &id) {
            Some(chart) => chart,
            None => continue,
        };
        let range = chart["link"]["range"].as_str().unwrap_or("").to_string();
        let refresh_on_open = chart["link"]["refreshOnOpen"].as_bool().unwrap_or(false);
        if !range.is_empty() && refresh_on_open {
            let _ = refresh(state, &id, None, now);
            changed.push(id);
        }
    }
    changed
}

pub fn columns_from_matrix(matrix: Option<&Value>, has_header: bool) -> Value {
    let rows = match matrix {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    if rows.is_empty() {
        return json!({ "categories": [], "series": [] });
    }
    let width = rows
        .iter()
        .map(|row| row.as_array().map(|items| items.len()).unwrap_or(0))
        .max()
        .unwrap_or(0);
    if width == 0 {
        return json!({ "categories": [], "series": [] });
    }
    let header_offset = if has_header { 1 } else { 0 };
    let mut categories: Vec<Value> = Vec::new();
    let mut series: Vec<Value> = Vec::new();
    for col in 0..width {
        let mut values: Vec<Value> = Vec::new();
        for row_index in header_offset..rows.len() {
            let row = rows.get(row_index);
            let value = match row.and_then(|r| r.get(col)) {
                Some(Value::Null) | None => json!(""),
                Some(found) => found.clone(),
            };
            values.push(value);
        }
        if col == 0 {
            categories = values
                .iter()
                .map(|value| json!(js_string(Some(value))))
                .collect();
        } else {
            let name = if has_header {
                let header = match rows.get(0).and_then(|r| r.get(col)) {
                    Some(value) if js_truthy(Some(value)) => js_string(Some(value)),
                    _ => String::new(),
                };
                header
            } else {
                format!("Column {col}")
            };
            let numbers: Vec<Value> = values
                .iter()
                .map(|value| json_number(js_num(Some(value), 0.0)))
                .collect();
            series.push(json!({
                "id": format!("s{col}"),
                "name": name,
                "values": numbers,
                "axis": "primary"
            }));
        }
    }
    json!({ "categories": categories, "series": series })
}

pub fn apply_matrix(
    state: &mut Value,
    id: &str,
    matrix: &Value,
    has_header: bool,
    timestamp: Option<f64>,
    now: f64,
) -> Option<Value> {
    let existing = get_chart(state, id)?;
    let range = existing["link"]["range"].as_str().unwrap_or("").to_string();
    if !valid_range(&range) {
        return None;
    }
    let parsed = parse_range(&range)?;
    let width = parsed["endCol"].as_u64().unwrap_or(0) as usize
        - parsed["startCol"].as_u64().unwrap_or(0) as usize
        + 1;
    let bounded_rows: Vec<Value> = match matrix {
        Value::Array(rows) => rows
            .iter()
            .map(|row| match row {
                Value::Array(items) => Value::Array(items.iter().take(width.max(1)).cloned().collect()),
                _ => json!([]),
            })
            .collect(),
        _ => Vec::new(),
    };
    let columns = columns_from_matrix(Some(&Value::Array(bounded_rows)), has_header);
    let existing_series = existing["series"].as_array().cloned().unwrap_or_default();
    let mapped_series: Vec<Value> = columns["series"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let prior = existing_series.get(index);
            let color = prior
                .and_then(|p| p.get("color"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let axis = prior
                .and_then(|p| p.get("axis"))
                .and_then(|v| v.as_str())
                .unwrap_or("primary");
            let mut object = item.as_object().cloned().unwrap_or_default();
            object.insert("color".to_string(), json!(color));
            object.insert("axis".to_string(), json!(axis));
            Value::Object(object)
        })
        .collect();
    let ts = match timestamp {
        Some(value) if value.is_finite() => value,
        _ => now,
    };
    let mut link = existing["link"].clone();
    if let Some(map) = link.as_object_mut() {
        map.insert("lastRefreshed".to_string(), json_number(ts));
        map.insert("stale".to_string(), json!(false));
    }
    update_chart(
        state,
        id,
        &json!({
            "categories": columns["categories"],
            "series": mapped_series,
            "link": link
        }),
    )?;
    Some(json!({
        "categories": columns["categories"],
        "series": mapped_series,
        "lastRefreshed": json_number(ts),
        "stale": false
    }))
}

pub fn new_chart(state: &mut Value, id: &str, slide: i64, categories: &[&str], with_series: bool) {
    let mut chart = json!({
        "id": id,
        "slideIndex": slide,
        "categories": categories
    });
    if with_series {
        chart["series"] = json!([{ "id": "s1", "values": [1] }]);
    }
    let def = normalize(&chart);
    let canonical_id = js_string(def.get("id"));
    put_chart(state, def);
    if let Some(order) = state.get_mut("order").and_then(|v| v.as_array_mut()) {
        order.push(json!(canonical_id));
    }
}

pub fn linked_chart(id: &str, range: &str, refresh: bool) -> (Value, Value) {
    let mut state = fresh();
    new_chart(&mut state, id, 0, &["Q1"], true);
    let chart = set_link(&mut state, id, range, refresh).unwrap_or(Value::Null);
    (state, chart)
}

