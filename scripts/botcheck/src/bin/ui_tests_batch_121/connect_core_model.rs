//! Deterministic Rust model of `66_connect_core.js`.

use serde_json::{json, Value};
use std::collections::HashMap;

pub const CONNECTOR_TYPES: &[&str] = &["csv", "rest", "postgres", "mysql", "drive", "gsheet"];
pub const STEP_TYPES: &[&str] = &["select", "filter", "rename", "type", "unpivot", "group"];
pub const FREQUENCIES: &[&str] = &["daily", "weekly", "monthly"];

pub fn field(value: &Value, key: &str) -> Value {
    match value.get(key) {
        Some(found) => found.clone(),
        None => Value::Null,
    }
}

pub fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|v| v != 0.0 && !v.is_nan()).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

pub fn js_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(flag) => {
            if *flag { 1.0 } else { 0.0 }
        }
        Value::Number(number) => number.as_f64().unwrap_or(f64::NAN),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                trimmed.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

pub fn text(value: &Value, max: usize) -> String {
    js_string(value).chars().take(max).collect()
}

pub fn one_of(value: &str, allowed: &[&str], fallback: &str) -> String {
    if allowed.iter().any(|item| *item == value) {
        value.to_string()
    } else {
        fallback.to_string()
    }
}

pub fn default_parameters() -> Value {
    json!([
        {
            "id": "p-date-from", "key": "dateFrom", "kind": "date",
            "labelKey": "sheet-connect-param-date-from", "labelFallback": "Date from",
            "promptKey": "sheet-connect-param-prompt-date", "promptFallback": "Start of the reporting period",
            "defaultValue": "2026-03-01", "value": "2026-03-01"
        },
        {
            "id": "p-date-to", "key": "dateTo", "kind": "date",
            "labelKey": "sheet-connect-param-date-to", "labelFallback": "Date to",
            "promptKey": "sheet-connect-param-prompt-date", "promptFallback": "Start of the reporting period",
            "defaultValue": "2026-03-31", "value": "2026-03-31"
        },
        {
            "id": "p-region", "key": "region", "kind": "text",
            "labelKey": "sheet-connect-param-region", "labelFallback": "Region",
            "promptKey": "sheet-connect-param-prompt-region", "promptFallback": "Region to filter, or leave blank for all",
            "defaultValue": "", "value": ""
        }
    ])
}

pub fn empty_state() -> Value {
    json!({
        "version": 1,
        "localOnly": true,
        "connectors": [],
        "allowlist": ["data.example.com"],
        "steps": [],
        "parameters": default_parameters(),
        "schedule": {
            "enabled": true, "frequency": "daily", "hour": 6, "timezone": "UTC",
            "notifyOnFailure": true, "lastRefreshAt": null, "nextRefreshAt": null,
            "lastStatus": "never", "lastError": ""
        },
        "snapshot": null,
        "audit": [],
        "offline": false,
        "activeConnectorId": null,
        "selectedCell": null
    })
}

fn normalize_connector(raw: &Value) -> Option<Value> {
    let object = raw.as_object()?;
    let id = field(&Value::Object(object.clone()), "id");
    if !js_truthy(&id) {
        return None;
    }
    let raw_type = js_string(&field(&Value::Object(object.clone()), "type"));
    let config = match object.get("config") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    Some(json!({
        "id": text(&id, 60),
        "name": text(&field(&Value::Object(object.clone()), "name"), 80),
        "type": one_of(&raw_type, CONNECTOR_TYPES, "csv"),
        "config": config,
        "createdAt": text(&field(&Value::Object(object.clone()), "createdAt"), 40)
    }))
}

fn normalize_step(raw: &Value) -> Option<Value> {
    let object = raw.as_object()?;
    let value = Value::Object(object.clone());
    let id = field(&value, "id");
    if !js_truthy(&id) {
        return None;
    }
    let raw_type = js_string(&field(&value, "type"));
    let enabled = match object.get("enabled") {
        Some(Value::Bool(false)) => false,
        _ => true,
    };
    let config = match object.get("config") {
        Some(config) if config.is_object() => config.clone(),
        _ => json!({}),
    };
    Some(json!({
        "id": text(&id, 60),
        "type": one_of(&raw_type, STEP_TYPES, "select"),
        "enabled": enabled,
        "config": config
    }))
}

fn normalize_parameter(raw: &Value, index: usize) -> Value {
    let defaults = default_parameters();
    let base = defaults
        .as_array()
        .and_then(|items| items.get(index).cloned())
        .unwrap_or(Value::Null);
    let object = match raw.as_object() {
        Some(found) => found,
        None => return base,
    };
    let value = Value::Object(object.clone());
    let kind = js_string(&field(&value, "kind"));
    json!({
        "id": text(&field(&value, "id"), 60),
        "key": text(&field(&value, "key"), 40),
        "kind": one_of(&kind, &["date", "text"], "text"),
        "labelKey": text(&field(&value, "labelKey"), 80),
        "labelFallback": text(&field(&value, "labelFallback"), 80),
        "promptKey": text(&field(&value, "promptKey"), 80),
        "promptFallback": text(&field(&value, "promptFallback"), 120),
        "defaultValue": text(&field(&value, "defaultValue"), 120),
        "value": text(&field(&value, "value"), 120)
    })
}

pub fn normalize(raw: &Value) -> Value {
    let mut base = empty_state();
    let object = match raw.as_object() {
        Some(found) => found,
        None => return base,
    };
    let mut root = base.as_object_mut().map(|m| std::mem::take(m)).unwrap_or_default();
    if let Some(Value::Array(items)) = object.get("connectors") {
        let kept: Vec<Value> = items.iter().filter_map(normalize_connector).take(40).collect();
        root.insert("connectors".to_string(), Value::Array(kept));
    }
    if let Some(Value::Array(items)) = object.get("allowlist") {
        let kept: Vec<Value> = items
            .iter()
            .map(|host| Value::String(text(host, 200).to_lowercase()))
            .filter(|host| match host.as_str() {
                Some(text) => !text.is_empty(),
                None => false,
            })
            .take(100)
            .collect();
        root.insert("allowlist".to_string(), Value::Array(kept));
    }
    if let Some(Value::Array(items)) = object.get("steps") {
        let kept: Vec<Value> = items.iter().filter_map(normalize_step).take(60).collect();
        root.insert("steps".to_string(), Value::Array(kept));
    }
    if let Some(Value::Array(items)) = object.get("parameters") {
        let mut parameters: Vec<Value> = items
            .iter()
            .take(20)
            .enumerate()
            .map(|(index, item)| normalize_parameter(item, index))
            .filter(|parameter| {
                parameter.get("key").and_then(|key| key.as_str()).map(|key| !key.is_empty()).unwrap_or(false)
            })
            .collect();
        if parameters.is_empty() {
            parameters = default_parameters().as_array().cloned().unwrap_or_default();
        }
        root.insert("parameters".to_string(), Value::Array(parameters));
    }
    if let Some(schedule) = object.get("schedule").and_then(|s| s.as_object()) {
        let s = Value::Object(schedule.clone());
        let frequency = one_of(&js_string(&field(&s, "frequency")), FREQUENCIES, "daily");
        let hour_value = match schedule.get("hour") {
            Some(value) => js_number(value),
            None => f64::NAN,
        };
        let hour = if hour_value.is_finite() {
            let floored = hour_value.floor();
            let clamped = floored.min(23.0).max(0.0);
            clamped as i64
        } else {
            6
        };
        let timezone = match text(&field(&s, "timezone"), 60) {
            value if !value.is_empty() => value,
            _ => "UTC".to_string(),
        };
        let last_refresh = if js_truthy(&field(&s, "lastRefreshAt")) {
            Value::String(text(&field(&s, "lastRefreshAt"), 40))
        } else {
            Value::Null
        };
        let next_refresh = if js_truthy(&field(&s, "nextRefreshAt")) {
            Value::String(text(&field(&s, "nextRefreshAt"), 40))
        } else {
            Value::Null
        };
        let normalized = json!({
            "enabled": js_truthy(&field(&s, "enabled")),
            "frequency": frequency,
            "hour": hour,
            "timezone": timezone,
            "notifyOnFailure": js_truthy(&field(&s, "notifyOnFailure")),
            "lastRefreshAt": last_refresh,
            "nextRefreshAt": next_refresh,
            "lastStatus": one_of(&js_string(&field(&s, "lastStatus")), &["never", "success", "failed"], "never"),
            "lastError": text(&field(&s, "lastError"), 200)
        });
        root.insert("schedule".to_string(), normalized);
    }
    let simulated_snapshot = object
        .get("snapshot")
        .and_then(|snapshot| snapshot.as_object())
        .and_then(|snapshot| snapshot.get("simulated"))
        .map(|value| matches!(value, Value::Bool(true)))
        .unwrap_or(false);
    let snapshot = match object.get("snapshot") {
        Some(snapshot) if snapshot.is_object() && !simulated_snapshot => snapshot.clone(),
        _ => Value::Null,
    };
    root.insert("snapshot".to_string(), snapshot);
    if let (Some(Value::Array(items)), false) = (object.get("audit"), simulated_snapshot) {
        root.insert("audit".to_string(), Value::Array(items.iter().take(200).cloned().collect()));
    } else if simulated_snapshot {
        root.insert("audit".to_string(), json!([]));
    }
    root.insert("offline".to_string(), Value::Bool(js_truthy(&field(&Value::Object(object.clone()), "offline"))));
    let active = field(&Value::Object(object.clone()), "activeConnectorId");
    root.insert(
        "activeConnectorId".to_string(),
        if js_truthy(&active) { Value::String(text(&active, 60)) } else { Value::Null },
    );
    let selected = field(&Value::Object(object.clone()), "selectedCell");
    root.insert(
        "selectedCell".to_string(),
        if selected.is_object() { selected } else { Value::Null },
    );
    base = Value::Object(root);
    base
}

pub fn sheet_id(injected_core: Option<&str>, loaded_sheet: Option<&str>) -> String {
    if let Some(id) = injected_core {
        if !id.is_empty() {
            return id.to_string();
        }
    }
    if let Some(id) = loaded_sheet {
        if !id.is_empty() {
            return id.to_string();
        }
    }
    "current".to_string()
}

pub fn storage_key(sheet_id_value: &str) -> String {
    format!("gb-sheet-connect:{sheet_id_value}")
}

pub fn state_from_store(store: &HashMap<String, String>, key: &str) -> Value {
    match store.get(key) {
        None => empty_state(),
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(parsed) => normalize(&parsed),
            Err(_) => empty_state(),
        },
    }
}

pub fn save_to_store(store: &mut HashMap<String, String>, key: &str, next: &Value) -> bool {
    match serde_json::to_string(next) {
        Ok(text) => {
            store.insert(key.to_string(), text);
            true
        }
        Err(_) => false,
    }
}
