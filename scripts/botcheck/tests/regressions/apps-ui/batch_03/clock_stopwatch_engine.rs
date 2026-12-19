//! Stopwatch engine port of `botui/ui/suite/clock/clock-modes.js` (#3532).

use crate::apps_ui::batch_03::folder_root::isolation::{apply_identity, current_scope, write_allowed, User};
use crate::apps_ui::batch_03::folder_root::util::{storage_get, storage_remove, storage_set, SharedStorage};
use serde_json::{Map, Number, Value};
use std::cell::Cell;
use std::rc::Rc;

const STOPWATCH_KEY: &str = "gb-clock-stopwatch:";

struct SavedStopwatch {
    running: bool,
    started_at: f64,
    accumulated: f64,
}

fn pad(value: i64, width: usize) -> String {
    let text = value.abs().to_string();
    let padded = format!("{text:0>width$}");
    if value < 0 {
        format!("-{padded}")
    } else {
        padded
    }
}

pub fn format_stopwatch(ms: f64) -> String {
    let minutes = (ms / 60000.0).floor() as i64;
    let seconds = ((ms % 60000.0) / 1000.0).floor() as i64;
    let tenths = ((ms % 1000.0) / 100.0).floor() as i64;
    format!(
        "{}:{}.{}",
        pad(minutes, 2),
        pad(seconds, 2),
        tenths.clamp(0, 9)
    )
}

fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64 {
        Value::Number(Number::from(number as i64))
    } else {
        Number::from_f64(number)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

fn js_number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed.parse::<f64>().ok()
            }
        }
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "null".to_string(),
        other => other.to_string(),
    }
}

pub struct ClockApp {
    storage: SharedStorage,
    now: Rc<Cell<i64>>,
    captured_scope: Option<String>,
    running: bool,
    started_at: f64,
    accumulated: f64,
    timer_armed: bool,
    display: String,
    button: String,
}

impl ClockApp {
    fn scope_is_current(&mut self) -> bool {
        let current = current_scope(&self.storage);
        let captured_empty = self
            .captured_scope
            .as_deref()
            .map_or(true, |scope| scope.is_empty());
        if captured_empty {
            self.captured_scope = Some(current);
            return true;
        }
        if current.is_empty() {
            return false;
        }
        let captured = self.captured_scope.clone().unwrap_or_default();
        write_allowed(&self.storage, &captured)
    }

    fn load_stopwatch(&mut self) -> Option<SavedStopwatch> {
        if !self.scope_is_current() {
            return None;
        }
        let scope = self.captured_scope.clone().unwrap_or_default();
        let storage_scope = if scope.is_empty() {
            "anonymous".to_string()
        } else {
            scope.clone()
        };
        let raw = storage_get(&self.storage, &format!("{STOPWATCH_KEY}{storage_scope}"))?;
        if raw.is_empty() {
            return None;
        }
        let parsed: Value = serde_json::from_str(&raw).ok()?;
        let object = parsed.as_object()?;
        if let Some(saved_scope) = object.get("s") {
            if js_string(saved_scope) != scope {
                return None;
            }
        }
        let mut accumulated = js_number(object.get("accumulated")).unwrap_or(f64::NAN);
        if !accumulated.is_finite() || accumulated < 0.0 {
            accumulated = 0.0;
        }
        let started_at = js_number(object.get("startedAt")).unwrap_or(f64::NAN);
        let running = object.get("running") == Some(&Value::Bool(true))
            && started_at.is_finite()
            && started_at > 0.0;
        Some(SavedStopwatch {
            running,
            started_at: if running { started_at } else { 0.0 },
            accumulated,
        })
    }

    fn save_stopwatch(&mut self) -> bool {
        if !self.scope_is_current() {
            return false;
        }
        let scope = self.captured_scope.clone().unwrap_or_default();
        let storage_scope = if scope.is_empty() {
            "anonymous".to_string()
        } else {
            scope.clone()
        };
        let mut object = Map::new();
        object.insert("running".to_string(), Value::Bool(self.running));
        object.insert("startedAt".to_string(), number_value(self.started_at));
        object.insert("accumulated".to_string(), number_value(self.accumulated));
        object.insert("laps_version".to_string(), Value::from(1));
        object.insert("laps".to_string(), Value::Array(Vec::new()));
        object.insert("s".to_string(), Value::String(scope));
        let encoded = Value::Object(object).to_string();
        storage_set(
            &self.storage,
            &format!("{STOPWATCH_KEY}{storage_scope}"),
            &encoded,
        );
        true
    }

    fn clear_stopwatch(&mut self) {
        if !self.scope_is_current() {
            return;
        }
        let scope = self.captured_scope.clone().unwrap_or_default();
        let storage_scope = if scope.is_empty() {
            "anonymous".to_string()
        } else {
            scope
        };
        storage_remove(&self.storage, &format!("{STOPWATCH_KEY}{storage_scope}"));
    }

    fn render_stopwatch(&mut self) {
        let now = self.now.get() as f64;
        let running_ms = if self.running {
            (now - self.started_at).max(0.0)
        } else {
            0.0
        };
        let elapsed = self.accumulated + running_ms;
        self.display = format_stopwatch(elapsed);
    }

    fn restore_stopwatch(&mut self) {
        self.timer_armed = false;
        let saved = self.load_stopwatch();
        match saved {
            Some(saved) => {
                self.running = saved.running;
                self.started_at = saved.started_at;
                self.accumulated = saved.accumulated;
            }
            None => {
                self.running = false;
                self.started_at = 0.0;
                self.accumulated = 0.0;
            }
        }
        self.button = if self.running { "Pause" } else { "Start" }.to_string();
        if self.running {
            self.timer_armed = true;
        }
    }

    pub fn bind(&mut self) {
        self.restore_stopwatch();
        self.render_stopwatch();
    }

    pub fn rebind(&mut self) {
        self.bind();
    }

    pub fn start(&mut self) {
        if self.running {
            let now = self.now.get() as f64;
            self.accumulated += (now - self.started_at).max(0.0);
            self.running = false;
            self.started_at = 0.0;
            self.button = "Start".to_string();
            self.timer_armed = false;
        } else {
            self.started_at = self.now.get() as f64;
            self.running = true;
            self.button = "Pause".to_string();
            self.timer_armed = true;
        }
        self.save_stopwatch();
        self.render_stopwatch();
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.started_at = 0.0;
        self.accumulated = 0.0;
        self.timer_armed = false;
        self.clear_stopwatch();
        self.button = "Start".to_string();
        self.render_stopwatch();
    }

    pub fn destroy(&mut self) {
        self.timer_armed = false;
        self.save_stopwatch();
    }

    pub fn tick(&mut self) {
        if self.timer_armed {
            self.render_stopwatch();
        }
    }

    pub fn display(&self) -> &str {
        &self.display
    }

    pub fn button(&self) -> &str {
        &self.button
    }

    pub fn intervals_count(&self) -> usize {
        if self.timer_armed {
            1
        } else {
            0
        }
    }
}

pub fn open_clock(
    storage: SharedStorage,
    now: Rc<Cell<i64>>,
    user: Option<&User>,
) -> ClockApp {
    if let Some(user) = user {
        apply_identity(&storage, user);
    }
    let mut app = ClockApp {
        storage,
        now,
        captured_scope: None,
        running: false,
        started_at: 0.0,
        accumulated: 0.0,
        timer_armed: false,
        display: String::new(),
        button: String::new(),
    };
    app.bind();
    app
}

