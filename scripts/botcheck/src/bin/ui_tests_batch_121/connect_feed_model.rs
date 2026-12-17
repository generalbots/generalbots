//! Deterministic Rust model of `66a_connect_feed.js`.

use super::connect_core_model::{
    field, js_number, js_string, js_truthy, one_of, FREQUENCIES,
};

use regex::Regex;
use serde_json::{json, Value};

pub const SOURCE_COLUMNS: &[&str] = &["date", "region", "amount", "category"];

pub fn source_rows() -> Value {
    json!([
        {"date": "2026-03-01", "region": "north", "amount": 120.5, "category": "supplies"},
        {"date": "2026-03-02", "region": "south", "amount": 80, "category": "travel"},
        {"date": "2026-03-03", "region": "north", "amount": 250.75, "category": "services"},
        {"date": "2026-03-04", "region": "east", "amount": 45.2, "category": "supplies"},
        {"date": "2026-03-05", "region": "south", "amount": 310, "category": "services"},
        {"date": "2026-03-06", "region": "east", "amount": 60.4, "category": "travel"}
    ])
}

pub fn host_of(url:&Value) -> String {
    let raw = js_string(url).trim().to_string();
    let scheme = match Regex::new(r"(?i)^[a-z][a-z0-9+.-]*://([^/?#]+)") {
        Ok(rx) => match rx.captures(&raw) {
            Some(caps) => match caps.get(1) {
                Some(found) => Some(found.as_str().to_string()),
                None => None,
            },
            None => None,
        },
        Err(_) => None,
    };
    let authority = match scheme {
        Some(found) => found,
        None => raw.split('/').next().unwrap_or("").to_string(),
    };
    let after_user = match authority.split('@').last() {
        Some(found) => found,
        None => "",
    };
    after_user.split(':').next().unwrap_or("").to_lowercase()
}

pub fn sample_feed(connector: Option<&Value>) -> Value {
    let label = match connector {
        Some(conn) => {
            let name = js_string(&field(conn, "name"));
            if !name.is_empty() {
                name
            } else {
                js_string(&field(conn, "type"))
            }
        }
        None => "local".to_string(),
    };
    let rows_value = source_rows();
    let rows: Vec<Value> = rows_value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|row| {
                    Value::Array(SOURCE_COLUMNS.iter().map(|column| field(row, column)).collect())
                })
                .collect()
        })
        .unwrap_or_default();
    let lineage: Vec<Value> = (0..rows.len())
        .map(|_| {
            Value::Array(
                SOURCE_COLUMNS
                    .iter()
                    .map(|column| {
                        json!({"stepId": "source", "stepType": "source", "sourceField": column})
                    })
                    .collect(),
            )
        })
        .collect();
    json!({
        "columns": SOURCE_COLUMNS,
        "rows": rows,
        "lineage": lineage,
        "sourceLabel": label,
        "sample": true
    })
}

pub fn active_connector(target: &Value) -> Option<Value> {
    let active = field(target, "activeConnectorId");
    if !js_truthy(&active) {
        return None;
    }
    let active_text = js_string(&active);
    let connectors = field(target, "connectors");
    let items = connectors.as_array()?;
    for item in items {
        if js_string(&field(item, "id")) == active_text {
            return Some(item.clone());
        }
    }
    None
}

pub fn param_value(parameters: Option<&Value>, key: &str) -> String {
    let items = match parameters.and_then(|params| params.as_array()) {
        Some(found) => found,
        None => return String::new(),
    };
    for item in items {
        if js_string(&field(item, "key")) == key {
            return js_string(&field(item, "value"));
        }
    }
    String::new()
}

pub fn apply_parameters(value: &Value, parameters: Option<&Value>) -> String {
    let raw = js_string(value);
    let rx = match Regex::new(r"\{param:([a-zA-Z0-9_-]+)\}") {
        Ok(rx) => rx,
        Err(_) => return raw,
    };
    rx.replace_all(&raw, |caps: &regex::Captures| -> String {
        let whole = caps.get(0).map(|m| m.as_str().to_string()).unwrap_or_default();
        let key = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let resolved = param_value(parameters, key);
        if resolved.is_empty() {
            whole
        } else {
            resolved
        }
    })
    .to_string()
}

fn is_secret_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    lower.contains("password")
        || lower.contains("passwd")
        || lower.contains("secret")
        || lower.contains("token")
        || lower.contains("key")
        || lower.contains("credential")
}

pub fn sanitize_config(config: &Value) -> Value {
    let mut out = serde_json::Map::new();
    let object = match config.as_object() {
        Some(found) => found,
        None => return json!({}),
    };
    for (key, value) in object {
        if is_secret_key(key) {
            if let Value::String(text) = value {
                if text.starts_with("vault://") {
                    out.insert(key.clone(), value.clone());
                }
            }
            continue;
        }
        if let Value::String(text) = value {
            if text.chars().count() <= 500 {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Value::Object(out)
}

pub fn definition(target: &Value) -> Value {
    let connector = match active_connector(target) {
        Some(conn) => json!({
            "id": field(&conn, "id"),
            "name": field(&conn, "name"),
            "type": field(&conn, "type"),
            "config": sanitize_config(&field(&conn, "config"))
        }),
        None => Value::Null,
    };
    let parameters: Vec<Value> = field(target, "parameters")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|p| {
                    json!({
                        "key": field(p, "key"),
                        "kind": field(p, "kind"),
                        "labelKey": field(p, "labelKey"),
                        "defaultValue": field(p, "defaultValue"),
                        "value": field(p, "value")
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let steps: Vec<Value> = field(target, "steps")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|step| {
                    json!({
                        "id": field(step, "id"),
                        "type": field(step, "type"),
                        "enabled": field(step, "enabled"),
                        "config": sanitize_config(&field(step, "config"))
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let schedule = field(target, "schedule");
    json!({
        "version": 1,
        "kind": "sheet-connect-local-preview",
        "localOnly": true,
        "connector": connector,
        "parameters": parameters,
        "steps": steps,
        "schedule": {
            "frequency": field(&schedule, "frequency"),
            "hour": field(&schedule, "hour"),
            "timezone": field(&schedule, "timezone"),
            "notifyOnFailure": js_truthy(&field(&schedule, "notifyOnFailure"))
        },
        "note": "Local only - query definition preview; no network, Vault or server calls."
    })
}

pub fn mock_export(target: &Value) -> Value {
    let snapshot = {
        let value = field(target, "snapshot");
        if value.is_null() { Value::Null } else { value }
    };
    let audit: Vec<Value> = field(target, "audit")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|entry| {
                    json!({
                        "time": field(entry, "time"),
                        "status": field(entry, "status"),
                        "rows": field(entry, "rows"),
                        "error": field(entry, "error")
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({"definition": definition(target), "snapshot": snapshot, "audit": audit})
}

pub fn find_secrets(label: &str, source: &str) -> Vec<String> {
    let rx = match Regex::new(
        r#"(?i)(?:password|passwd|secret|token|api[_-]?key|access[_-]?key|credential)(?:"\s*:\s*"|\s*=\s*")([^"]{4,})"#,
    ) {
        Ok(rx) => rx,
        Err(_) => return Vec::new(),
    };
    let mut findings = Vec::new();
    for caps in rx.captures_iter(source) {
        if let Some(value) = caps.get(1) {
            let text = value.as_str();
            if !text.starts_with("vault://") {
                let clipped: String = text.chars().take(40).collect();
                findings.push(format!("{label}: {clipped}"));
            }
        }
    }
    findings
}

pub fn no_credential_scan(target: &Value) -> Value {
    let definition_text = match serde_json::to_string(&definition(target)) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    let export_text = match serde_json::to_string(&mock_export(target)) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    let workbook_text = match serde_json::to_string(target) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    let mut findings = find_secrets("workbook", &workbook_text);
    findings.extend(find_secrets("definition", &definition_text));
    findings.extend(find_secrets("export", &export_text));
    json!({"pass": findings.is_empty(), "findings": findings})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let shifted_month = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * shifted_month + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn parse_iso(text: &str) -> Option<DateTime> {
    let rx = match Regex::new(
        r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?Z$",
    ) {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    let caps = rx.captures(text)?;
    let mut parts = [0i64; 6];
    for (index, part) in parts.iter_mut().enumerate() {
        let matched = caps.get(index + 1)?.as_str();
        *part = matched.parse::<i64>().ok()?;
    }
    if parts[1] < 1 || parts[1] > 12 || parts[2] < 1 || parts[2] > 31 {
        return None;
    }
    Some(DateTime {
        year: parts[0],
        month: parts[1],
        day: parts[2],
        hour: parts[3],
        minute: parts[4],
        second: parts[5],
    })
}

pub fn to_seconds(dt: DateTime) -> i64 {
    days_from_civil(dt.year, dt.month, dt.day) * 86400
        + dt.hour * 3600
        + dt.minute * 60
        + dt.second
}

pub fn from_seconds(seconds: i64) -> DateTime {
    let days = seconds.div_euclid(86400);
    let secs = seconds.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    DateTime {
        year,
        month,
        day,
        hour: secs / 3600,
        minute: (secs % 3600) / 60,
        second: secs % 60,
    }
}

pub fn format_z(dt: DateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
        dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second
    )
}

pub fn next_refresh(iso: &str, schedule: &Value) -> Option<String> {
    let from = parse_iso(iso)?;
    let from_seconds = to_seconds(from);
    let hour_value = match schedule.get("hour") {
        Some(value) => js_number(value),
        None => f64::NAN,
    };
    let hour = if hour_value.is_finite() { hour_value as i64 } else { 6 };
    let frequency = one_of(&js_string(&field(schedule, "frequency")), FREQUENCIES, "daily");
    let base_day_seconds = days_from_civil(from.year, from.month, from.day) * 86400;
    let base_seconds = base_day_seconds + hour * 3600;
    let result_seconds = match frequency.as_str() {
        "daily" => {
            if base_seconds <= from_seconds {
                base_seconds + 86400
            } else {
                base_seconds
            }
        }
        "weekly" => base_seconds + 7 * 86400,
        _ => {
            let mut year = from.year;
            let mut month = from.month + 1;
            if month > 12 {
                month = 1;
                year += 1;
            }
            let first_of_month = days_from_civil(year, month, 1);
            (first_of_month + from.day - 1) * 86400 + hour * 3600
        }
    };
    Some(format_z(from_seconds(result_seconds)))
}

pub fn stamp(target: &Value) -> String {
    let audit_len = field(target, "audit")
        .as_array()
        .map(|items| items.len() as i64)
        .unwrap_or(0);
    let base = days_from_civil(2026, 3, 1) * 86400 + 6 * 3600;
    format_z(from_seconds(base + audit_len * 86400))
}

pub fn refresh_now(target: &Value) -> Value {
    if active_connector(target).is_none() {
        return json!({
            "ok": false,
            "errorKey": "sheet-connect-refresh-no-connector",
            "errorFallback": "Select an active connector before refreshing."
        });
    }
    json!({
        "ok": false,
        "errorKey": "sheet-connect-refresh-unavailable",
        "errorFallback": "Authenticated connector refresh is not available in this local preview."
    })
}
