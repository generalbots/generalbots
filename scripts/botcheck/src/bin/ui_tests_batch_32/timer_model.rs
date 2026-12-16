use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const STORAGE_KEY: &str = "gb-timer-state-v1";
const ELEMENT_IDS: [&str; 11] = [
    "timerDisplay",
    "timerStart",
    "timerPause",
    "timerResume",
    "timerLabel",
    "timerSessions",
    "timerPhase",
    "timerEnds",
    "timerNext",
    "timerModePrompt",
    "timerModePromptText",
];

#[derive(Clone, Default)]
pub struct TimerElement {
    pub text: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub from_min: i64,
    pub to_min: i64,
    pub from_label: Option<String>,
    pub to_label: Option<String>,
    pub at: i64,
    pub away: bool,
}

pub struct TimerEnv {
    pub clock: i64,
    store: BTreeMap<String, String>,
    elements: BTreeMap<String, TimerElement>,
    pub intervals: Vec<bool>,
    interval_id: Option<usize>,
    pub toasts: Vec<String>,
    pub notifications: Vec<String>,
    total_seconds: i64,
    remaining: i64,
    running: bool,
    sessions: i64,
    ends_at: Option<i64>,
    current_mode_min: i64,
    current_mode_label: Option<String>,
    current_mode_type: String,
    transition: Option<Transition>,
    completed_key: Option<i64>,
}

fn parse_int(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|value| value.trunc() as i64)),
        Value::String(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| value.trunc() as i64),
        _ => None,
    }
}

fn parse_float_int(value: Option<&Value>) -> Option<i64> {
    parse_int(value)
}

fn ceil_ms(diff_ms: i64) -> i64 {
    if diff_ms > 0 {
        (diff_ms + 999) / 1000
    } else {
        diff_ms / 1000
    }
}

fn next_mode_min(min: i64) -> i64 {
    if min == 5 {
        15
    } else if min == 15 {
        25
    } else {
        5
    }
}

fn label_for_min(min: i64) -> String {
    if min == 5 {
        "Short Break".to_string()
    } else if min == 15 {
        "Long Break".to_string()
    } else {
        "Focus".to_string()
    }
}

fn fill(template: &str, params: &[(&str, String)]) -> String {
    let mut output = template.to_string();
    for (name, value) in params {
        output = output.replace(&format!("{{{name}}}"), value);
    }
    output
}

fn format_duration(seconds: i64) -> String {
    let value = seconds.max(0);
    format!("{:02}:{:02}", value / 60, value % 60)
}

fn transition_text(item: &Transition) -> String {
    let from = item
        .from_label
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| label_for_min(item.from_min));
    let to = item
        .to_label
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| label_for_min(item.to_min));
    let template = if item.away {
        "{from} finished while you were away — {to} is ready"
    } else {
        "{from} complete — {to} is ready"
    };
    fill(template, &[("from", from), ("to", to)])
}

fn read_transition(raw: Option<&Value>) -> Option<Transition> {
    let raw = raw?.as_object()?;
    let from_min = parse_float_int(raw.get("fromMin"))?;
    let to_min = parse_float_int(raw.get("toMin"))?;
    if from_min <= 0 || next_mode_min(from_min) != to_min {
        return None;
    }
    let from_label = raw
        .get("fromLabel")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let to_label = raw
        .get("toLabel")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Some(Transition {
        from_min,
        to_min,
        from_label,
        to_label,
        at: parse_int(raw.get("at")).unwrap_or(0),
        away: raw.get("away").and_then(Value::as_bool) == Some(true),
    })
}

impl TimerEnv {
    pub fn new(clock: i64, saved: Option<Value>) -> Self {
        let mut elements = BTreeMap::new();
        for id in ELEMENT_IDS {
            elements.insert(id.to_string(), TimerElement::default());
        }
        let mut store = BTreeMap::new();
        if let Some(saved) = saved {
            store.insert(STORAGE_KEY.to_string(), saved.to_string());
        }
        let mut env = Self {
            clock,
            store,
            elements,
            intervals: Vec::new(),
            interval_id: None,
            toasts: Vec::new(),
            notifications: Vec::new(),
            total_seconds: 25 * 60,
            remaining: 25 * 60,
            running: false,
            sessions: 0,
            ends_at: None,
            current_mode_min: 25,
            current_mode_label: None,
            current_mode_type: "fixed".to_string(),
            transition: None,
            completed_key: None,
        };
        env.restore_state();
        env.update_chrome();
        env
    }

    pub fn advance(&mut self, millis: i64) {
        self.clock += millis;
    }

    pub fn text(&self, id: &str) -> String {
        self.elements
            .get(id)
            .map(|element| element.text.clone())
            .unwrap_or_default()
    }

    pub fn hidden(&self, id: &str) -> bool {
        self.elements
            .get(id)
            .map(|element| element.hidden)
            .unwrap_or(false)
    }

    pub fn state(&self) -> Result<Value, String> {
        let raw = self
            .store
            .get(STORAGE_KEY)
            .ok_or_else(|| "timer state was not saved".to_string())?;
        serde_json::from_str(raw).map_err(|error| format!("timer state JSON: {error}"))
    }

    fn set_text(&mut self, id: &str, value: String) {
        if let Some(element) = self.elements.get_mut(id) {
            element.text = value;
        }
    }

    fn set_hidden(&mut self, id: &str, hidden: bool) {
        if let Some(element) = self.elements.get_mut(id) {
            element.hidden = hidden;
        }
    }

    fn clear_interval(&mut self) {
        if let Some(id) = self.interval_id.take() {
            if id > 0 && id <= self.intervals.len() {
                self.intervals[id - 1] = false;
            }
        }
    }

    fn start_interval(&mut self) {
        self.clear_interval();
        self.intervals.push(true);
        self.interval_id = Some(self.intervals.len());
    }

    fn current_mode_label(&self) -> String {
        self.current_mode_label
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| label_for_min(self.current_mode_min))
    }

    fn load_state(&self) -> Option<Value> {
        let raw = self.store.get(STORAGE_KEY)?;
        serde_json::from_str(raw).ok()
    }

    fn save_state(&mut self) {
        let remaining = if self.running {
            match self.ends_at {
                Some(ends_at) => ceil_ms(ends_at - self.clock).max(0),
                None => self.remaining,
            }
        } else {
            self.remaining
        };
        let transition = match &self.transition {
            Some(item) => json!({
                "fromMin": item.from_min,
                "toMin": item.to_min,
                "fromLabel": item.from_label.clone(),
                "toLabel": item.to_label.clone(),
                "at": item.at,
                "away": item.away,
            }),
            None => Value::Null,
        };
        let value = json!({
            "totalSeconds": self.total_seconds,
            "remaining": remaining,
            "running": self.running,
            "endsAt": self.ends_at,
            "sessions": self.sessions,
            "modeMin": self.current_mode_min,
            "modeLabel": self.current_mode_label.clone(),
            "modeType": self.current_mode_type.clone(),
            "routineId": Value::Null,
            "transition": transition,
        });
        self.store
            .insert(STORAGE_KEY.to_string(), value.to_string());
    }

    fn sync_sessions(&mut self) {
        if self.sessions > 0 {
            let text = if self.sessions == 1 {
                "1 session completed".to_string()
            } else {
                fill(
                    "{count} sessions completed",
                    &[("count", self.sessions.to_string())],
                )
            };
            self.set_text("timerSessions", text);
        }
    }

    fn update_display(&mut self) {
        let value = self.remaining.max(0);
        let text = format!("{:02}:{:02}", value / 60, value % 60);
        self.set_text("timerDisplay", text);
    }

    fn update_chrome(&mut self) {
        let paused = !self.running && self.remaining > 0 && self.remaining < self.total_seconds;
        let current_label = self.current_mode_label();
        let label = if paused {
            fill("{mode} · Paused", &[("mode", current_label.clone())])
        } else {
            current_label.clone()
        };
        self.set_text("timerLabel", label);
        let phase = match &self.transition {
            Some(item) => transition_text(item),
            None => fill("Active phase: {mode}", &[("mode", current_label)]),
        };
        self.set_text("timerPhase", phase);
        let ends = if self.transition.is_some() {
            "Tap Start when you are ready.".to_string()
        } else if self.running && self.ends_at.is_some() {
            fill(
                "Expected to finish at {time}",
                &[("time", "now".to_string())],
            )
        } else if paused {
            fill(
                "Paused with {time} left",
                &[("time", format_duration(self.remaining))],
            )
        } else {
            String::new()
        };
        self.set_text("timerEnds", ends);
        let upcoming = if self.transition.is_some() {
            self.current_mode_min
        } else {
            next_mode_min(self.current_mode_min)
        };
        let next = fill(
            "Next interval: {mode} ({minutes} min)",
            &[
                ("mode", label_for_min(upcoming)),
                ("minutes", upcoming.to_string()),
            ],
        );
        self.set_text("timerNext", next);
        self.set_hidden("timerStart", self.running || paused);
        self.set_hidden("timerPause", !self.running);
        self.set_hidden("timerResume", !paused);
    }

    fn apply_mode(&mut self, min: i64) {
        self.current_mode_min = min;
        self.current_mode_label = None;
        self.current_mode_type = "fixed".to_string();
        self.total_seconds = min * 60;
        self.remaining = self.total_seconds;
        self.running = false;
        self.ends_at = None;
        self.completed_key = None;
        self.transition = None;
        self.clear_interval();
        self.update_display();
        self.update_chrome();
        self.save_state();
    }

    fn enter_ready(&mut self, from_min: i64, at: Option<i64>, away: bool) {
        let to_min = next_mode_min(from_min);
        let from_label = self.current_mode_label();
        self.current_mode_min = to_min;
        self.current_mode_label = None;
        self.current_mode_type = "fixed".to_string();
        self.total_seconds = to_min * 60;
        self.remaining = self.total_seconds;
        self.running = false;
        self.ends_at = None;
        self.clear_interval();
        self.transition = Some(Transition {
            from_min,
            to_min,
            from_label: Some(from_label),
            to_label: Some(label_for_min(to_min)),
            at: at.unwrap_or(self.clock),
            away,
        });
        self.update_display();
        self.update_chrome();
        self.save_state();
    }

    fn complete_phase(&mut self, finished_at: Option<i64>, away: bool) {
        let key = finished_at.or(self.ends_at).unwrap_or(self.clock);
        if self.completed_key == Some(key) {
            return;
        }
        self.completed_key = Some(key);
        let from_min = self.current_mode_min;
        self.sessions += 1;
        self.sync_sessions();
        self.enter_ready(from_min, Some(key), away);
        let text = self
            .transition
            .as_ref()
            .map(transition_text)
            .unwrap_or_default();
        self.toasts.push(text.clone());
        self.notifications.push(text);
    }

    pub fn run_interval(&mut self, index: usize) {
        if self.intervals.get(index).copied().unwrap_or(false) {
            self.tick();
        }
    }

    fn tick(&mut self) {
        if self.running && self.ends_at.is_some() {
            let ends_at = self.ends_at.unwrap_or(self.clock);
            self.remaining = ceil_ms(ends_at - self.clock).max(0);
        } else {
            self.remaining -= 1;
        }
        if self.remaining <= 0 {
            self.remaining = 0;
            self.update_display();
            let ends_at = self.ends_at;
            self.complete_phase(ends_at, false);
            return;
        }
        self.update_display();
        self.update_chrome();
        self.save_state();
    }

    pub fn start(&mut self) {
        if self.running {
            return;
        }
        self.transition = None;
        if self.remaining <= 0 {
            self.remaining = self.total_seconds;
        }
        self.running = true;
        self.ends_at = Some(self.clock + self.remaining * 1000);
        self.start_interval();
        self.update_display();
        self.update_chrome();
        self.save_state();
    }

    pub fn destroy(&mut self) {
        self.save_state();
        self.clear_interval();
    }

    pub fn set_mode(&mut self, min: i64) -> bool {
        if min == self.current_mode_min && self.current_mode_type == "fixed" {
            return true;
        }
        if self.running || (self.remaining > 0 && self.remaining < self.total_seconds) {
            return false;
        }
        self.apply_mode(min);
        true
    }

    pub fn visibility_change(&mut self) {
        if !self.running || self.ends_at.is_none() {
            return;
        }
        let ends_at = self.ends_at.unwrap_or(self.clock);
        let left = ceil_ms(ends_at - self.clock);
        if left > 0 {
            self.remaining = left;
            self.update_display();
            self.update_chrome();
            return;
        }
        self.remaining = 0;
        self.update_display();
        self.complete_phase(Some(ends_at), true);
    }

    fn restore_state(&mut self) {
        let Some(state) = self.load_state() else {
            self.apply_mode(25);
            return;
        };
        if !state.is_object() {
            self.apply_mode(25);
            return;
        }
        self.current_mode_min = parse_float_int(state.get("modeMin")).unwrap_or(25);
        self.current_mode_label = state
            .get("modeLabel")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        self.current_mode_type = state
            .get("modeType")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if matches!(self.current_mode_min, 5 | 15 | 25) {
                    "fixed".to_string()
                } else {
                    "custom".to_string()
                }
            });
        self.total_seconds = match parse_int(state.get("totalSeconds")) {
            Some(value) if value != 0 => value,
            _ => self.current_mode_min * 60,
        };
        self.sessions = parse_int(state.get("sessions")).unwrap_or(0);
        self.sync_sessions();
        self.transition = read_transition(state.get("transition"));
        if self
            .transition
            .as_ref()
            .map(|item| item.to_min != self.current_mode_min)
            .unwrap_or(false)
        {
            self.transition = None;
        }
        if self.transition.is_some() {
            let clock = self.clock;
            if let Some(item) = self.transition.as_mut() {
                if clock - item.at > 60000 {
                    item.away = true;
                }
            }
        }
        let ends_value = parse_int(state.get("endsAt"));
        if state.get("running").and_then(Value::as_bool) == Some(true) {
            if let Some(deadline) = ends_value {
                let rem = ceil_ms(deadline - self.clock);
                if rem > 0 {
                    self.transition = None;
                    self.remaining = rem;
                    self.running = true;
                    self.ends_at = Some(deadline);
                    self.update_display();
                    self.update_chrome();
                    self.start_interval();
                    return;
                }
                self.remaining = 0;
                self.running = false;
                self.ends_at = Some(deadline);
                self.update_display();
                self.complete_phase(Some(deadline), true);
                return;
            }
        }
        self.running = false;
        self.ends_at = None;
        self.remaining = parse_int(state.get("remaining")).unwrap_or(self.total_seconds);
        if self.remaining < 0 {
            self.remaining = self.total_seconds;
        }
        if self.transition.is_some() {
            self.total_seconds = self.current_mode_min * 60;
            self.remaining = self.total_seconds;
        } else if self.remaining == 0 {
            self.enter_ready(self.current_mode_min, Some(self.clock), false);
            return;
        }
        self.update_display();
        self.update_chrome();
    }
}
