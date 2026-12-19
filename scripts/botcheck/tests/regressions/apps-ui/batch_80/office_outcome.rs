//! Shared save/export outcome vocabulary used by the #4137 and #4140 ports.

use serde_json::{Map, Value};

#[derive(Clone, Default)]
pub struct Target {
    pub bucket: String,
    pub path: String,
    pub in_place: bool,
}

impl Target {
    pub fn identity(&self) -> bool {
        !self.path.is_empty() || !self.bucket.is_empty()
    }
}

pub struct Outcome {
    pub kind: String,
    pub ok: bool,
    pub target: Option<Target>,
    pub fidelity: Option<String>,
    pub reason: Option<String>,
    pub message: Option<String>,
    pub filename: Option<String>,
    pub preserved: Option<i64>,
}

fn or_empty(value: Option<String>) -> String {
    match value {
        Some(text) => text,
        None => String::new(),
    }
}

fn text_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn obj_text(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(text_value)
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_i64().map_or(true, |n| n != 0),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        _ => false,
    }
}

fn parse_number(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse::<i64>().ok()
            }
        }
        _ => None,
    }
}

fn parse_target(value: &Value) -> Option<Target> {
    let map = match value.as_object() {
        Some(map) => map,
        None => return None,
    };
    let bucket = or_empty(obj_text(map, "bucket"));
    let path = or_empty(obj_text(map, "path"));
    let in_place = matches!(map.get("in_place"), Some(Value::Bool(true)));
    Some(Target {
        bucket,
        path,
        in_place,
    })
}

fn target_from_response(map: &Map<String, Value>) -> Option<Target> {
    if let Some(target) = map.get("target").and_then(parse_target) {
        return Some(target);
    }
    if let Some(target) = map.get("save_target").and_then(parse_target) {
        return Some(target);
    }
    let write_back = match map.get("write_back").and_then(Value::as_object) {
        Some(write_back) => write_back,
        None => return None,
    };
    if obj_text(write_back, "state").as_deref() != Some("ok") {
        return None;
    }
    let path = or_empty(obj_text(write_back, "path"));
    if path.is_empty() {
        return None;
    }
    Some(Target {
        bucket: or_empty(obj_text(write_back, "bucket")),
        path,
        in_place: matches!(write_back.get("in_place"), Some(Value::Bool(true))),
    })
}

pub fn normalize(
    response: &Value,
    app: Option<&str>,
    kind: &str,
    filename: Option<&str>,
) -> Outcome {
    let empty = Map::new();
    let map = match response.as_object() {
        Some(map) => map,
        None => &empty,
    };
    let target = target_from_response(map);
    let mut fidelity = obj_text(map, "fidelity").or_else(|| obj_text(map, "save_fidelity"));
    let mut reason = obj_text(map, "reason").or_else(|| obj_text(map, "fidelity_reason"));
    let mut ok = !matches!(map.get("success"), Some(Value::Bool(false)))
        && !matches!(map.get("ok"), Some(Value::Bool(false)));
    if let Some(write_back) = map.get("write_back").and_then(Value::as_object) {
        let state = obj_text(write_back, "state");
        if state.as_deref() == Some("pending_retry") || state.as_deref() == Some("failed") {
            ok = false;
            fidelity = Some("not_written".to_string());
            if reason.is_none() {
                reason = Some("write_failed".to_string());
            }
        }
    }
    if app == Some("slides") && ok && fidelity.as_deref() == Some("model_only") {
        let identity = match target.as_ref() {
            Some(value) => value.identity(),
            None => false,
        };
        let durable = matches!(map.get("durable"), Some(Value::Bool(true)))
            || truthy(map.get("server_id"))
            || truthy(map.get("serverId"));
        if !identity && !durable {
            ok = false;
            reason = Some("not_persisted".to_string());
        }
    }
    if fidelity.is_none() {
        if let Some(value) = &target {
            if value.in_place {
                fidelity = Some("in_place".to_string());
            }
        }
    }
    Outcome {
        kind: kind.to_string(),
        ok,
        target,
        fidelity,
        reason,
        message: obj_text(map, "message").or_else(|| obj_text(map, "error")),
        filename: filename.map(str::to_string),
        preserved: parse_number(map.get("cells_preserved"))
            .or_else(|| parse_number(map.get("cellsPreserved"))),
    }
}

impl Outcome {
    pub fn is_degraded(&self) -> bool {
        if !self.ok {
            return true;
        }
        if let Some(fidelity) = &self.fidelity {
            if fidelity == "html" {
                if let Some(target) = &self.target {
                    if !target.in_place {
                        return true;
                    }
                }
            }
            return !matches!(
                fidelity.as_str(),
                "preserved" | "in_place" | "html" | "model_only"
            );
        }
        false
    }

    pub fn title(&self) -> String {
        if !self.ok {
            return "Save failed".to_string();
        }
        let degraded = self.is_degraded();
        if self.kind == "export" {
            if degraded {
                "Exported with a warning".to_string()
            } else {
                "Exported".to_string()
            }
        } else if degraded {
            "Saved with a warning".to_string()
        } else {
            "Saved".to_string()
        }
    }

    pub fn receipt_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.ok {
            let failure = if self.reason.as_deref() == Some("not_persisted") {
                "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
                    .to_string()
            } else {
                match &self.message {
                    Some(message) => message.clone(),
                    None => "The server did not report a save outcome.".to_string(),
                }
            };
            lines.push(failure);
            if self.reason.as_deref() != Some("not_persisted") {
                if let Some(reason) = &self.reason {
                    lines.push(format!("Why: {reason}"));
                }
            }
            return lines;
        }
        if let Some(target_line) = self.target_line() {
            lines.push(target_line);
        }
        if let Some(fidelity_line) = self.fidelity_line() {
            lines.push(fidelity_line);
        }
        if let Some(preserved) = self.preserved {
            lines.push(format!("Cells kept byte-identical: {preserved}"));
        }
        if let Some(message) = &self.message {
            lines.push(message.clone());
        }
        lines
    }

    fn target_line(&self) -> Option<String> {
        if self.kind == "export" {
            return self
                .filename
                .as_ref()
                .map(|name| format!("File: {name}"));
        }
        if let Some(target) = &self.target {
            let path = if !target.path.is_empty() {
                &target.path
            } else if !target.bucket.is_empty() {
                &target.bucket
            } else {
                return None;
            };
            return Some(if target.in_place {
                format!("Written in place: {path}")
            } else {
                format!("Written as a copy: {path} (the opened file is unchanged)")
            });
        }
        if self.ok && self.fidelity.as_deref() == Some("model_only") {
            return Some(
                "Saved in General Bots only — this item has no Drive file to update.".to_string(),
            );
        }
        if self.ok && self.kind != "export" && self.message.is_none() {
            return Some("The server did not report which file was written.".to_string());
        }
        None
    }

    fn fidelity_line(&self) -> Option<String> {
        let fidelity = self.fidelity.as_ref()?;
        let text = match fidelity.as_str() {
            "preserved" => "Fidelity: preserved — the original package was kept",
            "regenerated" => "Fidelity: regenerated — rebuilt from the editor model",
            "regenerated+theme" => "Fidelity: regenerated — rebuilt, original theme kept",
            "in_place" => "Fidelity: in place — the opened file was patched",
            "html" => "Fidelity: HTML copy — no Office package",
            "model_only" => "Fidelity: editor model only",
            "not_written" => "Fidelity: not written to Drive",
            _ => return Some(format!("Fidelity: {fidelity}")),
        };
        Some(text.to_string())
    }
}

pub fn body_from_headers(headers: &[(&str, &str)]) -> Value {
    let get = |name: &str| -> Option<&str> {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    };
    let fidelity = get("x-gb-pptx-fidelity")
        .or_else(|| get("x-gb-xlsx-fidelity"))
        .or_else(|| get("x-gb-docx-fidelity"));
    let raw_reason = get("x-gb-pptx-fidelity-reason")
        .or_else(|| get("x-gb-xlsx-fidelity-reason"));
    let reason = match raw_reason {
        Some("none") => None,
        other => other,
    };
    let mut map = Map::new();
    map.insert("success".to_string(), Value::Bool(true));
    if let Some(value) = fidelity {
        if !value.is_empty() {
            map.insert("fidelity".to_string(), Value::String(value.to_string()));
        }
    }
    if let Some(value) = reason {
        if !value.is_empty() {
            map.insert("reason".to_string(), Value::String(value.to_string()));
        }
    }
    for key in ["x-gb-cells-preserved", "x-gb-cells-reemitted", "x-gb-passthrough-warnings"] {
        if let Some(value) = get(key) {
            let json_key = match key {
                "x-gb-cells-preserved" => "cells_preserved",
                "x-gb-cells-reemitted" => "cells_reemitted",
                _ => "passthrough_warning_count",
            };
            map.insert(json_key.to_string(), Value::String(value.to_string()));
        }
    }
    Value::Object(map)
}
