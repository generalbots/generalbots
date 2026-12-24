//! Q04 report, sample and hardware validation.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use super::config::{integer_i64, integer_u64, non_empty_string, number_eq_int, specs_from_config};
use super::{
    WorkloadSpec, BASELINE_TASK, FORBIDDEN_KEYS, ISSUE, METRIC_FIELDS, SAMPLE_INPUT_FIELDS,
    SCHEMA, TASK,
};

fn finite_non_negative(value: &Value) -> bool {
    value
        .as_f64()
        .map(|number| number.is_finite() && number >= 0.0)
        .unwrap_or(false)
}

fn forbidden_problem(object: &Map<String, Value>, label: &str) -> Option<String> {
    let forbidden: Vec<String> = object
        .keys()
        .filter(|key| FORBIDDEN_KEYS.contains(&key.as_str()))
        .cloned()
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    if forbidden.is_empty() {
        None
    } else {
        Some(format!("{label} has content/PII keys {forbidden:?}"))
    }
}

pub(super) fn validate_hardware(hardware: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(object) = hardware.as_object() else {
        return vec!["hardware must be an object".to_string()];
    };
    if let Some(problem) = forbidden_problem(object, "hardware") {
        problems.push(problem);
    }
    for (field, key) in [
        ("cpu_model", "hardware.cpu_model"),
        ("os_kernel", "hardware.os_kernel"),
        ("runner_id", "hardware.runner_id"),
    ] {
        if non_empty_string(object.get(field)).is_none() {
            problems.push(format!("{key} must be a non-empty string"));
        }
    }
    if !integer_i64(object.get("logical_cpus"))
        .map(|value| value >= 1)
        .unwrap_or(false)
    {
        problems.push("hardware.logical_cpus must be a positive integer".to_string());
    }
    if !integer_u64(object.get("memory_bytes"))
        .map(|value| value > 0)
        .unwrap_or(false)
    {
        problems.push("hardware.memory_bytes must be a positive integer".to_string());
    }
    problems
}

fn validate_sample(sample: &Value, label: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(object) = sample.as_object() else {
        return vec![format!("{label} must be an object")];
    };
    if let Some(problem) = forbidden_problem(object, label) {
        problems.push(problem);
    }
    for key in object.keys() {
        if !METRIC_FIELDS.contains(&key.as_str()) {
            problems.push(format!("{label}.{key} is not a Q04 metric"));
        }
    }
    for metric in METRIC_FIELDS {
        match object.get(metric) {
            Some(value) if finite_non_negative(value) => {
                if matches!(metric, "peak_rss_bytes" | "decoded_bytes" | "bytes_rewritten")
                    && value.as_f64().unwrap_or(0.0) <= 0.0
                {
                    problems.push(format!("{label}.{metric} must be positive"));
                }
            }
            Some(_) => problems.push(format!("{label}.{metric} must be finite and non-negative")),
            None => problems.push(format!("{label}.{metric} is missing")),
        }
    }
    problems
}

pub(super) fn validate_report(report: &Value, config: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(root) = report.as_object() else {
        return vec!["report must be an object".to_string()];
    };
    if !number_eq_int(root.get("schema"), SCHEMA) {
        problems.push(format!("schema must be {SCHEMA}"));
    }
    if !number_eq_int(root.get("issue"), ISSUE) {
        problems.push(format!("issue must be {ISSUE}"));
    }
    if non_empty_string(root.get("task")).as_deref() != Some(TASK) {
        problems.push(format!("task must be {TASK}"));
    }
    if non_empty_string(root.get("baseline_task")).as_deref() != Some(BASELINE_TASK) {
        problems.push(format!("baseline_task must be {BASELINE_TASK}"));
    }
    let status = root.get("status").and_then(Value::as_str);
    if !matches!(status, Some("MEASURED") | Some("SKIP") | Some("UNVERIFIED")) {
        problems.push("status must be MEASURED, SKIP or UNVERIFIED".to_string());
    }
    let Some(cases) = root.get("cases").and_then(Value::as_array) else {
        problems.push("cases must be a list".to_string());
        return problems;
    };
    if status != Some("MEASURED") {
        if !cases.is_empty() {
            problems.push("a SKIP/UNVERIFIED report must not carry measured cases".to_string());
        }
        let reason = non_empty_string(root.get("reason"))
            .or_else(|| non_empty_string(root.get("skip_reason")));
        if reason.is_none() {
            problems.push("SKIP/UNVERIFIED report needs a non-empty reason/skip_reason".to_string());
        }
        return problems;
    }
    let specs = match specs_from_config(config) {
        Ok(specs) => specs,
        Err(error) => {
            problems.push(error);
            return problems;
        }
    };
    let by_id: BTreeMap<String, &WorkloadSpec> = specs.iter().map(|spec| (spec.id.clone(), spec)).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    if let Some(hardware) = root.get("hardware") {
        problems.extend(validate_hardware(hardware));
    } else {
        problems.push("hardware is missing".to_string());
    }
    for case in cases {
        let Some(object) = case.as_object() else {
            problems.push("every Q04 case must be an object".to_string());
            continue;
        };
        let id = non_empty_string(object.get("id")).unwrap_or_else(|| "?".to_string());
        let Some(spec) = by_id.get(&id) else {
            problems.push(format!("unknown Q04 workload id '{id}'"));
            continue;
        };
        if !seen.insert(id.clone()) {
            problems.push(format!("duplicate Q04 workload id '{id}'"));
        }
        if let Some(problem) = forbidden_problem(object, &format!("case {id}")) {
            problems.push(problem);
        }
        for key in object.keys() {
            if !matches!(
                key.as_str(),
                "id" | "app" | "class" | "format" | "fixture" | "fixture_bytes" | "cold" | "warm"
            ) {
                problems.push(format!("case {id}.{key} is not a Q04 case field"));
            }
        }
        if non_empty_string(object.get("app")).as_deref() != Some(spec.app.as_str()) {
            problems.push(format!("case {id}.app must be '{}'", spec.app));
        }
        if non_empty_string(object.get("class")).as_deref() != Some(spec.class.as_str()) {
            problems.push(format!("case {id}.class must be '{}'", spec.class));
        }
        if non_empty_string(object.get("format")).as_deref() != Some(spec.format.as_str()) {
            problems.push(format!("case {id}.format must be '{}'", spec.format));
        }
        if non_empty_string(object.get("fixture")).as_deref() != Some(spec.fixture.as_str()) {
            problems.push(format!("case {id}.fixture must be '{}'", spec.fixture));
        }
        if integer_u64(object.get("fixture_bytes")) != Some(spec.fixture_bytes) {
            problems.push(format!("case {id}.fixture_bytes must be {}", spec.fixture_bytes));
        }
        for (mode, expected) in [("cold", spec.cold_samples), ("warm", spec.warm_samples)] {
            let Some(stage) = object.get(mode).and_then(Value::as_object) else {
                problems.push(format!("case {id}.{mode} must be an object"));
                continue;
            };
            if let Some(problem) = forbidden_problem(stage, &format!("case {id}.{mode}")) {
                problems.push(problem);
            }
            for key in stage.keys() {
                if key != "sample_count" && key != "samples" {
                    problems.push(format!("case {id}.{mode}.{key} is not a Q04 stage field"));
                }
            }
            let sample_count = integer_i64(stage.get("sample_count"));
            if sample_count != Some(expected) {
                problems.push(format!(
                    "case {id}.{mode}.sample_count must be {expected} (deterministic sample count)"
                ));
            }
            match stage.get("samples").and_then(Value::as_array) {
                Some(samples) => {
                    if samples.len() as i64 != expected {
                        problems.push(format!(
                            "case {id}.{mode}.samples has {} entries, need {expected}",
                            samples.len()
                        ));
                    }
                    for (index, sample) in samples.iter().enumerate() {
                        problems.extend(validate_sample(
                            sample,
                            &format!("case {id}.{mode}.samples[{index}]"),
                        ));
                    }
                }
                None => problems.push(format!("case {id}.{mode}.samples must be a list")),
            }
        }
    }
    for spec in &specs {
        if !seen.contains(&spec.id) {
            problems.push(format!("missing Q04 workload '{}'", spec.id));
        }
    }
    problems
}

pub(super) fn validate_sample_input(sample: &Value, label: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(object) = sample.as_object() else {
        return vec![format!("{label} must be an object")];
    };
    if let Some(problem) = forbidden_problem(object, label) {
        problems.push(problem);
    }
    for key in object.keys() {
        if !SAMPLE_INPUT_FIELDS.contains(&key.as_str()) {
            problems.push(format!("{label}.{key} is not a workload sample field"));
        }
    }
    for field in SAMPLE_INPUT_FIELDS {
        match object.get(field) {
            Some(value) if finite_non_negative(value) => {
                if matches!(field, "decoded_bytes" | "bytes_rewritten")
                    && value.as_f64().unwrap_or(0.0) <= 0.0
                {
                    problems.push(format!("{label}.{field} must be positive"));
                }
            }
            Some(_) => problems.push(format!("{label}.{field} must be finite and non-negative")),
            None => problems.push(format!("{label}.{field} is missing")),
        }
    }
    problems
}
