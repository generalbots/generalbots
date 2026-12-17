use super::charting_model::{
    exponential_predict, js_fmt, js_number, moving_average, regression, stats,
};
use serde_json::Value;

pub fn setting(def: &Value, name: &str) -> Value {
    let analysis = def.get("analysis").and_then(Value::as_object);
    if let Some(map) = analysis {
        if let Some(value) = map.get(name) {
            if !value.is_null() {
                return value.clone();
            }
        }
    }
    def.get("options")
        .and_then(Value::as_object)
        .and_then(|map| map.get(name))
        .cloned()
        .unwrap_or(Value::Null)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Number(number) => number.as_f64().map(|v| v != 0.0).unwrap_or(false),
        _ => true,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TargetRect {
    pub fill: &'static str,
    pub opacity: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayResult {
    pub polylines: Vec<(String, String)>,
    pub lines: usize,
    pub rects: Vec<TargetRect>,
    pub texts: Vec<String>,
}

impl OverlayResult {
    pub fn added(&self) -> usize {
        self.polylines.len() + self.lines + self.rects.len() + self.texts.len()
    }
}

pub fn overlay_apply(def: &Value, data: &[Option<f64>]) -> OverlayResult {
    let mut out = OverlayResult {
        polylines: Vec::new(),
        lines: 0,
        rects: Vec::new(),
        texts: Vec::new(),
    };
    let band = setting(def, "targetBand");
    if band.is_object() {
        let low = band.get("low").and_then(js_number);
        let high = band.get("high").and_then(js_number);
        if low.map(|v| v.is_finite()).unwrap_or(false) && high.map(|v| v.is_finite()).unwrap_or(false) {
            out.rects.push(TargetRect { fill: "#F0E442", opacity: 0.16 });
            out.texts.push("Target band".to_string());
        }
    }
    let references = setting(def, "referenceLines");
    let refs: Vec<Value> = match references {
        Value::Null => Vec::new(),
        Value::Array(items) => items,
        other => vec![other],
    };
    for entry in &refs {
        let value = match entry {
            Value::Object(map) => map.get("value").and_then(js_number),
            other => js_number(other),
        };
        if let Some(number) = value {
            if number.is_finite() {
                out.lines += 1;
                let label = match entry {
                    Value::Object(map) => match map.get("label") {
                        Some(Value::String(text)) if !text.is_empty() => text.clone(),
                        _ => js_fmt(number),
                    },
                    _ => js_fmt(number),
                };
                out.texts.push(label);
            }
        }
    }
    let kind = match setting(def, "trendline") {
        Value::String(text) => text,
        _ => "none".to_string(),
    };
    if kind != "none" && !data.is_empty() {
        let predicted: Vec<Option<f64>> = if kind == "exponential" {
            (0..data.len())
                .map(|index| {
                    if data[index].is_some() {
                        let value = exponential_predict(data, index as f64);
                        if value.is_finite() { Some(value) } else { None }
                    } else {
                        None
                    }
                })
                .collect()
        } else if kind == "moving" || kind == "moving-average" {
            let period = setting(def, "movingPeriod").as_f64().unwrap_or(0.0);
            moving_average(data, period)
        } else {
            let (slope, intercept) = regression(data);
            (0..data.len())
                .map(|index| {
                    if data[index].is_some() {
                        let value = intercept + slope * index as f64;
                        if value.is_finite() { Some(value) } else { None }
                    } else {
                        None
                    }
                })
                .collect()
        };
        let point_count = predicted.iter().filter(|v| v.is_some()).count();
        if point_count >= 2 {
            let label = if kind == "moving-average" { "moving".to_string() } else { kind.clone() };
            out.polylines.push(("#CC79A7".to_string(), "6,3".to_string()));
            out.texts.push(label);
        }
    }
    if truthy(&setting(def, "errorBars")) {
        let summary = stats(data);
        let percent = match setting(def, "errorPercent").as_f64() {
            Some(value) if value > 0.0 => value,
            _ => 0.0,
        };
        for value in data.iter().flatten() {
            let delta = if percent > 0.0 {
                value.abs() * (percent / 100.0)
            } else {
                summary.sd
            };
            if delta.is_finite() {
                out.lines += 3;
            }
        }
    }
    if truthy(&setting(def, "variance")) && !data.is_empty() {
        let band = setting(def, "targetBand");
        let references = setting(def, "referenceLines");
        let first = match references {
            Value::Array(items) => items.first().cloned(),
            other if !other.is_null() => Some(other),
            _ => None,
        };
        let mut target = f64::NAN;
        let band_ok = match &band {
            Value::Object(map) => {
                let low = map.get("low").and_then(js_number);
                let high = map.get("high").and_then(js_number);
                match (low, high) {
                    (Some(low), Some(high)) if low.is_finite() && high.is_finite() => {
                        target = (low + high) / 2.0;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !band_ok {
            if let Some(entry) = first {
                if let Value::Object(map) = entry {
                    if let Some(value) = map.get("value").and_then(js_number) {
                        target = value;
                    }
                }
            }
        }
        if !target.is_finite() || target == 0.0 {
            return out;
        }
        for value in data.iter().flatten() {
            let delta = ((*value - target) / target) * 100.0;
            let sign = if delta >= 0.0 { "+" } else { "" };
            out.texts.push(format!("{sign}{}%", js_fmt(delta)));
        }
    }
    out
}

pub fn callouts_with_percent(result: &OverlayResult) -> usize {
    result.texts.iter().filter(|text| text.contains('%')).count()
}

