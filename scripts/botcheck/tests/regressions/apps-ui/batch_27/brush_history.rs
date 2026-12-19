//! Analytics brush Back/history state (#3477), reimplemented from
//! `analytics-brush-history.js`.

use crate::batch_27::batch::brush_model::{BrushRange, HISTORY_KEY, SelectionState, Series};
use serde_json::{json, Map, Value};

pub fn clamp_selection(series: &Series, selection: Option<BrushRange>) -> BrushRange {
    let count = series.buckets.len() as f64;
    let round = |value: Option<i64>, default: f64| -> f64 {
        match value {
            Some(v) => v as f64,
            None => default,
        }
        .round()
    };
    let mut from = round(selection.as_ref().map(|s| s.from), 0.0);
    let mut to = round(selection.as_ref().map(|s| s.to), count - 1.0);
    from = from.max(0.0).min(count - 1.0);
    to = to.max(0.0).min(count - 1.0);
    BrushRange {
        from: from.min(to) as i64,
        to: from.max(to) as i64,
    }
}

pub fn selection_state(series: &Series, selection: Option<BrushRange>) -> SelectionState {
    let range = clamp_selection(series, selection);
    SelectionState {
        metric: series.metric.clone(),
        from: range.from,
        to: range.to,
    }
}

fn clean_brush_value(entry: &Value) -> Option<BrushRange> {
    let object = entry.as_object()?;
    let from = object
        .get("from")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())?;
    let to = object
        .get("to")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())?;
    Some(BrushRange {
        from: from.round() as i64,
        to: to.round() as i64,
    })
}

pub fn merge_history_state(
    current: &Value,
    filter_range: Option<&str>,
    brushes: &[SelectionState],
) -> Value {
    let raw: Vec<Value> = brushes
        .iter()
        .map(|brush| json!({"metric": brush.metric, "from": brush.from, "to": brush.to}))
        .collect();
    merge_history_state_raw(current, filter_range, &raw)
}

pub fn merge_history_state_raw(
    current: &Value,
    filter_range: Option<&str>,
    brushes: &[Value],
) -> Value {
    let base = current.as_object().cloned().unwrap_or_default();
    let mut next: Map<String, Value> = base.clone();
    let previous = base
        .get(HISTORY_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut map = Map::new();
    if let Some(saved) = previous.get("brushes").and_then(Value::as_object) {
        for (metric, entry) in saved {
            if let Some(brush) = clean_brush_value(entry) {
                map.insert(metric.clone(), json!({"from": brush.from, "to": brush.to}));
            }
        }
    }
    for brush in brushes {
        let metric = brush
            .get("metric")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(entry) = clean_brush_value(brush) {
            if !metric.is_empty() {
                map.insert(metric, json!({"from": entry.from, "to": entry.to}));
            }
        }
    }
    let range = match filter_range {
        Some(value) => value.to_string(),
        None => match previous.get("range") {
            Some(Value::Null) | None => String::new(),
            Some(Value::String(value)) => value.clone(),
            Some(value) => value.to_string(),
        },
    };
    next.insert(
        HISTORY_KEY.to_string(),
        json!({"range": range, "brushes": Value::Object(map)}),
    );
    Value::Object(next)
}

pub fn read_history_state(state: &Value, metric: &str) -> Option<BrushRange> {
    let saved = state.get(HISTORY_KEY)?.as_object()?;
    let brushes = saved.get("brushes")?.as_object()?;
    if metric.is_empty() {
        return None;
    }
    clean_brush_value(brushes.get(metric)?)
}

pub fn read_history_filter(state: &Value) -> Option<String> {
    let saved = state.get(HISTORY_KEY)?.as_object()?;
    match saved.get("range") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(value) => Some(value.to_string()),
    }
}

pub fn read_history_metrics(state: &Value) -> Vec<String> {
    let mut metrics: Vec<String> = state
        .get(HISTORY_KEY)
        .and_then(Value::as_object)
        .and_then(|saved| saved.get("brushes"))
        .and_then(Value::as_object)
        .map(|brushes| {
            brushes
                .iter()
                .filter(|(_, entry)| clean_brush_value(entry).is_some())
                .map(|(metric, _)| metric.clone())
                .collect()
        })
        .unwrap_or_default();
    metrics.sort();
    metrics
}
