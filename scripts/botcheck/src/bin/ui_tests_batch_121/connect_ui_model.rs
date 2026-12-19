//! Deterministic Rust model of `67_connect_connectors.js` and `68_connect_query.js`.

use super::connect_core_model::{
    field, js_string, js_truthy, CONNECTOR_TYPES,
};
use super::connect_feed_model::host_of;
use regex::Regex;
use serde_json::{json, Value};

pub const CONNECTOR_TYPES_LIST: &[(&str, &str, &str)] = &[
    ("csv", "sheet-connect-type-csv", "CSV / TSV URL"),
    ("rest", "sheet-connect-type-rest", "REST / JSON (paginated)"),
    ("postgres", "sheet-connect-type-postgres", "PostgreSQL (Vault credential)"),
    ("mysql", "sheet-connect-type-mysql", "MySQL (Vault credential)"),
    ("drive", "sheet-connect-type-drive", "Drive file"),
    ("gsheet", "sheet-connect-type-gsheet", "Google Sheets import"),
];
pub const VAULT_TYPES: &[&str] = &["postgres", "mysql"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusMessage {
    pub message: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ctx {
    pub statuses: Vec<StatusMessage>,
    pub renders: usize,
}

impl Ctx {
    pub fn set_status(&mut self, key: &str, is_error: bool) {
        self.statuses.push(StatusMessage {
            message: format!("{{{key}}}"),
            is_error,
        });
    }

    pub fn rerender(&mut self) {
        self.renders += 1;
    }
}

pub fn new_draft(type_value: Option<&str>) -> Value {
    let chosen = match type_value {
        Some(value) if !value.is_empty() => value,
        _ => "csv",
    };
    json!({
        "name": "", "type": chosen, "url": "", "param": "page", "path": "",
        "sheet": "", "credentialRef": "", "host": ""
    })
}

fn secret_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    lower.contains("password")
        || lower.contains("passwd")
        || lower.contains("secret")
        || lower.contains("token")
        || lower.contains("key")
        || lower.contains("credential")
}

pub fn validate_connector(fields_value: &Value, target: &Value) -> Value {
    let fields = if fields_value.is_object() { fields_value.clone() } else { json!({}) };
    let mut errors: Vec<Value> = Vec::new();
    if js_string(&field(&fields, "name")).trim().is_empty() {
        errors.push(json!({
            "key": "sheet-connect-validation-name",
            "fallback": "Enter a connector name."
        }));
    }
    let connector_type = js_string(&field(&fields, "type"));
    if !CONNECTOR_TYPES.iter().any(|item| *item == connector_type.as_str()) {
        errors.push(json!({
            "key": "sheet-connect-validation-type",
            "fallback": "Choose a connector type."
        }));
    }
    if connector_type == "csv" || connector_type == "rest" {
        let url = js_string(&field(&fields, "url")).trim().to_string();
        let host = host_of(&Value::String(url.clone()));
        let scheme_ok = match Regex::new(r"(?i)^https?://") {
            Ok(rx) => rx.is_match(&url),
            Err(_) => false,
        };
        if !scheme_ok || host.is_empty() {
            errors.push(json!({
                "key": "sheet-connect-validation-url",
                "fallback": "Enter a valid http(s) URL."
            }));
        } else if connector_type == "rest" {
            let allowlist = field(target, "allowlist");
            let approved = allowlist
                .as_array()
                .map(|items| items.iter().any(|item| js_string(item) == host))
                .unwrap_or(false);
            if !approved {
                errors.push(json!({
                    "key": "sheet-connect-allowlist-required",
                    "fallback": "Unapproved host: { $host }. Approve it first.",
                    "params": {"host": host.clone()},
                    "host": host
                }));
                errors.push(json!({
                    "key": "sheet-connect-host-blocked",
                    "fallback": "An unapproved host cannot be added as a connector."
                }));
            }
        }
    }
    if VAULT_TYPES.iter().any(|item| *item == connector_type.as_str()) {
        let reference = js_string(&field(&fields, "credentialRef")).trim().to_string();
        if !reference.starts_with("vault://") || reference.len() <= 8 {
            errors.push(json!({
                "key": "sheet-connect-validation-vault",
                "fallback": "Enter a vault:// credential reference; a secret value is not allowed."
            }));
        }
        if let Some(object) = fields.as_object() {
            for (key, value) in object {
                let content = if js_truthy(value) { js_string(value) } else { String::new() };
                if secret_key(key) && !content.is_empty() && !content.starts_with("vault://") {
                    errors.push(json!({
                        "key": "sheet-connect-validation-secret-value",
                        "fallback": "Credential values are not allowed; use a vault:// reference only."
                    }));
                }
            }
        }
    }
    if connector_type == "drive" || connector_type == "gsheet" {
        if js_string(&field(&fields, "path")).trim().is_empty() {
            errors.push(json!({
                "key": "sheet-connect-validation-path",
                "fallback": "Enter a file path or identifier."
            }));
        }
    }
    json!({"ok": errors.is_empty(), "errors": errors})
}

pub fn config_of(fields: &Value) -> Value {
    let connector_type = js_string(&field(fields, "type"));
    if connector_type == "csv" || connector_type == "rest" {
        let url = js_string(&field(fields, "url")).trim().to_string();
        let raw_param = js_string(&field(fields, "param"));
        let param = if raw_param.is_empty() {
            "page".to_string()
        } else {
            raw_param.trim().to_string()
        };
        let host = host_of(&Value::String(url.clone()));
        return json!({"url": url, "param": param, "host": host});
    }
    if VAULT_TYPES.iter().any(|item| *item == connector_type.as_str()) {
        return json!({
            "credentialRef": js_string(&field(fields, "credentialRef")).trim()
        });
    }
    json!({
        "path": js_string(&field(fields, "path")).trim(),
        "sheet": js_string(&field(fields, "sheet")).trim()
    })
}

fn base36(mut value: u64) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while value > 0 {
        let index = (value % 36) as usize;
        out.push(digits[index] as char);
        value /= 36;
    }
    out.iter().rev().collect()
}

pub fn make_id(prefix: &str, now_ms: i64, rand: f64) -> String {
    let bounded = if rand.is_finite() {
        let v = rand * 10000.0;
        if v < 0.0 { 0 } else { v.floor() as u64 }
    } else {
        0
    };
    format!("{prefix}-{}-{}", base36(now_ms.max(0) as u64), base36(bounded % 10000))
}

pub fn create(
    fields: &Value,
    editing_id: Option<&str>,
    state: &mut Value,
    ctx: &mut Ctx,
    now_ms: i64,
    rand: f64,
) -> Value {
    let valid = validate_connector(fields, state);
    let ok = valid.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        let first_key = valid
            .get("errors")
            .and_then(|v| v.as_array())
            .and_then(|items| items.first())
            .map(|error| js_string(&field(error, "key")))
            .unwrap_or_default();
        let first_fallback = valid
            .get("errors")
            .and_then(|v| v.as_array())
            .and_then(|items| items.first())
            .map(|error| js_string(&field(error, "fallback")))
            .unwrap_or_default();
        if !first_key.is_empty() {
            ctx.set_status(&first_key, true);
        } else {
            ctx.statuses.push(StatusMessage {
                message: first_fallback,
                is_error: true,
            });
        }
        return valid;
    }
    let connector_id = match editing_id {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => make_id("conn", now_ms, rand),
    };
    let name: String = js_string(&field(fields, "name"))
        .trim()
        .chars()
        .take(80)
        .collect();
    let connector = json!({
        "id": connector_id.clone(),
        "name": name,
        "type": js_string(&field(fields, "type")),
        "config": config_of(fields),
        "createdAt": format_z_ms(now_ms)
    });
    let mut connectors = field(state, "connectors").as_array().cloned().unwrap_or_default();
    if let Some(edit_id) = editing_id {
        if !edit_id.is_empty() {
            for item in connectors.iter_mut() {
                if js_string(&field(item, "id")).as_str() == edit_id {
                    *item = connector.clone();
                }
            }
        } else {
            connectors.push(connector.clone());
        }
    } else {
        connectors.push(connector.clone());
    }
    let active_before = js_truthy(&field(state, "activeConnectorId"));
    if let Some(map) = state.as_object_mut() {
        map.insert("connectors".to_string(), Value::Array(connectors));
        if !active_before {
            map.insert("activeConnectorId".to_string(), json!(connector_id));
        }
    }
    ctx.set_status("sheet-connect-connector-saved", false);
    ctx.rerender();
    json!({"ok": true, "connector": connector})
}

fn format_z_ms(now_ms: i64) -> String {
    let dt = super::connect_feed_model::from_seconds(now_ms.div_euclid(1000));
    let millis = now_ms.rem_euclid(1000);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second, millis
    )
}

pub fn activate(id: &str, state: &mut Value, ctx: &mut Ctx) {
    if let Some(map) = state.as_object_mut() {
        map.insert("activeConnectorId".to_string(), json!(id));
    }
    ctx.set_status("sheet-connect-connector-active", false);
    ctx.rerender();
}

pub fn remove(id: &str, state: &mut Value, ctx: &mut Ctx) {
    let connectors: Vec<Value> = field(state, "connectors")
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| js_string(&field(item, "id")).as_str() != id)
        .collect();
    let active_matches = js_string(&field(state, "activeConnectorId")) == id;
    let next_active = if active_matches {
        connectors.first().map(|item| field(item, "id")).unwrap_or(Value::Null)
    } else {
        field(state, "activeConnectorId")
    };
    if let Some(map) = state.as_object_mut() {
        map.insert("connectors".to_string(), Value::Array(connectors));
        map.insert("activeConnectorId".to_string(), next_active);
    }
    ctx.set_status("sheet-connect-connector-deleted", false);
    ctx.rerender();
}

pub fn approve(raw_host: &str, state: &mut Value, ctx: &mut Ctx) -> bool {
    let host = host_of(&Value::String(raw_host.to_string()));
    if host.is_empty() {
        ctx.set_status("sheet-connect-validation-host", true);
        return false;
    }
    let mut allowlist = field(state, "allowlist").as_array().cloned().unwrap_or_default();
    let mut added = false;
    if !allowlist.iter().any(|item| js_string(item) == host) {
        allowlist.push(Value::String(host));
        added = true;
    }
    if let Some(map) = state.as_object_mut() {
        map.insert("allowlist".to_string(), Value::Array(allowlist));
    }
    if added {
        ctx.set_status("sheet-connect-allowlist-added", false);
    } else {
        ctx.set_status("sheet-connect-allowlist-exists", false);
    }
    ctx.rerender();
    added
}

pub fn unapprove(host: &str, state: &mut Value, ctx: &mut Ctx) {
    let allowlist: Vec<Value> = field(state, "allowlist")
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| js_string(item) != host)
        .collect();
    if let Some(map) = state.as_object_mut() {
        map.insert("allowlist".to_string(), Value::Array(allowlist));
    }
    ctx.set_status("sheet-connect-allowlist-removed", false);
    ctx.rerender();
}

pub const QUERY_TYPES: &[(&str, &str, &str)] = &[
    ("select", "sheet-connect-step-select", "Select columns"),
    ("filter", "sheet-connect-step-filter", "Filter"),
    ("rename", "sheet-connect-step-rename", "Rename column"),
    ("type", "sheet-connect-step-type", "Change type"),
    ("unpivot", "sheet-connect-step-unpivot", "Unpivot"),
    ("group", "sheet-connect-step-group", "Group"),
];

pub fn query_defaults() -> Value {
    json!({
        "select": {"columns": "date,region,amount"},
        "filter": {"field": "amount", "op": "gt", "value": "100"},
        "rename": {"from": "amount", "to": "total"},
        "type": {"field": "amount", "to": "number"},
        "unpivot": {"columns": "amount", "categoryHeader": "series", "valueHeader": "value"},
        "group": {"by": "region", "aggField": "amount", "agg": "sum"}
    })
}

pub fn reorder(steps: &mut Vec<Value>, id: &str, delta: i64) -> bool {
    let index = match steps.iter().position(|step| js_string(&field(step, "id")) == id) {
        Some(found) => found,
        None => return false,
    };
    let next = index as i64 + delta;
    if next < 0 || next >= steps.len() as i64 {
        return false;
    }
    let next_index = next as usize;
    steps.swap(index, next_index);
    true
}

pub fn add_step(step_type: &str, state: &mut Value, ctx: &mut Ctx, now_ms: i64, rand: f64) -> Value {
    let defaults = query_defaults();
    let config = match defaults.get(step_type) {
        Some(value) => value.clone(),
        None => json!({}),
    };
    let id = make_id("step", now_ms, rand);
    let step = json!({
        "id": id,
        "type": step_type,
        "enabled": true,
        "config": config
    });
    let mut steps = field(state, "steps").as_array().cloned().unwrap_or_default();
    steps.push(step.clone());
    if let Some(map) = state.as_object_mut() {
        map.insert("steps".to_string(), Value::Array(steps));
    }
    ctx.set_status("sheet-connect-step-saved", false);
    ctx.rerender();
    step
}

pub fn move_step(id: &str, delta: i64, state: &mut Value, ctx: &mut Ctx) -> bool {
    let mut steps = field(state, "steps").as_array().cloned().unwrap_or_default();
    let moved = reorder(&mut steps, id, delta);
    if !moved {
        return false;
    }
    if let Some(map) = state.as_object_mut() {
        map.insert("steps".to_string(), Value::Array(steps));
    }
    ctx.set_status("sheet-connect-step-moved", false);
    ctx.rerender();
    true
}

pub fn remove_step(id: &str, state: &mut Value, ctx: &mut Ctx) {
    let steps: Vec<Value> = field(state, "steps")
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|step| js_string(&field(step, "id")).as_str() != id)
        .collect();
    if let Some(map) = state.as_object_mut() {
        map.insert("steps".to_string(), Value::Array(steps));
    }
    ctx.set_status("sheet-connect-step-removed", false);
    ctx.rerender();
}
