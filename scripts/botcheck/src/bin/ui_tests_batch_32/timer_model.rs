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

#[path = "timer_model/part2.rs"]
mod part2;
