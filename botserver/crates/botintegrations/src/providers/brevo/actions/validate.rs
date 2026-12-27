//! Local parameter validation for Brevo actions (#4793).

use chrono::{DateTime, NaiveDate};
use serde_json::Value;

use crate::providers::rest_client;

pub(super) fn required_alias(
    params: &Value,
    keys: &[&str],
    max_len: usize,
    label: &str,
) -> Result<String, String> {
    for key in keys {
        match params.get(*key) {
            None | Some(Value::Null) => continue,
            Some(Value::String(text)) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed.len() > max_len {
                    return Err(rest_client::invalid(format!(
                        "{key} must be at most {max_len} characters"
                    )));
                }
                return Ok(trimmed.to_string());
            }
            Some(Value::Number(number)) => return Ok(number.to_string()),
            Some(_) => {
                return Err(rest_client::invalid(format!("{key} must be a string")));
            }
        }
    }
    Err(rest_client::invalid(format!("{label} is required")))
}

pub(super) fn optional_offset(params: &Value) -> Result<Option<u64>, String> {
    match params.get("offset") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| rest_client::invalid("offset must be a non-negative integer".to_string())),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            trimmed
                .parse::<u64>()
                .map(Some)
                .map_err(|_| rest_client::invalid("offset must be a non-negative integer".to_string()))
        }
        Some(_) => Err(rest_client::invalid(
            "offset must be a non-negative integer".to_string(),
        )),
    }
}

pub(super) fn optional_positive_int(params: &Value, key: &str) -> Result<Option<u64>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .filter(|value| *value > 0)
            .map(Some)
            .ok_or_else(|| rest_client::invalid(format!("{key} must be a positive integer"))),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            trimmed
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0)
                .map(Some)
                .ok_or_else(|| rest_client::invalid(format!("{key} must be a positive integer")))
        }
        Some(_) => Err(rest_client::invalid(format!(
            "{key} must be a positive integer"
        ))),
    }
}

pub(super) fn validate_email(raw: &str, label: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(rest_client::invalid(format!("{label} is required")));
    }
    if value.len() > 320 {
        return Err(rest_client::invalid(format!(
            "{label} must be at most 320 characters"
        )));
    }
    if value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(rest_client::invalid(format!(
            "{label} must not contain whitespace or control characters"
        )));
    }
    let mut parts = value.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(rest_client::invalid(format!(
            "{label} must be a valid email address"
        )));
    };
    if local.is_empty()
        || local.len() > 64
        || domain.is_empty()
        || domain.len() > 255
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(rest_client::invalid(format!(
            "{label} must be a valid email address"
        )));
    }
    Ok(value.to_string())
}

pub(super) fn optional_email(params: &Value, key: &str) -> Result<Option<String>, String> {
    match rest_client::optional_text(params, key, 320)? {
        Some(value) => validate_email(&value, key).map(Some),
        None => Ok(None),
    }
}

pub(super) fn validate_subject(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(rest_client::invalid("subject is required".to_string()));
    }
    if value.chars().count() > 998 {
        return Err(rest_client::invalid(
            "subject must be at most 998 characters".to_string(),
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(rest_client::invalid(
            "subject must not contain control characters".to_string(),
        ));
    }
    Ok(value.to_string())
}

pub(super) fn validate_body(raw: &str, label: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(rest_client::invalid(format!("{label} is required")));
    }
    if value.chars().count() > 500_000 {
        return Err(rest_client::invalid(format!(
            "{label} must be at most 500000 characters"
        )));
    }
    if value
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(rest_client::invalid(format!(
            "{label} must not contain control characters"
        )));
    }
    Ok(value.to_string())
}

pub(super) fn validate_message_id(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > 128 {
        return Err(rest_client::invalid(
            "resource_id must be between 1 and 128 characters".to_string(),
        ));
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(rest_client::invalid(
            "resource_id allows letters, digits, '-' and '_' only".to_string(),
        ));
    }
    Ok(value.to_string())
}

pub(super) fn validate_domain(raw: &str) -> Result<String, String> {
    let value = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if value.is_empty() || value.len() > 253 || !value.contains('.') {
        return Err(rest_client::invalid(
            "domain_name must be a valid sender domain".to_string(),
        ));
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '.')
    {
        return Err(rest_client::invalid(
            "domain_name allows letters, digits, '-' and '.' only".to_string(),
        ));
    }
    if value.split('.').any(|label| {
        label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-')
    }) {
        return Err(rest_client::invalid(
            "domain_name must be a valid sender domain".to_string(),
        ));
    }
    Ok(value)
}

pub(super) fn validate_sort(params: &Value) -> Result<Option<String>, String> {
    let Some(value) = rest_client::optional_text(params, "sort", 8)? else {
        return Ok(None);
    };
    let lowered = value.to_ascii_lowercase();
    if lowered != "asc" && lowered != "desc" {
        return Err(rest_client::invalid(
            "sort must be asc or desc".to_string(),
        ));
    }
    Ok(Some(lowered))
}

pub(super) fn validate_date(params: &Value, key: &str) -> Result<Option<String>, String> {
    let Some(value) = rest_client::optional_text(params, key, 64)? else {
        return Ok(None);
    };
    let valid = DateTime::parse_from_rfc3339(&value).is_ok()
        || NaiveDate::parse_from_str(&value, "%Y-%m-%d").is_ok();
    if !valid {
        return Err(rest_client::invalid(format!(
            "{key} must be an ISO 8601 date or date-time"
        )));
    }
    Ok(Some(value))
}
