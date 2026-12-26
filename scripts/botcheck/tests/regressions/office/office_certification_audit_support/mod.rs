//! Shared offline checks for the #4245 certification audits.

use serde_json::Value;

pub fn ensure(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

pub fn read_json(path: &std::path::Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("invalid JSON {}: {e}", path.display()))
}

pub fn req<'a>(value: &'a Value, key: &str, label: &str) -> Result<&'a Value, String> {
    value
        .get(key)
        .ok_or_else(|| format!("{label}: missing {key}"))
}

pub fn req_str<'a>(value: &'a Value, key: &str, label: &str) -> Result<&'a str, String> {
    req(value, key, label)?
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{label}: missing string {key}"))
}

pub fn req_u64(value: &Value, key: &str, label: &str) -> Result<u64, String> {
    req(value, key, label)?
        .as_u64()
        .ok_or_else(|| format!("{label}: missing integer {key}"))
}

pub fn req_bool(value: &Value, key: &str, label: &str) -> Result<bool, String> {
    req(value, key, label)?
        .as_bool()
        .ok_or_else(|| format!("{label}: missing boolean {key}"))
}

pub fn req_array<'a>(value: &'a Value, key: &str, label: &str) -> Result<&'a Vec<Value>, String> {
    req(value, key, label)?
        .as_array()
        .ok_or_else(|| format!("{label}: {key} is not an array"))
}
