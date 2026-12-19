//! Generated per-command argument schemas and schema-value validation for
//! the Vibe tool registry (#4458).

pub(super) fn harness_parameters(name: &str) -> serde_json::Value {
    use serde_json::json;

    let path = json!({ "type": "string", "minLength": 1, "description": "Project-relative file path" });
    let mut properties = serde_json::Map::new();
    properties.insert("project".to_string(), json!({
        "type": "string", "minLength": 1, "description": "Vibe project workspace name"
    }));
    let mut required = vec!["project"];
    let mut add = |key: &'static str, spec, is_required| {
        properties.insert(key.to_string(), spec);
        if is_required {
            required.push(key);
        }
    };
    match name {
        "file/read" | "file/delete" | "file/exists" => add("path", path, true),
        "file/write" => {
            add("path", path, true);
            add("content", json!({"type":"string","description":"Complete replacement file content"}), true);
        }
        "file/replace" => {
            add("path", path, true);
            add("old", json!({"type":"string","minLength":1,"description":"Exact text to replace"}), true);
            add("new", json!({"type":"string","description":"Replacement text; may be empty"}), true);
            add("all", json!({"type":"boolean","default":false,"description":"Replace every occurrence"}), false);
        }
        "file/list" => add("path", json!({"type":"string","default":"","description":"Project-relative directory; empty means the workspace root"}), false),
        "shell/run" | "test/run" => {
            let is_shell = name == "shell/run";
            let default_timeout = if is_shell { 30 } else { 300 };
            add("command", json!({"type":"string","description":"Allowlisted program; test/run can auto-detect the suite when omitted"}), is_shell);
            add("args", json!({"type":"array","items":{"type":"string"},"description":"Arguments for the explicit program"}), false);
            add("timeout_secs", json!({"type":"integer","minimum":1,"maximum":300,"default":default_timeout,"description":"Maximum execution time in seconds"}), false);
        }
        "git/log" => add("limit", json!({"type":"integer","minimum":1,"maximum":100,"default":20,"description":"Maximum number of commits"}), false),
        "git/diff" => add("cached", json!({"type":"boolean","default":false,"description":"Show staged changes"}), false),
        "git/commit" => add("message", json!({"type":"string","minLength":1,"description":"Commit message"}), true),
        "logs/read" => {
            add("path", path, true);
            add("lines", json!({"type":"integer","minimum":1,"maximum":2000,"default":200,"description":"Maximum number of lines from the end of the log"}), false);
        }
        _ => {}
    }
    json!({"type":"object", "additionalProperties":false, "properties":properties, "required":required})
}

pub(super) fn validate_schema_value(
    key: &str,
    value: &serde_json::Value,
    spec: &serde_json::Value,
) -> Result<(), String> {
    if let Some(values) = spec["enum"].as_array() {
        if !values.contains(value) {
            return Err(format!("Argument '{key}' is not an allowed value"));
        }
    }
    match spec["type"].as_str() {
        Some("boolean") if !value.is_boolean() => return Err(format!("Argument '{key}' must be a boolean")),
        Some("number") if !value.is_number() => return Err(format!("Argument '{key}' must be a number")),
        Some("object") if !value.is_object() => return Err(format!("Argument '{key}' must be an object")),
        Some("array") => {
            let items = value.as_array().ok_or_else(|| format!("Argument '{key}' must be an array"))?;
            if spec["items"]["type"] == "string" && items.iter().any(|item| !item.is_string()) {
                return Err(format!("Argument '{key}' must contain only strings"));
            }
            if spec["items"]["type"] == "integer" && items.iter().any(|item| item.as_i64().is_none()) {
                return Err(format!("Argument '{key}' must contain only integers"));
            }
            if spec["items"]["type"] == "number" && items.iter().any(|item| !item.is_number()) {
                return Err(format!("Argument '{key}' must contain only numbers"));
            }
        }
        Some("integer") => {
            let number = value.as_i64().ok_or_else(|| format!("Argument '{key}' must be an integer"))?;
            if spec["minimum"].as_i64().is_some_and(|minimum| number < minimum)
                || spec["maximum"].as_i64().is_some_and(|maximum| number > maximum)
            {
                return Err(format!("Argument '{key}' is outside the allowed range"));
            }
        }
        _ => {}
    }
    Ok(())
}
