use crate::apps_ui::batch_31::folder_root::support::read_repo;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn js_number(value: f64) -> String {
    format!("{value}")
}

fn normalize_decimal(value: &str) -> String {
    let pattern = match Regex::new(r"(\d),(\d)") {
        Ok(pattern) => pattern,
        Err(_) => return value.to_string(),
    };
    pattern.replace_all(value, "${1}.${2}").to_string()
}

#[derive(Clone, Debug, PartialEq)]
struct HistoryEntry {
    expr: String,
    result: String,
    value: Option<f64>,
    mode: String,
    angle: String,
    units: String,
    ts: i64,
}

impl HistoryEntry {
    fn legacy(expr: &str, result: &str, angle: &str) -> Self {
        Self {
            expr: expr.to_string(),
            result: result.to_string(),
            value: None,
            mode: "standard".to_string(),
            angle: angle.to_string(),
            units: String::new(),
            ts: 0,
        }
    }

    fn to_value(&self) -> Value {
        json!({
            "expr": self.expr,
            "result": self.result,
            "value": match self.value {
                Some(value) if value.is_finite() => json!(value),
                _ => Value::Null,
            },
            "mode": self.mode,
            "angle": self.angle,
            "units": self.units,
            "ts": self.ts
        })
    }

    fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        Some(Self {
            expr: text("expr"),
            result: text("result"),
            value: object.get("value").and_then(Value::as_f64),
            mode: text("mode"),
            angle: text("angle"),
            units: text("units"),
            ts: object.get("ts").and_then(Value::as_i64).unwrap_or(0),
        })
    }
}

struct MockEngine {
    calls: Vec<(String, String)>,
}

impl MockEngine {
    fn new() -> Self {
        Self { calls: Vec::new() }
    }

    fn evaluate(&mut self, expr: &str, angle: &str) -> Result<f64, String> {
        self.calls.push((expr.to_string(), angle.to_string()));
        if expr == "bad" {
            return Err("bad expression".to_string());
        }
        Ok(0.1 + 0.2)
    }
}

struct CalcApp {
    tab: String,
    angle: String,
    history: Vec<HistoryEntry>,
    store: BTreeMap<String, String>,
    engine: MockEngine,
}

impl CalcApp {
    fn new() -> Self {
        Self {
            tab: "standard".to_string(),
            angle: "deg".to_string(),
            history: Vec::new(),
            store: BTreeMap::new(),
            engine: MockEngine::new(),
        }
    }

    fn history_key() -> String {
        "gb-calc-history:anonymous".to_string()
    }

    fn read_store(&self, key: &str) -> Value {
        self.store
            .get(key)
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .unwrap_or(Value::Null)
    }

    fn write_store(&mut self, key: &str, value: &Value) {
        self.store.insert(key.to_string(), value.to_string());
    }

    fn load_state(&mut self) {
        let history = self.read_store(&Self::history_key());
        self.history = match history.as_array() {
            Some(items) => items
                .iter()
                .map(|item| {
                    if item.is_object() {
                        HistoryEntry::from_value(item)
                    } else {
                        let text = item.as_str().map(str::to_string).unwrap_or_else(|| item.to_string());
                        Some(HistoryEntry {
                            expr: text.clone(),
                            result: text,
                            value: None,
                            mode: "standard".to_string(),
                            angle: "deg".to_string(),
                            units: String::new(),
                            ts: 0,
                        })
                    }
                })
                .filter_map(|entry| entry)
                .collect(),
            None => Vec::new(),
        };
        let angle = self
            .read_store("gb-calc-angle:anonymous")
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| "deg".to_string());
        self.angle = if angle == "rad" { "rad".to_string() } else { "deg".to_string() };
    }

    fn push_history(&mut self, expr: &str, result: &str, value: Option<f64>, mode: Option<&str>, angle: Option<&str>) -> HistoryEntry {
        let item = HistoryEntry {
            expr: expr.to_string(),
            result: result.to_string(),
            value: match value {
                Some(number) if number.is_finite() => Some(number),
                _ => None,
            },
            mode: mode.map(str::to_string).unwrap_or_else(|| self.tab.clone()),
            angle: angle.map(str::to_string).unwrap_or_else(|| self.angle.clone()),
            units: String::new(),
            ts: 0,
        };
        self.history.insert(0, item.clone());
        if self.history.len() > 50 {
            self.history.truncate(50);
        }
        let values: Vec<Value> = self.history.iter().map(HistoryEntry::to_value).collect();
        self.write_store(&Self::history_key(), &Value::Array(values));
        item
    }

    fn history_value(&mut self, item: Option<&HistoryEntry>) -> String {
        let item = match item {
            Some(item) => item,
            None => return String::new(),
        };
        if let Some(value) = item.value {
            if value.is_finite() {
                return js_number(value);
            }
        }
        if !item.expr.is_empty() {
            let angle = if item.angle == "rad" { "rad" } else { "deg" };
            let normalized = normalize_decimal(&item.expr);
            if let Ok(raw) = self.engine.evaluate(&normalized, angle) {
                if raw.is_finite() {
                    return js_number(raw);
                }
            }
        }
        item.result.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_app() -> CalcApp {
        let mut app = CalcApp::new();
        app.tab = "scientific".to_string();
        app.angle = "rad".to_string();
        app
    }

    #[test]
    fn history_keeps_raw_value_and_round_trips_local_storage() {
        let mut app = fixture_app();
        let pushed = app.push_history("1/3", "0.333333333333", Some(1.0 / 3.0), Some("scientific"), Some("rad"));
        assert_eq!(pushed.value, Some(1.0 / 3.0), "the raw value is persisted");
        assert_eq!(pushed.result, "0.333333333333", "the display label stays rounded");
        assert_eq!(pushed.mode, "scientific", "the tab is recorded");
        assert_eq!(pushed.angle, "rad", "the angle unit is recorded");
        let raw = app.store.get(&CalcApp::history_key()).cloned().unwrap_or_default();
        let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
        assert_eq!(
            parsed.get(0).and_then(|entry| entry.get("value")).and_then(Value::as_f64),
            Some(1.0 / 3.0),
            "the raw value survives the localStorage JSON round trip"
        );
    }

    #[test]
    fn stored_raw_value_wins_without_reevaluating() {
        let mut app = fixture_app();
        let pushed = app.push_history("1/3", "0.333333333333", Some(1.0 / 3.0), Some("scientific"), Some("rad"));
        app.engine.calls.clear();
        assert_eq!(app.history_value(Some(&pushed)), js_number(1.0 / 3.0));
        assert_eq!(app.engine.calls.len(), 0, "a stored raw value needs no re-evaluation");
    }

    #[test]
    fn legacy_entry_replays_expression_at_recorded_angle() {
        let mut app = fixture_app();
        app.engine.calls.clear();
        let legacy = HistoryEntry::legacy("0.1+0.2", "0.3", "deg");
        assert_eq!(app.history_value(Some(&legacy)), js_number(0.1 + 0.2));
        assert_eq!(app.engine.calls.len(), 1, "the legacy expression is evaluated once");
        assert_eq!(app.engine.calls[0].0, "0.1+0.2", "the stored expression is replayed");
        assert_eq!(app.engine.calls[0].1, "deg", "the recorded angle is used");

        app.engine.calls.clear();
        app.angle = "deg".to_string();
        let sine = HistoryEntry::legacy("sin(30)", "0.5", "rad");
        let _ = app.history_value(Some(&sine));
        assert_eq!(app.engine.calls[0].1, "rad", "legacy entries keep their angle");

        app.engine.calls.clear();
        let bad = HistoryEntry::legacy("bad", "3.14", "deg");
        assert_eq!(app.history_value(Some(&bad)), "3.14", "the rounded label is the last resort");
        assert_eq!(app.history_value(None), "", "a missing entry yields no input");
    }

    #[test]
    fn legacy_string_history_migrates_without_faking_precision() {
        let mut app = CalcApp::new();
        app.store.insert(
            CalcApp::history_key(),
            "[\"2+2\"]".to_string(),
        );
        app.load_state();
        assert_eq!(app.history.len(), 1, "a legacy history row is kept");
        assert_eq!(app.history[0].expr, "2+2", "the legacy expression is readable");
        assert_eq!(app.history[0].result, "2+2", "the legacy label is readable");
        assert_eq!(app.history[0].value, None, "a legacy label is never marked precise");
    }

    #[test]
    fn wiring_keeps_reuse_actions_and_module_order() {
        let render = read_repo("botui/ui/suite/calculator/modules/02_render.js");
        assert!(render.contains("data-history-edit"), "the expression exposes an edit action");
        assert!(render.contains("data-history-insert"), "the result exposes an insert action");
        let events = read_repo("botui/ui/suite/calculator/modules/03_events.js");
        assert!(events.contains("e.target.closest(\"button\")"));
        let html = read_repo("botui/ui/suite/calculator/calculator.html");
        let engine_pos = html.find("/suite/js/calculator-engine.js").unwrap_or(usize::MAX);
        let events_pos = html
            .find("/suite/calculator/modules/03_events.js")
            .unwrap_or(usize::MAX);
        assert!(engine_pos < events_pos, "the engine loads before the history handlers");
    }
}
