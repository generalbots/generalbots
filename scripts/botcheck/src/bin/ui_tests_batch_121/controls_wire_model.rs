//! Server wire subset and review surface model for controls (`44_controls_core.js`,
//! `44b_controls_review.js`).

use super::connect_core_model::{field, js_string, js_truthy};
use super::controls_model::ControlsState;
use serde_json::{json, Value};

pub fn wire(state: &ControlsState) -> Value {
    let rules: Vec<Value> = state
        .acl
        .iter()
        .filter_map(|rule| {
            let range = rule.range.trim().to_uppercase();
            if range.is_empty() {
                return None;
            }
            Some(json!({
                "range": range,
                "readable": rule.readable.clone(),
                "hidden": rule.hidden.clone()
            }))
        })
        .collect();
    let password_hash = if state.protection.hash.is_empty() {
        Value::Null
    } else {
        Value::String(state.protection.hash.clone())
    };
    let retention = if state.audit.retention_days > 0 {
        state.audit.retention_days
    } else {
        365
    };
    let external_share = if state.external_share == "deny" { "deny" } else { "allow" };
    json!({
        "version": 1,
        "classification": {
            "level": state.classification.level.clone(),
            "exportPolicy": state.classification.export_policy.clone()
        },
        "watermark": {
            "required": state.watermark.required,
            "text": state.watermark.text.clone()
        },
        "externalShare": external_share,
        "internalDomains": state.internal_domains.clone(),
        "audit": {
            "retentionDays": retention,
            "onExport": state.audit.on_export
        },
        "protection": {
            "scope": state.protection.scope.clone(),
            "target": state.protection.target.clone(),
            "locked": state.protection.locked,
            "passwordHash": password_hash,
            "allowances": state.protection.allowances.to_json()
        },
        "rangeAccess": rules
    })
}

fn review_level_text(level: &str) -> String {
    match level {
        "public" => "Public".to_string(),
        "internal" => "Internal".to_string(),
        "confidential" => "Confidential".to_string(),
        "restricted" => "Restricted".to_string(),
        _ => level.to_string(),
    }
}

fn review_export_text(policy: &str) -> String {
    match policy {
        "allow" => "Allow export".to_string(),
        "deny" => "Deny export".to_string(),
        "approve" => "Require approval".to_string(),
        _ => policy.to_string(),
    }
}

pub fn review_summary(state: &ControlsState) -> Vec<(String, String)> {
    let watermark = if !state.watermark.required {
        "Not required".to_string()
    } else {
        state.watermark.text.clone()
    };
    let external = if state.external_share == "deny" { "Denied" } else { "Allowed" };
    let protection = if !state.protection.locked {
        "Not locked".to_string()
    } else {
        let target = if state.protection.target.is_empty() {
            "all cells"
        } else {
            state.protection.target.as_str()
        };
        format!("Locked on {} {}", state.protection.scope, target)
    };
    let range_access = if state.acl.is_empty() {
        "No range rules".to_string()
    } else {
        format!("{} range rule(s)", state.acl.len())
    };
    vec![
        ("sheet-ctrl-review-classification".to_string(), review_level_text(&state.classification.level)),
        ("sheet-ctrl-review-export".to_string(), review_export_text(&state.classification.export_policy)),
        ("sheet-ctrl-review-watermark".to_string(), watermark),
        ("sheet-ctrl-review-external".to_string(), external.to_string()),
        ("sheet-ctrl-review-retention".to_string(), state.audit.retention_days.to_string()),
        ("sheet-ctrl-review-on-export".to_string(), if state.audit.on_export { "On" } else { "Off" }.to_string()),
        ("sheet-ctrl-review-protection".to_string(), protection),
        ("sheet-ctrl-review-range-access".to_string(), range_access),
    ]
}

pub fn review_updated_text(meta: &Value) -> String {
    let updated_at = field(meta, "updatedAt");
    if !js_truthy(&updated_at) {
        return "No policy change recorded yet.".to_string();
    }
    let raw = js_string(&updated_at);
    let when = match super::connect_feed_model::parse_iso(&raw) {
        Some(dt) => {
            let formatted = super::connect_feed_model::format_z(dt);
            formatted.chars().take(16).collect::<String>().replacen('T', " ", 1)
        }
        None => raw,
    };
    let who_value = field(meta, "updatedBy");
    let who = if js_truthy(&who_value) { js_string(&who_value) } else { "unknown".to_string() };
    format!("Updated {when} by {who}")
}
