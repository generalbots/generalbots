//! Pure-Rust model of the shipped slides delivery state/persistence helpers.
//! Mirrors botui/ui/suite/slides/modules/51_delivery_state.js and the
//! presenter summary model in 56_delivery_rehearsal.js.

use super::support::{json_number, suite};
use serde_json::{json, Value};

pub const MODULES: &str = "slides/modules/";

pub fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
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
            if trimmed.is_empty() { 0.0 } else { trimmed.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(_) => f64::NAN,
    }
}

pub fn js_num_or(value: Option<&Value>, fallback: f64) -> f64 {
    let n = js_number(value);
    if n.is_finite() { n } else { fallback }
}

pub fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

pub fn blank() -> Value {
    json!({
        "shows": [],
        "sections": [],
        "notes": {},
        "captions": { "on": false, "style": { "color": "", "background": "", "size": 20 } },
        "rehearsal": {
            "targets": {}, "actual": {}, "targetKeys": {}, "actualKeys": {}, "appliedAt": 0
        },
        "handouts": { "perPage": 4 },
        "recording": { "active": false, "startedAt": 0, "duration": 0 }
    })
}

pub fn store_key(deck: &str) -> String {
    format!("slides-delivery:{deck}")
}

pub fn escape_html(value: Option<&Value>) -> String {
    let text = js_string(value);
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn format_time(value: Option<&Value>) -> String {
    let raw = js_num_or(value, 0.0);
    let total = ((raw / 1000.0).floor()).max(0.0) as i64;
    let minutes = total / 60;
    let seconds = total % 60;
    if seconds < 10 {
        format!("{minutes}:0{seconds}")
    } else {
        format!("{minutes}:{seconds}")
    }
}

fn is_plain_object(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Object(_)))
}

pub fn load_raw(raw: Option<&str>) -> Value {
    let mut fresh = blank();
    let text = match raw {
        Some(text) if !text.is_empty() => text,
        _ => return fresh,
    };
    let stored: Value = match serde_json::from_str(text) {
        Ok(parsed) => parsed,
        Err(_) => return fresh,
    };
    let stored_map = match stored.as_object() {
        Some(map) => map.clone(),
        None => return fresh,
    };
    if let Some(fresh_map) = fresh.as_object_mut() {
        for (key, value) in &stored_map {
            if key == "__proto__" || key == "constructor" || key == "prototype" {
                continue;
            }
            if !fresh_map.contains_key(key) {
                fresh_map.insert(key.clone(), value.clone());
            }
        }
    }
    for field in ["shows", "sections"] {
        if let Some(Value::Array(items)) = stored_map.get(field) {
            if let Some(map) = fresh.as_object_mut() {
                map.insert(field.to_string(), Value::Array(items.clone()));
            }
        }
    }
    if is_plain_object(stored_map.get("notes")) {
        if let Some(notes) = stored_map.get("notes") {
            if let Some(map) = fresh.as_object_mut() {
                map.insert("notes".to_string(), notes.clone());
            }
        }
    }
    if let Some(Value::Object(captions)) = stored_map.get("captions") {
        if let Some(target) = fresh.get_mut("captions").and_then(|v| v.as_object_mut()) {
            target.insert("on".to_string(), json!(captions.get("on").and_then(|v| v.as_bool()).unwrap_or(false)));
            if let Some(Value::Object(style)) = captions.get("style") {
                if let Some(fresh_style) = target.get_mut("style").and_then(|v| v.as_object_mut()) {
                    for (key, value) in style {
                        fresh_style.insert(key.clone(), value.clone());
                    }
                }
            }
        }
    }
    if let Some(Value::Object(rehearsal)) = stored_map.get("rehearsal") {
        if let Some(target) = fresh.get_mut("rehearsal").and_then(|v| v.as_object_mut()) {
            for field in ["targets", "actual", "targetKeys", "actualKeys"] {
                if let Some(Value::Object(value)) = rehearsal.get(field) {
                    target.insert(field.to_string(), Value::Object(value.clone()));
                }
            }
            if rehearsal.contains_key("appliedAt") {
                let applied = js_num_or(rehearsal.get("appliedAt"), 0.0);
                target.insert("appliedAt".to_string(), json_number(applied));
            }
        }
    }
    if let Some(Value::Object(handouts)) = stored_map.get("handouts") {
        let per_page = js_num_or(handouts.get("perPage"), 0.0);
        let value = if per_page == 0.0 { 4.0 } else { per_page };
        if let Some(target) = fresh.get_mut("handouts").and_then(|v| v.as_object_mut()) {
            target.insert("perPage".to_string(), json_number(value));
        }
    }
    if let Some(Value::Object(recording)) = stored_map.get("recording") {
        if let Some(target) = fresh.get_mut("recording").and_then(|v| v.as_object_mut()) {
            target.insert("active".to_string(), json!(recording.get("active").and_then(|v| v.as_bool()).unwrap_or(false)));
            let started = js_num_or(recording.get("startedAt"), 0.0);
            target.insert("startedAt".to_string(), json_number(started));
            if recording.contains_key("duration") {
                let duration = js_num_or(recording.get("duration"), 0.0);
                target.insert("duration".to_string(), json_number(duration));
            }
        }
    }
    fresh
}

pub fn save_json(data: &Value) -> String {
    serde_json::to_string(data).unwrap_or_default()
}

pub fn load_saved(data: &Value) -> Value {
    let raw = save_json(data);
    load_raw(Some(raw.as_str()))
}

pub fn slide_key(index: i64) -> String {
    format!("s:{index}")
}

fn timing_present(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(text)) if text.is_empty() => false,
        Some(Value::Object(map)) => !map.is_empty(),
        Some(_) => true,
    }
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

pub fn presenter_summary(model: &Value, reduced_motion: bool) -> Value {
    let slides = model.get("slides").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut builds: Vec<Value> = Vec::new();
    let mut transitions: Vec<Value> = Vec::new();
    let mut media: Vec<Value> = Vec::new();
    let mut timing: Vec<Value> = Vec::new();
    let supported = ["none", "fade", "wipe", "push", "cover", "dissolve"];
    for (position, slide) in slides.iter().enumerate() {
        if !slide.is_object() {
            continue;
        }
        let slide_index = match slide.get("index").and_then(|v| v.as_f64()) {
            Some(number) => number,
            None => position as f64,
        };
        if let Some(items) = slide.get("builds").and_then(|v| v.as_array()) {
            if !items.is_empty() {
                builds.push(json!({ "slide": slide_index, "count": items.len() }));
            }
        }
        if timing_present(slide.get("timing"))
            || timing_present(slide.get("original_timing"))
            || timing_present(slide.get("raw_timing"))
            || timing_present(slide.get("timing_raw"))
        {
            timing.push(json!({ "slide": slide_index }));
        }
        let transition = slide.get("transition_config").or_else(|| slide.get("transition"));
        if let Some(transition) = transition {
            if transition.is_object() {
                let raw_type = transition
                    .get("transition_type")
                    .or_else(|| transition.get("type"))
                    .map(|v| js_string(Some(v)).to_lowercase())
                    .unwrap_or_default();
                let unsupported_flag = transition.get("sound").map(|v| v != &Value::Bool(false)).unwrap_or(false)
                    || transition.get("morph").map(|v| v != &Value::Bool(false)).unwrap_or(false)
                    || transition.get("unsupported").map(|v| v != &Value::Bool(false)).unwrap_or(false)
                    || transition.get("effects").is_some();
                if raw_type.is_empty() || !supported.contains(&raw_type.as_str()) || unsupported_flag {
                    let shown = if raw_type.is_empty() { "unknown".to_string() } else { raw_type };
                    transitions.push(json!({ "slide": slide_index, "type": shown }));
                }
            }
        }
        if let Some(elements) = slide.get("elements").and_then(|v| v.as_array()) {
            for el in elements {
                if !el.is_object() {
                    continue;
                }
                if let Some(items) = el.get("builds").and_then(|v| v.as_array()) {
                    if !items.is_empty() {
                        builds.push(json!({
                            "slide": slide_index,
                            "element": js_string(el.get("id"))
                        }));
                    }
                }
                if let Some(animations) = el.get("animations").and_then(|v| v.as_array()) {
                    for anim in animations {
                        if !anim.is_object() {
                            continue;
                        }
                        let kind = anim
                            .get("animation_type")
                            .or_else(|| anim.get("effect"))
                            .map(|v| js_string(Some(v)).to_lowercase())
                            .unwrap_or_default();
                        let trigger = anim
                            .get("trigger")
                            .map(|v| js_string(Some(v)).to_lowercase())
                            .unwrap_or_default();
                        if contains_any(&kind, &["paragraph", "build"]) || contains_any(&trigger, &["paragraph", "build"]) {
                            let anim_type = if kind.is_empty() { trigger.clone() } else { kind.clone() };
                            builds.push(json!({
                                "slide": slide_index,
                                "element": js_string(el.get("id")),
                                "type": anim_type
                            }));
                        }
                    }
                }
                let kind_el = el
                    .get("element_type")
                    .or_else(|| el.get("type"))
                    .map(|v| js_string(Some(v)).to_lowercase())
                    .unwrap_or_default();
                let media_kind = el
                    .get("media")
                    .map(|m| {
                        m.get("media_type")
                            .or_else(|| m.get("type"))
                            .map(|v| js_string(Some(v)).to_lowercase())
                            .unwrap_or_else(|| kind_el.clone())
                    })
                    .unwrap_or_else(|| kind_el.clone());
                if kind_el == "video" || kind_el == "audio" || (el.get("media").is_some() && media_kind != "image") {
                    let shown = if kind_el.is_empty() { "media".to_string() } else { kind_el };
                    media.push(json!({
                        "slide": slide_index,
                        "element": js_string(el.get("id")),
                        "type": shown
                    }));
                }
            }
        }
        if let Some(items) = slide.get("media").and_then(|v| v.as_array()) {
            for item in items {
                let media_type = item
                    .get("media_type")
                    .or_else(|| item.get("type"))
                    .map(|v| js_string(Some(v)).to_lowercase())
                    .unwrap_or_else(|| "media".to_string());
                if media_type == "image" {
                    continue;
                }
                media.push(json!({ "slide": slide_index, "type": media_type }));
            }
        }
    }
    let unsupported = !builds.is_empty() || !transitions.is_empty() || !media.is_empty() || !timing.is_empty();
    json!({
        "slides": slides.len(),
        "builds": builds,
        "transitions": transitions,
        "media": media,
        "timing": timing,
        "unsupported": unsupported,
        "staticFallback": unsupported || reduced_motion
    })
}

