//! Behavioral compatibility baseline contracts (#4547/#4574).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteContract {
    pub method: String,
    pub path: String,
    pub auth_required: bool,
    pub tenant_scoped: bool,
    pub owner_issue: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorChange {
    pub issue: u32,
    pub summary: String,
    pub rationale: String,
    pub reviewed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizedCapture {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Value,
    pub frames: Vec<Value>,
    pub redirect: Option<String>,
    pub set_cookie_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DifferenceKind {
    Status,
    MissingField,
    ExtraField,
    Value,
    Header,
    Redirect,
    FrameOrder,
    FrameMissing,
    FrameExtra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub kind: DifferenceKind,
    pub path: String,
    pub expected: String,
    pub actual: String,
}

/// Drop volatile fields before comparison. Cookies/tokens/content are scrubbed
/// by callers before they become fixtures; this only removes timestamps, IDs
/// and trace headers that legitimately vary per run.
pub fn normalize_capture(capture: &mut NormalizedCapture) {
    capture.headers.retain(|name, _| {
        !matches!(
            name.to_ascii_lowercase().as_str(),
            "date" | "x-request-id" | "x-gb-correlation-id" | "etag" | "set-cookie"
        )
    });
    normalize_value(&mut capture.body);
    for frame in &mut capture.frames {
        normalize_value(frame);
    }
}

fn normalize_value(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for volatile in ["timestamp", "created_at", "updated_at", "request_id", "trace_id"] {
                map.remove(volatile);
            }
            for (_, nested) in map.iter_mut() {
                normalize_value(nested);
            }
        }
        Value::Array(items) => {
            for item in items {
                normalize_value(item);
            }
        }
        _ => {}
    }
}

/// Strict structural comparison: changed status, missing field and reordered
/// frames each produce a useful deterministic diff.
#[must_use]
pub fn compare_captures(
    expected: &NormalizedCapture,
    actual: &NormalizedCapture,
) -> Vec<Difference> {
    let mut differences = Vec::new();
    if expected.status != actual.status {
        differences.push(Difference {
            kind: DifferenceKind::Status,
            path: "status".to_string(),
            expected: expected.status.to_string(),
            actual: actual.status.to_string(),
        });
    }
    if expected.redirect != actual.redirect {
        differences.push(Difference {
            kind: DifferenceKind::Redirect,
            path: "redirect".to_string(),
            expected: format!("{:?}", expected.redirect),
            actual: format!("{:?}", actual.redirect),
        });
    }
    if expected.set_cookie_names != actual.set_cookie_names {
        differences.push(Difference {
            kind: DifferenceKind::Header,
            path: "set-cookie".to_string(),
            expected: format!("{:?}", expected.set_cookie_names),
            actual: format!("{:?}", actual.set_cookie_names),
        });
    }
    for (name, expected_value) in &expected.headers {
        match actual.headers.get(name) {
            Some(actual_value) if actual_value == expected_value => {}
            Some(actual_value) => differences.push(Difference {
                kind: DifferenceKind::Header,
                path: format!("header:{name}"),
                expected: expected_value.clone(),
                actual: actual_value.clone(),
            }),
            None => differences.push(Difference {
                kind: DifferenceKind::Header,
                path: format!("header:{name}"),
                expected: expected_value.clone(),
                actual: "<missing>".to_string(),
            }),
        }
    }
    for name in actual.headers.keys() {
        if !expected.headers.contains_key(name) {
            differences.push(Difference {
                kind: DifferenceKind::Header,
                path: format!("header:{name}"),
                expected: "<absent>".to_string(),
                actual: "present".to_string(),
            });
        }
    }
    compare_json("body", &expected.body, &actual.body, &mut differences);
    for (index, expected_frame) in expected.frames.iter().enumerate() {
        match actual.frames.get(index) {
            Some(actual_frame) => {
                if expected_frame != actual_frame {
                    if frame_id(expected_frame) == frame_id(actual_frame) {
                        differences.push(Difference {
                            kind: DifferenceKind::Value,
                            path: format!("frames[{index}]"),
                            expected: expected_frame.to_string(),
                            actual: actual_frame.to_string(),
                        });
                    } else {
                        differences.push(Difference {
                            kind: DifferenceKind::FrameOrder,
                            path: format!("frames[{index}]"),
                            expected: frame_id(expected_frame),
                            actual: frame_id(actual_frame),
                        });
                    }
                }
            }
            None => differences.push(Difference {
                kind: DifferenceKind::FrameMissing,
                path: format!("frames[{index}]"),
                expected: frame_id(expected_frame),
                actual: "<missing>".to_string(),
            }),
        }
    }
    for index in expected.frames.len()..actual.frames.len() {
        differences.push(Difference {
            kind: DifferenceKind::FrameExtra,
            path: format!("frames[{index}]"),
            expected: "<absent>".to_string(),
            actual: actual
                .frames
                .get(index)
                .map(frame_id)
                .unwrap_or_default(),
        });
    }
    differences
}

fn frame_id(frame: &Value) -> String {
    frame
        .get("seq")
        .map(|value| value.to_string())
        .or_else(|| frame.get("type").map(|value| value.to_string()))
        .unwrap_or_else(|| frame.to_string())
}

fn compare_json(path: &str, expected: &Value, actual: &Value, out: &mut Vec<Difference>) {
    match (expected, actual) {
        (Value::Object(expected_map), Value::Object(actual_map)) => {
            for (key, expected_value) in expected_map {
                let child = format!("{path}.{key}");
                match actual_map.get(key) {
                    Some(actual_value) => compare_json(&child, expected_value, actual_value, out),
                    None => out.push(Difference {
                        kind: DifferenceKind::MissingField,
                        path: child,
                        expected: expected_value.to_string(),
                        actual: "<missing>".to_string(),
                    }),
                }
            }
            for (key, actual_value) in actual_map {
                if !expected_map.contains_key(key) {
                    out.push(Difference {
                        kind: DifferenceKind::ExtraField,
                        path: format!("{path}.{key}"),
                        expected: "<absent>".to_string(),
                        actual: actual_value.to_string(),
                    });
                }
            }
        }
        (Value::Array(expected_items), Value::Array(actual_items)) => {
            if expected_items.len() != actual_items.len() {
                out.push(Difference {
                    kind: DifferenceKind::Value,
                    path: format!("{path}.length"),
                    expected: expected_items.len().to_string(),
                    actual: actual_items.len().to_string(),
                });
            }
            for (index, expected_item) in expected_items.iter().enumerate() {
                if let Some(actual_item) = actual_items.get(index) {
                    compare_json(&format!("{path}[{index}]"), expected_item, actual_item, out);
                }
            }
        }
        _ if expected != actual => out.push(Difference {
            kind: DifferenceKind::Value,
            path: path.to_string(),
            expected: expected.to_string(),
            actual: actual.to_string(),
        }),
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeCoverage {
    pub mode: String,
    pub exercised: bool,
    pub skipped_reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn capture() -> NormalizedCapture {
        NormalizedCapture {
            status: 200,
            headers: BTreeMap::from([("content-type".to_string(), "application/json".to_string())]),
            body: json!({"ok": true, "items": [1, 2]}),
            frames: vec![json!({"seq": 1, "type": "delta"}), json!({"seq": 2, "type": "done"})],
            redirect: None,
            set_cookie_names: vec!["session".to_string()],
        }
    }

    #[test]
    fn changed_status_missing_field_and_frame_order_fail() {
        let expected = capture();
        let mut status_changed = capture();
        status_changed.status = 204;
        assert!(compare_captures(&expected, &status_changed)
            .iter()
            .any(|d| d.kind == DifferenceKind::Status));

        let mut missing = capture();
        missing.body = json!({"ok": true});
        assert!(compare_captures(&expected, &missing)
            .iter()
            .any(|d| d.kind == DifferenceKind::MissingField));

        let mut reordered = capture();
        reordered.frames.reverse();
        assert!(compare_captures(&expected, &reordered)
            .iter()
            .any(|d| d.kind == DifferenceKind::FrameOrder));
    }

    #[test]
    fn normalization_removes_volatile_fields() {
        let mut capture = capture();
        capture.body = json!({"ok": true, "timestamp": 42, "items": [1, 2]});
        capture.headers.insert("date".to_string(), "today".to_string());
        normalize_capture(&mut capture);
        assert!(capture.body.get("timestamp").is_none());
        assert!(!capture.headers.contains_key("date"));
    }
}
