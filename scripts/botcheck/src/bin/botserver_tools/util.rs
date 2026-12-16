//! Shared JSON-lines stdio and formatting helpers for the scripted peers.

use serde_json::Value;
use std::io::{BufRead, Write};

pub fn send_line(value: &Value) -> Result<(), String> {
    let text = serde_json::to_string(value).map_err(|error| error.to_string())?;
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    lock.write_all(b"\n").map_err(|error| error.to_string())?;
    lock.flush().map_err(|error| error.to_string())
}

pub fn send_line_str(text: &str) -> Result<(), String> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    lock.write_all(b"\n").map_err(|error| error.to_string())?;
    lock.flush().map_err(|error| error.to_string())
}

pub fn read_json_line<R: BufRead>(reader: &mut R) -> Result<Option<Value>, String> {
    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .map_err(|error| error.to_string())?;
    if read == 0 {
        return Ok(None);
    }
    let value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
    Ok(Some(value))
}

pub fn py_display(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("'{}': {}", key, py_repr(item)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

pub fn py_repr(value: &Value) -> String {
    match value {
        Value::String(text) => format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'")),
        other => py_display(other),
    }
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(true),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

pub fn value_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => py_display(other),
    }
}
