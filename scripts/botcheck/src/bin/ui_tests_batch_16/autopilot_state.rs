//! State machine + binding + text port of
//! botui/ui/suite/goals/tests/3227_autopilot_test.js
//! and modules 13_autopilot_state.js.

use std::collections::BTreeMap;

use serde_json::Value;

pub const AUTOPILOT_STATES: [&str; 5] = ["manual", "running", "paused", "failed", "done"];

pub(crate) fn strings(key: &str) -> Option<&'static str> {
    Some(match key {
        "goals-autopilot-state-manual" => "Manual",
        "goals-autopilot-state-running" => "Running",
        "goals-autopilot-state-paused" => "Paused",
        "goals-autopilot-state-failed" => "Failed",
        "goals-autopilot-state-done" => "Done",
        "goals-autopilot-a11y" => "Autopilot: { $state }",
        "goals-autopilot-open-runs" => "Open in the Runs tab",
        "goals-autopilot-last-run" => "Last run: { $when }",
        "goals-autopilot-failure-ratio" => "Failures: { $count } of { $max }",
        "goals-autopilot-failure-count" => "Failures: { $count }",
        "goals-autopilot-program-none" => "Metric source",
        "goals-autopilot-reason-owner" => "Paused by the owner",
        "goals-autopilot-reason-failure" => "Paused after repeated failures",
        "goals-autopilot-reason-archived" => "Paused because the objective is archived",
        "goals-autopilot-reason-budget" => "Paused at the checkpoint budget",
        "goals-autopilot-reason-stopped" => "Run stopped",
        "goals-autopilot-reason-generic" => "Reason: { $reason }",
        "goals-autopilot-unknown" => "Unknown run status: { $status }",
        "goals-autopilot-last-output" => "Last output: { $text }",
        "goals-autopilot-api-status" => "API status: { $status }",
        "goals-autopilot-objective-summary" => "Autopilot: { $states }",
        "goals-autopilot-label" => "Autopilot",
        "goals-autopilot-legend-title" => "Autopilot states",
        "goals-autopilot-legend-hint" => "The state comes from the goal-run API.",
        "goals-autopilot-binding-note" => "A key result without a run stays manual.",
        "goals-autopilot-filter-label" => "Filtered by key result: { $title }",
        "goals-autopilot-filter-clear" => "Clear filter",
        _ => return None,
    })
}

pub fn default_label(state_name: &str) -> &'static str {
    match state_name {
        "manual" => "Manual",
        "running" => "Running",
        "paused" => "Paused",
        "failed" => "Failed",
        "done" => "Done",
        _ => "Manual",
    }
}

pub fn default_hint(state_name: &str) -> &'static str {
    match state_name {
        "manual" => "Human check-ins only.",
        "running" => "AutoTask bound and executing.",
        "paused" => "Paused by the owner, a failure budget or a kill switch.",
        "failed" => "The last run failed or the program is stale.",
        "done" => "Target reached.",
        _ => "",
    }
}

fn api_status_state(status: &str) -> Option<&'static str> {
    Some(match status {
        "running" => "running",
        "paused" => "paused",
        "failed" => "failed",
        "completed" => "done",
        "stopped" => "manual",
        _ => return None,
    })
}

fn js_string_opt(run: &Value, key: &str) -> String {
    match run.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "true".to_string(),
        Some(Value::Bool(false)) => "false".to_string(),
        Some(other) => other.to_string(),
    }
}

pub(crate) fn truthy_string(run: &Value, key: &str) -> Option<String> {
    match run.get(key) {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Number(number)) if number.as_f64() != Some(0.0) => Some(number.to_string()),
        Some(Value::Bool(true)) => Some("true".to_string()),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutopilotInfo {
    pub state: &'static str,
    pub raw_status: String,
    pub warning: String,
}

pub fn autopilot_state(run: Option<&Value>) -> AutopilotInfo {
    let run = match run {
        Some(value) if matches!(value, Value::Object(_)) => value,
        _ => {
            return AutopilotInfo {
                state: "manual",
                raw_status: String::new(),
                warning: "no_run".to_string(),
            }
        }
    };
    let raw = js_string_opt(run, "status").trim().to_lowercase();
    let derived = js_string_opt(run, "autopilot_state")
        .trim()
        .to_lowercase();
    if raw.is_empty() && derived.is_empty() {
        return AutopilotInfo {
            state: "manual",
            raw_status: String::new(),
            warning: "missing_status".to_string(),
        };
    }
    let source = if api_status_state(&derived).is_some() {
        derived.as_str()
    } else {
        raw.as_str()
    };
    match api_status_state(source) {
        Some(mapped) => AutopilotInfo {
            state: mapped,
            raw_status: raw,
            warning: String::new(),
        },
        None => AutopilotInfo {
            state: "manual",
            raw_status: raw.clone(),
            warning: format!("unknown_status:\"{raw}\""),
        },
    }
}

pub(crate) fn js_number_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

pub(crate) fn target_key(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => {
            if text.is_empty() {
                String::new()
            } else if let Ok(number) = text.trim().parse::<f64>() {
                if number.is_finite() {
                    js_number_string(number)
                } else {
                    text.trim().to_string()
                }
            } else {
                text.trim().to_string()
            }
        }
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() => js_number_string(value),
            _ => number.to_string(),
        },
        Some(Value::Bool(true)) => "1".to_string(),
        Some(Value::Bool(false)) => "0".to_string(),
        Some(other) => other.to_string().trim().to_string(),
    }
}

pub(crate) fn explicit_key_result_id(run: &Value) -> Option<String> {
    for key in ["key_result_id", "key_result", "kr_id"] {
        if let Some(value) = truthy_string(run, key) {
            return Some(value);
        }
    }
    None
}

fn pick_index(runs: &[Value], candidates: &[usize]) -> Option<usize> {
    let first = *candidates.first()?;
    for active in ["running", "paused", "failed"] {
        for index in candidates {
            let status = match runs[*index].get("status") {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Null) | None => "undefined".to_string(),
                Some(other) => other.to_string(),
            };
            if status == active {
                return Some(*index);
            }
        }
    }
    Some(first)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub run: Value,
    pub strategy: String,
}

pub fn bind_runs(key_results: &[Value], runs: &[Value]) -> BTreeMap<String, Binding> {
    let mut by_kr: BTreeMap<String, Binding> = BTreeMap::new();
    let mut target_count: BTreeMap<String, usize> = BTreeMap::new();
    for kr in key_results {
        let key = target_key(kr.get("target_value"));
        if !key.is_empty() {
            *target_count.entry(key).or_insert(0) += 1;
        }
    }
    let mut claimed: Vec<usize> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let Some(id) = explicit_key_result_id(run) else {
            continue;
        };
        if by_kr.contains_key(&id) {
            continue;
        }
        let known = key_results.iter().any(|kr| {
            kr.get("id")
                .and_then(Value::as_str)
                .map(|candidate| candidate == id.as_str())
                .unwrap_or(false)
        });
        if !known {
            continue;
        }
        by_kr.insert(
            id,
            Binding {
                run: run.clone(),
                strategy: "id".to_string(),
            },
        );
        claimed.push(index);
    }
    for kr in key_results {
        let Some(kr_id) = kr
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
        else {
            continue;
        };
        if by_kr.contains_key(&kr_id) {
            continue;
        }
        let key = target_key(kr.get("target_value"));
        if key.is_empty() || target_count.get(&key).copied() != Some(1) {
            continue;
        }
        let candidates: Vec<usize> = runs
            .iter()
            .enumerate()
            .filter(|(index, run)| {
                !claimed.contains(index) && target_key(run.get("target_value")) == key
            })
            .map(|(index, _)| index)
            .collect();
        let Some(position) = pick_index(runs, &candidates) else {
            continue;
        };
        let run = &runs[position];
        by_kr.insert(
            kr_id,
            Binding {
                run: run.clone(),
                strategy: "target".to_string(),
            },
        );
        if !claimed.contains(&position) {
            claimed.push(position);
        }
    }
    by_kr
}

pub(crate) fn number_value(value: Option<&Value>) -> Option<f64> {
    match value {
        None => None,
        Some(Value::Null) => Some(0.0),
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        Some(Value::Bool(true)) => Some(1.0),
        Some(Value::Bool(false)) => Some(0.0),
        Some(_) => None,
    }
}
