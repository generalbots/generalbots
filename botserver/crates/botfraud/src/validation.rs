//! Pure validation and wire-shape normalization for fraud requests.
//!
//! Keeping the checks pure makes every rejection path unit-testable without
//! a database or a running server.

use serde_json::{json, Map, Value};

pub const RULE_ACTIONS: [&str; 3] = ["flag", "review", "block"];
pub const RULE_SEVERITIES: [&str; 4] = ["low", "medium", "high", "critical"];
pub const RULE_TYPES: [&str; 6] = [
    "threshold", "velocity", "geography", "device", "composite", "custom",
];
pub const BLOCK_TYPES: [&str; 7] = ["email", "phone", "ip", "cpf", "cnpj", "card_bin", "device"];
pub const CONDITION_OPS: [&str; 6] = [">", "<", "==", "!=", "in", "contains"];
pub const REVIEW_DECISIONS: [&str; 3] = ["approve", "block", "dismiss"];

pub fn validate_rule_fields(
    name: &str,
    rule_type: &str,
    action: &str,
    severity: &str,
) -> Result<(), &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("invalid_rule_name");
    }
    if name.chars().count() > 200 {
        return Err("invalid_rule_name");
    }
    if !RULE_TYPES.contains(&rule_type) {
        return Err("invalid_rule_type");
    }
    if !RULE_ACTIONS.contains(&action) {
        return Err("invalid_rule_action");
    }
    if !RULE_SEVERITIES.contains(&severity) {
        return Err("invalid_rule_severity");
    }
    Ok(())
}

/// Accepts either the structured JSON condition produced by the rule builder
/// or a single `"field op value"` expression from the legacy input.
pub fn normalize_condition(value: &Value) -> Result<Value, &'static str> {
    match value {
        Value::Object(map) => normalize_condition_object(map),
        Value::String(text) => parse_condition_text(text),
        _ => Err("invalid_condition"),
    }
}

fn normalize_condition_object(map: &Map<String, Value>) -> Result<Value, &'static str> {
    let field = map
        .get("field")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("invalid_condition_field")?;
    let op = map
        .get("op")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or("invalid_condition_operator")?;
    if !CONDITION_OPS.contains(&op) {
        return Err("invalid_condition_operator");
    }
    let raw = map.get("value").ok_or("invalid_condition_value")?;
    let value = normalize_operand(op, raw)?;
    Ok(json!({ "field": field, "op": op, "value": value }))
}

fn normalize_operand(op: &str, raw: &Value) -> Result<Value, &'static str> {
    match op {
        ">" | "<" => {
            let number = match raw {
                Value::Number(n) => n.as_f64(),
                _ => None,
            }
            .or_else(|| raw.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
            .filter(|number| number.is_finite())
            .ok_or("invalid_condition_value")?;
            Ok(json!(number))
        }
        "in" => {
            let list = match raw {
                Value::Array(items) => items.clone(),
                Value::String(text) => text
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(|item| Value::String(item.to_string()))
                    .collect(),
                _ => return Err("invalid_condition_value"),
            };
            if list.is_empty() || list.iter().any(|item| item.is_null()) {
                return Err("invalid_condition_value");
            }
            Ok(Value::Array(list))
        }
        "contains" => raw
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| Value::String(text.to_string()))
            .ok_or("invalid_condition_value"),
        _ => match raw {
            Value::Null | Value::Bool(_) | Value::String(_) | Value::Number(_) => Ok(raw.clone()),
            _ => Err("invalid_condition_value"),
        },
    }
}

fn parse_condition_text(text: &str) -> Result<Value, &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("invalid_condition");
    }
    let mut parts = trimmed.splitn(3, char::is_whitespace);
    let field = parts
        .next()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .ok_or("invalid_condition_field")?;
    let op = parts
        .next()
        .map(str::trim)
        .filter(|part| CONDITION_OPS.contains(part))
        .ok_or("invalid_condition_operator")?;
    let raw = parts
        .next()
        .map(str::trim)
        .map(|part| part.trim_matches(|c| c == '"' || c == '\''))
        .filter(|part| !part.is_empty())
        .ok_or("invalid_condition_value")?;
    let value = match op {
        ">" | "<" => {
            let number = raw.parse::<f64>().map_err(|_| "invalid_condition_value")?;
            json!(number)
        }
        "in" => Value::Array(
            raw.split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(|item| Value::String(item.to_string()))
                .collect(),
        ),
        _ => Value::String(raw.to_string()),
    };
    let candidate = json!({ "field": field, "op": op, "value": value });
    match candidate {
        Value::Object(map) => normalize_condition_object(&map),
        _ => Err("invalid_condition"),
    }
}

pub fn validate_blocklist(
    block_type: &str,
    block_value: &str,
    expires_in_hours: Option<i64>,
) -> Result<(), &'static str> {
    if !BLOCK_TYPES.contains(&block_type) {
        return Err("invalid_block_type");
    }
    let value = block_value.trim();
    if value.is_empty() {
        return Err("invalid_block_value");
    }
    if value.chars().count() > 255 {
        return Err("invalid_block_value");
    }
    if let Some(hours) = expires_in_hours {
        if !(1..=24 * 365).contains(&hours) {
            return Err("invalid_expiry");
        }
    }
    Ok(())
}

pub fn validate_review(decision: &str, reason: &str) -> Result<(), &'static str> {
    if !REVIEW_DECISIONS.contains(&decision) {
        return Err("invalid_decision");
    }
    let reason = reason.trim();
    if reason.is_empty() {
        return Err("reason_required");
    }
    if reason.chars().count() > 2000 {
        return Err("reason_too_long");
    }
    Ok(())
}

pub fn validate_assessment(event_type: &str, entity_type: &str, details: &Value) -> Result<(), &'static str> {
    if event_type.trim().is_empty() || event_type.chars().count() > 50 {
        return Err("invalid_event_type");
    }
    if entity_type.trim().is_empty() || entity_type.chars().count() > 50 {
        return Err("invalid_entity_type");
    }
    if !details.is_object() {
        return Err("invalid_details");
    }
    Ok(())
}

pub fn transaction_status_for_action(action: &str) -> &'static str {
    match action {
        "allow" => "approved",
        "block" => "blocked",
        _ => "review",
    }
}

pub fn review_outcome(decision: &str) -> (&'static str, bool, &'static str) {
    match decision {
        "approve" => ("approved", false, "allow"),
        "block" => ("blocked", false, "block"),
        _ => ("approved", true, "allow"),
    }
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod validation_tests;
