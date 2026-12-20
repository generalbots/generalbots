//! Pure-Rust models for slides delivery console, captions, rehearsal,
//! handouts and recording modules under offline tests.

use super::delivery_core_model::{blank, js_num_or, js_number, js_string};
use super::support::json_number;
use regex::Regex;
use serde_json::{json, Value};

pub struct ConsoleTimer {
    pub elapsed_ms: f64,
    pub started_at: f64,
    pub running: bool,
    pub countdown_remaining: f64,
    pub countdown_ends_at: f64,
    pub clock: f64,
}

impl ConsoleTimer {
    pub fn new() -> Self {
        Self {
            elapsed_ms: 0.0,
            started_at: 0.0,
            running: false,
            countdown_remaining: 0.0,
            countdown_ends_at: 0.0,
            clock: 0.0,
        }
    }

    pub fn elapsed(&self) -> f64 {
        if self.running { self.elapsed_ms + (self.clock - self.started_at) } else { self.elapsed_ms }
    }

    pub fn start(&mut self) {
        if self.running {
            return;
        }
        self.running = true;
        self.started_at = self.clock;
    }

    pub fn pause(&mut self) {
        if !self.running {
            return;
        }
        self.elapsed_ms = self.elapsed();
        self.running = false;
        self.started_at = 0.0;
    }

    pub fn reset(&mut self) {
        self.elapsed_ms = 0.0;
        self.started_at = if self.running { self.clock } else { 0.0 };
        self.countdown_remaining = 0.0;
        self.countdown_ends_at = 0.0;
    }

    pub fn set_countdown(&mut self, ms: &Value) -> f64 {
        let raw = js_number(Some(ms));
        let value = if raw.is_finite() { raw } else { 0.0 };
        self.countdown_remaining = value.max(0.0);
        self.countdown_ends_at = if self.countdown_remaining > 0.0 {
            self.clock + self.countdown_remaining
        } else {
            0.0
        };
        self.countdown()
    }

    pub fn countdown(&self) -> f64 {
        if self.countdown_ends_at > 0.0 {
            (self.countdown_ends_at - self.clock).max(0.0)
        } else {
            self.countdown_remaining
        }
    }
}

fn safe_color(value: Option<&Value>) -> String {
    let text = js_string(value);
    let rx = match Regex::new(r"(?i)^(#[0-9a-f]{3,8}|rgba?\([0-9.,\s%]+\))$") {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    if !text.is_empty() && rx.is_match(&text) { text } else { String::new() }
}

pub fn caption_style(data: &Value) -> Value {
    let stored = data["captions"]["style"].clone();
    let size_raw = match stored.get("size") {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(f64::NAN),
        Some(Value::Bool(flag)) => if *flag { 1.0 } else { 0.0 },
        _ => f64::NAN,
    };
    let size = if size_raw.is_finite() { size_raw as i64 } else { 20 }.clamp(10, 48);
    json!({
        "color": safe_color(stored.get("color")),
        "background": safe_color(stored.get("background")),
        "size": size
    })
}

pub fn toggle_captions(data: &mut Value, statuses: &mut Vec<String>) -> bool {
    let current = data["captions"]["on"].as_bool().unwrap_or(false);
    let next = !current;
    data["captions"]["on"] = json!(next);
    statuses.push(if next { "slides-delivery-captions-on".to_string() } else { "slides-delivery-captions-off".to_string() });
    next
}

pub struct RehearsalModel {
    pub data: Value,
    pub clock: f64,
    pub slide_count: usize,
    pub current: usize,
    pub last_slide: Option<usize>,
    pub last_lap_at: f64,
    pub statuses: Vec<String>,
}

impl RehearsalModel {
    pub fn new() -> Self {
        Self {
            data: blank(),
            clock: 0.0,
            slide_count: 12,
            current: 0,
            last_slide: None,
            last_lap_at: 0.0,
            statuses: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        self.last_slide = Some(self.current);
        self.last_lap_at = self.clock;
    }

    pub fn set_target(&mut self, index: usize, seconds: &Value) -> f64 {
        let raw = js_number(Some(seconds));
        let numeric = if raw.is_finite() { raw } else { 0.0 };
        let value = numeric.floor().max(0.0);
        let key = format!("s:{index}");
        let number = json_number(value);
        if let Some(object) = self.data["rehearsal"]["targets"].as_object_mut() {
            object.insert(index.to_string(), number.clone());
        }
        if let Some(object) = self.data["rehearsal"]["targetKeys"].as_object_mut() {
            object.insert(key, number);
        }
        value
    }

    pub fn targets(&self) -> MapView {
        self.data["rehearsal"]["targets"].as_object().cloned().unwrap_or_default()
    }

    pub fn actual(&self) -> MapView {
        self.data["rehearsal"]["actual"].as_object().cloned().unwrap_or_default()
    }

    pub fn lap(&mut self) -> f64 {
        let now = self.clock;
        let current = self.current;
        if let Some(last) = self.last_slide {
            if self.last_lap_at > 0.0 {
                let seconds = ((now - self.last_lap_at) / 1000.0).round().max(0.0);
                let key = format!("s:{last}");
                if let Some(object) = self.data["rehearsal"]["actual"].as_object_mut() {
                    let prior = js_num_or(object.get(&last.to_string()), 0.0);
                    object.insert(last.to_string(), json_number(prior + seconds));
                }
                if let Some(object) = self.data["rehearsal"]["actualKeys"].as_object_mut() {
                    let prior = js_num_or(object.get(&key), 0.0);
                    object.insert(key, json_number(prior + seconds));
                }
            }
        }
        self.last_slide = Some(current);
        self.last_lap_at = now;
        now
    }

    pub fn rows(&self) -> Vec<Value> {
        let mut by_index: Vec<(usize, Option<f64>, Option<f64>)> = Vec::new();
        let ensure = |list: &mut Vec<(usize, Option<f64>, Option<f64>)>, index: usize| {
            if let Some(pos) = list.iter().position(|(i, _, _)| *i == index) {
                return pos;
            }
            list.push((index, None, None));
            list.len() - 1
        };
        let apply_numeric = |list: &mut Vec<(usize, Option<f64>, Option<f64>)>, map: MapView, target: bool| {
            for (key, value) in map {
                let index = match key.parse::<f64>() {
                    Ok(number) if number.is_finite() && number >= 0.0 => number as usize,
                    _ => continue,
                };
                let pos = ensure(list, index);
                let number = js_number(Some(&value));
                if number.is_finite() {
                    if target { list[pos].1 = Some(number); } else { list[pos].2 = Some(number); }
                }
            }
        };
        let apply_stable = |list: &mut Vec<(usize, Option<f64>, Option<f64>)>, map: MapView, target: bool| {
            for (key, value) in map {
                let index = match key.strip_prefix("s:").and_then(|rest| rest.parse::<usize>().ok()) {
                    Some(number) if number < self.slide_count => number,
                    _ => continue,
                };
                let pos = ensure(list, index);
                let number = js_number(Some(&value));
                if number.is_finite() {
                    if target { list[pos].1 = Some(number); } else { list[pos].2 = Some(number); }
                }
            }
        };
        apply_numeric(&mut by_index, self.targets(), true);
        apply_numeric(&mut by_index, self.actual(), false);
        apply_stable(&mut by_index, self.data["rehearsal"]["targetKeys"].as_object().cloned().unwrap_or_default(), true);
        apply_stable(&mut by_index, self.data["rehearsal"]["actualKeys"].as_object().cloned().unwrap_or_default(), false);
        by_index.sort_by_key(|(index, _, _)| *index);
        by_index
            .into_iter()
            .map(|(index, target, actual)| {
                let has_target = target.is_some();
                let has_actual = actual.is_some();
                let delta = match (target, actual) {
                    (Some(t), Some(a)) => a - t,
                    _ => 0.0,
                };
                let status = if !has_target || !has_actual {
                    "missing"
                } else if delta > 0.0 {
                    "over"
                } else if delta < 0.0 {
                    "under"
                } else {
                    "on"
                };
                let target_value = match target { Some(v) => json_number(v), None => Value::Null };
                let actual_value = match actual { Some(v) => json_number(v), None => Value::Null };
                json!({
                    "index": index,
                    "target": target_value,
                    "actual": actual_value,
                    "delta": json_number(delta),
                    "status": status
                })
            })
            .collect()
    }

    pub fn apply(&mut self) -> bool {
        let now = self.clock;
        self.data["rehearsal"]["appliedAt"] = json_number(now);
        self.statuses.push("slides-delivery-rehearsal-applied".to_string());
        true
    }
}

pub type MapView = serde_json::Map<String, Value>;

pub fn page_count(slide_count: &Value, per: &Value) -> i64 {
    let count = {
        let n = js_number(Some(slide_count));
        if n.is_finite() { n } else { 0.0 }
    }
    .max(0.0);
    let size = {
        let n = js_number(Some(per));
        if n.is_finite() && n != 0.0 { n } else { 1.0 }
    }
    .max(1.0);
    (count / size).ceil() as i64
}

pub fn allowed_per_page(data: &Value) -> i64 {
    let number = js_number(data.get("handouts").and_then(|h| h.get("perPage")));
    if [1.0, 2.0, 4.0, 6.0].contains(&number) { number as i64 } else { 4 }
}

pub fn set_per_page(data: &mut Value, value: &Value) -> i64 {
    let number = js_number(Some(value));
    if ![1.0, 2.0, 4.0, 6.0].contains(&number) {
        return allowed_per_page(data);
    }
    data["handouts"]["perPage"] = json_number(number);
    number as i64
}

pub struct RecordingModel {
    pub data: Value,
    pub clock: f64,
    pub started_at: f64,
    pub last_duration: f64,
    pub statuses: Vec<String>,
}

impl RecordingModel {
    pub fn new() -> Self {
        Self { data: blank(), clock: 0.0, started_at: 0.0, last_duration: 0.0, statuses: Vec::new() }
    }

    pub fn is_active(&self) -> bool {
        self.data["recording"]["active"].as_bool().unwrap_or(false)
    }

    pub fn elapsed(&self) -> f64 {
        if self.is_active() { self.clock - self.started_at } else { self.last_duration }
    }

    pub fn start(&mut self) -> bool {
        if self.is_active() {
            return false;
        }
        self.started_at = self.clock;
        self.data["recording"]["active"] = json!(true);
        self.data["recording"]["startedAt"] = json_number(self.started_at);
        self.statuses.push("slides-delivery-recording-started".to_string());
        true
    }

    pub fn stop(&mut self) -> bool {
        if !self.is_active() {
            return false;
        }
        self.last_duration = self.clock - self.started_at;
        self.data["recording"]["active"] = json!(false);
        self.data["recording"]["duration"] = json_number(self.last_duration);
        self.statuses.push("slides-delivery-recording-stopped".to_string());
        true
    }

    pub fn resume(&mut self) -> bool {
        let saved = self.data["recording"].clone();
        if saved.get("active").and_then(|v| v.as_bool()) != Some(true) {
            return false;
        }
        let started = js_num_or(saved.get("startedAt"), 0.0);
        self.started_at = if started == 0.0 { self.clock } else { started };
        let duration = js_num_or(saved.get("duration"), 0.0);
        self.last_duration = duration;
        true
    }
}

