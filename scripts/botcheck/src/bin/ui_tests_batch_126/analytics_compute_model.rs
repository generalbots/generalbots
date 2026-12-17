//! Rust mirror of `slides/modules/67_analytics_compute.js` (compute, CSV, prune).

use super::analytics_state_model::{
    bucket_device, bucket_geo, date_label, format_number, js_round, num_f64, num_value,
    pseudonym, DEVICE_BUCKETS, GEO_BUCKETS, SLIDE_COUNT,
};
use serde_json::{json, Map, Value};

fn event_str(event: &Value, key: &str) -> String {
    match event.get(key).and_then(Value::as_str) {
        Some(s) => s.to_string(),
        None => String::new(),
    }
}

fn count_buckets<F: Fn(&Value) -> String>(viewers: &[Value], buckets: &[&str], key_of: F) -> Value {
    let mut out = Map::new();
    for bucket in buckets {
        out.insert((*bucket).to_string(), json!(0));
    }
    for viewer in viewers {
        let name = key_of(viewer);
        let prior = num_value(out.get(&name), 0.0) as i64;
        out.insert(name, json!(prior + 1));
    }
    Value::Object(out)
}

pub fn compute(state: &Value) -> Value {
    let events: &[Value] = match state.get("events").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let viewers: &[Value] = match state.get("viewers").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let opens: Vec<&Value> = events
        .iter()
        .filter(|event| event.get("type").and_then(Value::as_str) == Some("open"))
        .collect();
    let mut first_ts = 0.0f64;
    let mut last_ts = 0.0f64;
    for (index, event) in opens.iter().enumerate() {
        let ts = num_value(event.get("ts"), 0.0);
        if index == 0 || ts < first_ts {
            first_ts = ts;
        }
        if index == 0 || ts > last_ts {
            last_ts = ts;
        }
    }
    let slide_count = {
        let raw = num_value(state.get("slideCount"), SLIDE_COUNT as f64);
        if raw < 1.0 { 1 } else { raw as i64 }
    };
    let mut per_slide: Vec<Value> = Vec::new();
    for index in 0..slide_count {
        let entered = events
            .iter()
            .filter(|event| {
                event.get("type").and_then(Value::as_str) == Some("enter")
                    && num_value(event.get("slide"), -1.0) == index as f64
            })
            .count();
        let mut dwell_ms = 0.0f64;
        for event in events {
            if event.get("type").and_then(Value::as_str) == Some("dwell")
                && num_value(event.get("slide"), -1.0) == index as f64
            {
                dwell_ms += num_value(event.get("duration"), 0.0);
            }
        }
        let exits = events
            .iter()
            .filter(|event| {
                event.get("type").and_then(Value::as_str) == Some("leave")
                    && num_value(event.get("slide"), -1.0) == index as f64
            })
            .count();
        let avg = if entered > 0 {
            js_round(dwell_ms / entered as f64)
        } else {
            0.0
        };
        per_slide.push(json!({
            "slide": index,
            "entered": entered as i64,
            "dwellMs": dwell_ms,
            "avgDwellMs": avg,
            "exits": exits as i64
        }));
    }
    let mut drop_off_slide = 0i64;
    let mut drop_off_count = 0i64;
    let slice_end = per_slide.len().saturating_sub(1);
    for row in per_slide.iter().take(slice_end) {
        let exits = num_value(row.get("exits"), 0.0) as i64;
        if exits > drop_off_count {
            drop_off_count = exits;
            drop_off_slide = num_value(row.get("slide"), 0.0) as i64;
        }
    }
    let completed = viewers
        .iter()
        .filter(|viewer| viewer.get("completed").and_then(Value::as_bool) == Some(true))
        .count();
    let unique = if !viewers.is_empty() {
        viewers.len()
    } else {
        let mut ids: Vec<Value> = Vec::new();
        for event in &opens {
            let id = match event.get("viewerId") {
                Some(value) => value.clone(),
                None => Value::Null,
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.len()
    };
    let completion_rate = if unique > 0 {
        js_round((completed as f64 / unique as f64) * 10_000.0) / 100.0
    } else {
        0.0
    };
    let device_buckets = count_buckets(viewers, DEVICE_BUCKETS, |viewer| {
        bucket_device(&event_str(viewer, "deviceRaw")).to_string()
    });
    let geo_buckets = count_buckets(viewers, GEO_BUCKETS, |viewer| {
        bucket_geo(&event_str(viewer, "geoRaw")).to_string()
    });
    json!({
        "views": opens.len() as i64,
        "uniqueViewers": unique as i64,
        "firstView": if opens.is_empty() { String::new() } else { date_label(first_ts) },
        "lastView": if opens.is_empty() { String::new() } else { date_label(last_ts) },
        "slideCount": slide_count,
        "perSlide": per_slide,
        "completedViewers": completed as i64,
        "completionRate": completion_rate,
        "dropOffSlide": if drop_off_count > 0 { drop_off_slide } else { 0 },
        "dropOffCount": drop_off_count,
        "deviceBuckets": device_buckets,
        "geoBuckets": geo_buckets
    })
}

pub fn csv_cell(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

pub fn csv_row(values: &[String]) -> String {
    let mut out = String::new();
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&csv_cell(value));
    }
    out.push('\n');
    out
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Some(Value::Number(n)) => match n.as_f64() {
            Some(v) => format_number(v),
            None => String::new(),
        },
        Some(other) => other.to_string(),
    }
}

fn field_text(value: &Value, key: &str) -> String {
    value_text(value.get(key))
}

pub fn csv_summary(report: &Value) -> String {
    let mut out = csv_row(&[
        "slide".to_string(),
        "entered".to_string(),
        "dwell_ms".to_string(),
        "avg_dwell_ms".to_string(),
        "exits".to_string(),
    ]);
    let rows: &[Value] = match report.get("perSlide").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    for item in rows {
        let slide = num_value(item.get("slide"), 0.0) + 1.0;
        out.push_str(&csv_row(&[
            format_number(slide),
            field_text(item, "entered"),
            field_text(item, "dwellMs"),
            field_text(item, "avgDwellMs"),
            field_text(item, "exits"),
        ]));
    }
    out
}

pub fn csv_viewers(state: &Value, anonymise: Option<bool>) -> String {
    let strip = match anonymise {
        Some(value) => value,
        None => match state
            .get("options")
            .and_then(|opts| opts.get("anonymise"))
            .and_then(Value::as_bool)
        {
            Some(value) => value,
            None => true,
        },
    };
    let viewers: &[Value] = match state.get("viewers").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let mut out = if strip {
        csv_row(&[
            "pseudonym".to_string(),
            "device_bucket".to_string(),
            "geo_bucket".to_string(),
            "slides_seen".to_string(),
            "dwell_ms".to_string(),
            "completed".to_string(),
        ])
    } else {
        csv_row(&[
            "viewer_id".to_string(),
            "email".to_string(),
            "name".to_string(),
            "device".to_string(),
            "geo".to_string(),
            "slides_seen".to_string(),
            "dwell_ms".to_string(),
            "completed".to_string(),
        ])
    };
    for viewer in viewers {
        let completed = match viewer.get("completed").and_then(Value::as_bool) {
            Some(true) => "true",
            _ => "false",
        };
        if strip {
            out.push_str(&csv_row(&[
                pseudonym(&field_text(viewer, "id")),
                bucket_device(&field_text(viewer, "deviceRaw")).to_string(),
                bucket_geo(&field_text(viewer, "geoRaw")).to_string(),
                field_text(viewer, "slidesSeen"),
                field_text(viewer, "dwellMs"),
                completed.to_string(),
            ]));
        } else {
            out.push_str(&csv_row(&[
                field_text(viewer, "id"),
                field_text(viewer, "email"),
                field_text(viewer, "name"),
                field_text(viewer, "deviceRaw"),
                field_text(viewer, "geoRaw"),
                field_text(viewer, "slidesSeen"),
                field_text(viewer, "dwellMs"),
                completed.to_string(),
            ]));
        }
    }
    out
}

pub fn prune(state: &mut Value, now: f64) -> usize {
    let retention = num_value(
        state
            .get("options")
            .and_then(|opts| opts.get("retentionDays")),
        90.0,
    );
    let cutoff = num_f64(now, 0.0) - retention * 86_400_000.0;
    let events: Vec<Value> = match state.get("events").and_then(Value::as_array) {
        Some(rows) => rows.clone(),
        None => Vec::new(),
    };
    let before = events.len();
    let kept: Vec<Value> = events
        .into_iter()
        .filter(|event| num_value(event.get("ts"), 0.0) >= cutoff)
        .collect();
    let after = kept.len();
    if let Some(obj) = state.as_object_mut() {
        obj.insert("events".to_string(), Value::Array(kept));
    }
    before.saturating_sub(after)
}
