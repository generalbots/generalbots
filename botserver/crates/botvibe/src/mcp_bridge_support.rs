//! Naming and argument helpers for project-scoped MCP tools (#4345).

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MCP_TOOL_PREFIX: &str = "mcp/";

pub(crate) fn is_remote_tool_name(name: &str) -> bool {
    name.starts_with(MCP_TOOL_PREFIX)
}

pub(crate) fn encode_segment(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || *byte == b'-' {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("_{:02x}", *byte));
        }
    }
    if out.is_empty() {
        out.push_str("x");
    }
    out
}

pub(crate) fn short_hash(server: &str, tool: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(server.as_bytes());
    hasher.update([0]);
    hasher.update(tool.as_bytes());
    let digest = hasher.finalize();
    digest
        .iter()
        .take(4)
        .map(|byte| format!("{:02x}", *byte))
        .collect()
}

pub(crate) fn safe_tool_name(
    server: &str,
    tool: &str,
    used_canonical: &mut HashSet<String>,
    used_wire: &mut HashSet<String>,
) -> String {
    let base = format!(
        "{MCP_TOOL_PREFIX}{}/{}",
        encode_segment(server),
        encode_segment(tool)
    );
    let mut candidate = base.clone();
    let mut attempt = 0u32;
    loop {
        let wire = crate::agent_loop::sanitize_tool_name_for_llm(&candidate);
        if !used_canonical.contains(&candidate) && !used_wire.contains(&wire) {
            used_canonical.insert(candidate.clone());
            used_wire.insert(wire);
            return candidate;
        }
        attempt += 1;
        let suffix = if attempt == 1 {
            format!("-{}", short_hash(server, tool))
        } else {
            format!("-{}-{attempt}", short_hash(server, tool))
        };
        candidate = format!("{base}{suffix}");
    }
}

pub(crate) fn validate_schema_arguments(parameters: &Value, arguments: &Value) -> Result<(), String> {
    let properties = parameters.get("properties").and_then(Value::as_object);
    let Some(props) = properties else {
        return Ok(());
    };
    let empty = serde_json::Map::new();
    let args = arguments.as_object().unwrap_or(&empty);
    if let Some(required) = parameters.get("required").and_then(Value::as_array) {
        for key in required {
            let key = key.as_str().unwrap_or("");
            let Some(value) = args.get(key) else {
                return Err(format!("Missing required argument '{key}'"));
            };
            if value.is_null() {
                return Err(format!("Required argument '{key}' cannot be null"));
            }
        }
    }
    for key in args.keys() {
        if !props.contains_key(key) {
            return Err(format!("Unknown argument '{key}'"));
        }
    }
    for (key, value) in args {
        let Some(spec) = props.get(key) else {
            continue;
        };
        match spec.get("type").and_then(Value::as_str) {
            Some("string") => {
                let Some(text) = value.as_str() else {
                    return Err(format!("Argument '{key}' must be a string"));
                };
                let min_length = spec
                    .get("minLength")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                if text.trim().chars().count() < min_length {
                    return Err(format!("Argument '{key}' must not be empty"));
                }
            }
            Some("boolean") if !value.is_boolean() => {
                return Err(format!("Argument '{key}' must be a boolean"));
            }
            Some("integer") if !value.is_i64() && !value.is_u64() => {
                return Err(format!("Argument '{key}' must be an integer"));
            }
            Some("array") if !value.is_array() => {
                return Err(format!("Argument '{key}' must be an array"));
            }
            Some("object") if !value.is_object() => {
                return Err(format!("Argument '{key}' must be an object"));
            }
            _ => {}
        }
        if let Some(values) = spec.get("enum").and_then(Value::as_array) {
            if !values.contains(value) {
                return Err(format!("Argument '{key}' is not an allowed value"));
            }
        }
    }
    Ok(())
}
