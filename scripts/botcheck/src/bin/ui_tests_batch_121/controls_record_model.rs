//! Deterministic Rust model of inputs, audit and snapshot controls.

use super::connect_core_model::{field, js_string, js_truthy};
use super::connect_feed_model::{from_seconds, parse_iso, to_seconds, format_z};
use super::controls_model::{hash, ControlsState, InputEntry};
use regex::Regex;
use serde_json::{json, Value};

pub fn valid_ref(value: &str) -> bool {
    let rx = match Regex::new(r"^\$?[A-Za-z]{1,3}\$?[0-9]+(?::\$?[A-Za-z]{1,3}\$?[0-9]+)?$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    rx.is_match(value.trim())
}

fn date_parseable(text: &str) -> bool {
    if let Some(dt) = parse_iso(text) {
        return dt.month >= 1 && dt.month <= 12 && dt.day >= 1 && dt.day <= 31;
    }
    let rx = match Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    let caps = match rx.captures(text) {
        Some(found) => found,
        None => return false,
    };
    let year = caps.get(1).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0);
    let month = caps.get(2).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0);
    let day = caps.get(3).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0);
    year > 0 && month >= 1 && month <= 12 && day >= 1 && day <= 31
}

pub fn validate_rule(rule: &str, value: &str) -> bool {
    let text = value.trim();
    match rule {
        "number" => {
            if text.is_empty() {
                return false;
            }
            let cleaned: String = text.chars().filter(|ch| *ch != ',').collect();
            cleaned.parse::<f64>().map(|v| v.is_finite()).unwrap_or(false)
        }
        "email" => {
            let rx = match Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$") {
                Ok(rx) => rx,
                Err(_) => return false,
            };
            rx.is_match(text)
        }
        "date" => !text.is_empty() && date_parseable(text),
        "required" => !text.is_empty(),
        _ => true,
    }
}

pub fn rule_label(rule: &str) -> String {
    match rule {
        "any" => "Any value".to_string(),
        "number" => "Number".to_string(),
        "email" => "Email address".to_string(),
        "date" => "Date".to_string(),
        "required" => "Required value".to_string(),
        _ => rule.to_string(),
    }
}

pub fn mark(state: &mut ControlsState, reference: &str, rule: &str) -> bool {
    let clean = reference.trim().to_uppercase();
    if !valid_ref(&clean) {
        return false;
    }
    let known = ["any", "number", "email", "date", "required"].iter().any(|item| *item == rule);
    let chosen = if known { rule } else { "any" };
    state.inputs.retain(|entry| entry.cell_ref != clean);
    state.inputs.push(InputEntry {
        cell_ref: clean,
        rule: chosen.to_string(),
    });
    true
}

pub fn remove_input(state: &mut ControlsState, reference: &str) -> bool {
    let clean = reference.trim().to_uppercase();
    state.inputs.retain(|entry| entry.cell_ref != clean);
    true
}

pub fn iso_from_ms(now_ms: i64) -> String {
    format_z(from_seconds(now_ms.div_euclid(1000)))
}

pub fn parse_time_ms(entry: &Value) -> Option<i64> {
    let when = field(entry, "when");
    let candidate = if js_truthy(&when) { when } else { field(entry, "at") };
    let text = js_string(&candidate);
    parse_iso(&text).map(|dt| to_seconds(dt) * 1000)
}

pub fn prune_in(state: &mut ControlsState, now_ms: i64) -> usize {
    let cutoff = now_ms - state.audit.retention_days * 86_400_000;
    let before = state.audit.entries.len();
    state.audit.entries.retain(|entry| match parse_time_ms(entry) {
        Some(time) => time >= cutoff,
        None => true,
    });
    before - state.audit.entries.len()
}

pub fn prune(state: &mut ControlsState, now_ms: i64) -> usize {
    prune_in(state, now_ms)
}

pub fn record_edit(
    state: &mut ControlsState,
    reference: &str,
    before: &str,
    after: &str,
    formula_changed: bool,
    who: Option<&str>,
    now_ms: i64,
) -> bool {
    let entry = json!({
        "id": format!("e{now_ms}-0"),
        "kind": "edit",
        "who": who.unwrap_or("local"),
        "when": iso_from_ms(now_ms),
        "ref": reference,
        "before": before,
        "after": after,
        "formulaChanged": formula_changed
    });

    state.audit.entries.push(entry);
    prune_in(state, now_ms);
    true
}

pub fn record_event(
    state: &mut ControlsState,
    kind: &str,
    detail_key: &str,
    who: Option<&str>,
    now_ms: i64,
) -> bool {
    let event_kind = if kind.is_empty() { "event" } else { kind };
    let entry = json!({
        "id": format!("e{now_ms}-0"),
        "kind": event_kind,
        "who": who.unwrap_or("local"),
        "when": iso_from_ms(now_ms),
        "ref": "",
        "before": "",
        "after": "",
        "detailKey": detail_key
    });
    state.audit.entries.push(entry);
    prune_in(state, now_ms);
    true
}

pub fn apply_input(
    state: &mut ControlsState,
    reference: &str,
    value: &str,
    now_ms: i64,
) -> Value {
    let clean = reference.trim().to_uppercase();
    let entry = match state.inputs.iter().find(|item| item.cell_ref == clean) {
        Some(found) => found.clone(),
        None => return json!({"ok": false, "key": "sheet-ctrl-input-needs"}),
    };
    if !validate_rule(&entry.rule, value) {
        return json!({
            "ok": false,
            "key": "sheet-ctrl-input-invalid",
            "rule": rule_label(&entry.rule)
        });
    }
    record_edit(state, &clean, "", value, false, None, now_ms);
    json!({"ok": true, "ref": clean, "rule": entry.rule})
}

pub fn set_retention(state: &mut ControlsState, days: f64, now_ms: i64) -> bool {
    if !days.is_finite() || days < 1.0 || days > 3650.0 {
        return false;
    }
    state.audit.retention_days = days.floor() as i64;
    prune(state, now_ms);
    true
}

pub fn clear_audit(state: &mut ControlsState) -> bool {
    state.audit.entries.clear();
    true
}

pub fn visible(state: &ControlsState, filter: &str, now_ms: i64) -> Vec<Value> {
    let text = filter.trim().to_uppercase();
    let cutoff = now_ms - state.audit.retention_days * 86_400_000;
    state
        .audit
        .entries
        .iter()
        .filter(|entry| {
            let entry: &Value = *entry;
            if let Some(time) = parse_time_ms(entry) {
                if time < cutoff {
                    return false;
                }
            }
            if text.is_empty() {
                return true;
            }
            js_string(&field(entry, "ref")).to_uppercase().contains(text.as_str())
        })
        .cloned()
        .collect()
}

pub fn highlight_cells(refs: &[String], cells: &mut Vec<(String, String)>) -> usize {
    let mut changed = 0usize;
    for (reference, class_name) in cells.iter_mut() {
        let upper = reference.trim().to_uppercase();
        let matched = refs.iter().any(|item| item == &upper);
        if matched && !class_name.contains("ss-ctrl-input-cell") {
            *class_name = format!("{class_name} ss-ctrl-input-cell").trim().to_string();
            changed += 1;
        } else if !matched && class_name.contains("ss-ctrl-input-cell") {
            let parts: Vec<&str> = class_name
                .split_whitespace()
                .filter(|part| *part != "ss-ctrl-input-cell")
                .collect();
            *class_name = parts.join(" ");
            changed += 1;
        }
    }
    changed
}

pub fn highlight_state(state: &ControlsState, cells: &mut Vec<(String, String)>) -> usize {
    let refs: Vec<String> = state.inputs.iter().map(|entry| entry.cell_ref.clone()).collect();
    highlight_cells(&refs, cells)
}

pub fn snapshot_payload(state: &ControlsState) -> String {
    let inputs: Vec<Value> = state
        .inputs
        .iter()
        .map(|entry| json!({"ref": entry.cell_ref.clone(), "rule": entry.rule.clone()}))
        .collect();
    let acl: Vec<Value> = state
        .acl
        .iter()
        .map(|rule| {
            json!({
                "range": rule.range.clone(),
                "readable": rule.readable.clone(),
                "hidden": rule.hidden.clone()
            })
        })
        .collect();
    let current: Vec<Value> = state
        .links
        .current
        .iter()
        .map(|link| json!({"host": link.host.clone(), "url": link.url.clone(), "approved": link.approved}))
        .collect();
    let payload = json!({
        "protection": {
            "scope": state.protection.scope.clone(),
            "target": state.protection.target.clone(),
            "locked": state.protection.locked,
            "hash": state.protection.hash.clone(),
            "allowances": state.protection.allowances.to_json()
        },
        "inputs": inputs,
        "acl": acl,
        "classification": {
            "level": state.classification.level.clone(),
            "exportPolicy": state.classification.export_policy.clone()
        },
        "links": {
            "allowlist": state.links.allowlist.clone(),
            "current": current
        },
        "auditEntries": state.audit.entries.clone()
    });
    match serde_json::to_string(&payload) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn snapshot_has(state: &ControlsState) -> bool {
    let snapshot = match &state.snapshot {
        Some(value) if value.is_object() => value,
        _ => return false,
    };
    let signature = field(snapshot, "signature");
    let hash_value = field(snapshot, "hash");
    js_truthy(&signature) || js_truthy(&hash_value)
}

pub fn snapshot_create(state: &mut ControlsState, now_ms: i64) -> String {
    let payload = snapshot_payload(state);
    let digest = hash(Some(payload.as_str()));
    state.snapshot = Some(json!({
        "hash": digest.clone(),
        "when": iso_from_ms(now_ms),
        "localOnly": true
    }));
    digest
}

pub fn snapshot_verify(state: &ControlsState) -> bool {
    let snapshot = match &state.snapshot {
        Some(value) if value.is_object() => value,
        _ => return false,
    };
    let stored = field(snapshot, "hash");
    if !js_truthy(&stored) {
        return false;
    }
    let payload = snapshot_payload(state);
    hash(Some(payload.as_str())) == js_string(&stored)
}

pub fn snapshot_status_key(state: &ControlsState) -> String {
    if !snapshot_has(state) {
        return "sheet-ctrl-snap-missing".to_string();
    }
    if snapshot_verify(state) {
        "sheet-ctrl-snap-match".to_string()
    } else {
        "sheet-ctrl-snap-tampered".to_string()
    }
}
