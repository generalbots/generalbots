//! Q04 (#4718) — Rust Office workload profiles, budgets and measurement gate.
//!
//! The declared matrix lives in `ops/office-slo.yaml` under `office_q04`.
//! This module turns that declaration into a repeatable cold/warm measurement
//! plan, validates real hardware reports, and fails closed on missing samples
//! or exceeded budgets. It never fabricates a latency, RSS or byte count:
//! declarations are budgets only, and absent measurements stay UNVERIFIED.

use crate::runner::{self, detect_environment, Environment};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const ISSUE: i64 = 4718;
pub const TASK: &str = "Q04";
pub const BASELINE_TASK: &str = "A02";
pub const SCHEMA: i64 = 1;
pub const COLD_SAMPLES: i64 = 3;
pub const WARM_SAMPLES: i64 = 3;
pub const REGRESSION_PCT: f64 = 10.0;

pub const HARDWARE_FIELDS: [&str; 5] = [
    "cpu_model",
    "logical_cpus",
    "memory_bytes",
    "os_kernel",
    "runner_id",
];
pub const METRIC_FIELDS: [&str; 8] = [
    "peak_rss_bytes",
    "decoded_bytes",
    "open_latency_ms",
    "first_viewport_ms",
    "edit_latency_ms",
    "save_latency_ms",
    "cancellation_time_ms",
    "bytes_rewritten",
];
/// Fields that the external workload adapter writes to `{sample_file}`. The
/// harness adds `peak_rss_bytes` from its own process measurement.
pub const SAMPLE_INPUT_FIELDS: [&str; 7] = [
    "decoded_bytes",
    "open_latency_ms",
    "first_viewport_ms",
    "edit_latency_ms",
    "save_latency_ms",
    "cancellation_time_ms",
    "bytes_rewritten",
];
const REQUIRED_APPS: [&str; 3] = ["docs", "sheets", "slides"];
const REQUIRED_CLASSES: [&str; 3] = ["small", "typical", "large"];
const ALLOWED_FORMATS: [&str; 3] = ["docx", "xlsx", "pptx"];
const FORBIDDEN_KEYS: [&str; 14] = [
    "content", "text", "document", "body", "value", "cells", "paragraphs", "rows", "payload",
    "data", "snippet", "raw", "html", "xml",
];

const DEFAULT_OUT: &str = "/tmp/opencode/officestress-q04";
const DEFAULT_REPORT: &str = "/tmp/opencode/officestress-q04/report.json";
const USAGE: &str = "usage: officestress-tools q04 [--self-test | --plan | --run | --gate]\n\
  [--config PATH] [--report PATH] [--baseline PATH] [--out DIR]\n\
  [--workload-cmd TEMPLATE] [--timeout SECONDS] [--require-runtime] [--json]";

#[derive(Debug, Clone)]
pub struct WorkloadSpec {
    pub id: String,
    pub app: String,
    pub class: String,
    pub format: String,
    pub fixture: String,
    pub fixture_bytes: u64,
    pub budgets: BTreeMap<String, f64>,
    pub cold_samples: i64,
    pub warm_samples: i64,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn default_config() -> PathBuf {
    repo_root().join("ops").join("office-slo.yaml")
}

// ---------------------------------------------------------------------------
// Minimal YAML subset loader for the `office_q04` block (kept local so the
// harness stays dependency-light and matches check-office-memory's parser).
// ---------------------------------------------------------------------------

fn strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut quoted = false;
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && (index == 0 || matches!(chars[index - 1], ' ' | '\t')) {
            break;
        }
        out.push(ch);
    }
    out.trim_end().to_string()
}

fn scalar(token: &str) -> Value {
    let token = token.trim();
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 2
        && chars[0] == chars[chars.len() - 1]
        && (chars[0] == '"' || chars[0] == '\'')
    {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return Value::String(inner);
    }
    let lowered = token.to_lowercase();
    if lowered == "true" {
        return Value::Bool(true);
    }
    if lowered == "false" {
        return Value::Bool(false);
    }
    if lowered == "null" || lowered == "~" || token.is_empty() {
        return Value::Null;
    }
    if token.starts_with('[') && token.ends_with(']') {
        let inner = token[1..token.len() - 1].trim();
        if inner.is_empty() {
            return Value::Array(Vec::new());
        }
        return Value::Array(inner.split(',').map(scalar).collect());
    }
    if let Ok(value) = token.parse::<i64>() {
        return Value::Number(value.into());
    }
    if let Ok(value) = token.parse::<f64>() {
        if let Some(number) = serde_json::Number::from_f64(value) {
            return Value::Number(number);
        }
    }
    Value::String(token.to_string())
}

fn parse_yaml_block(lines: &[(usize, String)], index: &mut usize, indent: usize) -> Result<Value, String> {
    if *index >= lines.len() {
        return Ok(json!({}));
    }
    if lines[*index].1.starts_with("- ") {
        let mut items = Vec::new();
        while *index < lines.len() && lines[*index].0 == indent && lines[*index].1.starts_with("- ") {
            let content = lines[*index].1[2..].trim().to_string();
            *index += 1;
            let Some((key_part, value_part)) = content.split_once(':') else {
                items.push(scalar(&content));
                continue;
            };
            let key = key_part.trim().to_string();
            let mut item = Map::new();
            if !value_part.trim().is_empty() {
                item.insert(key, scalar(value_part));
            } else if *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_yaml_block(lines, index, nested_indent)?;
                item.insert(key, nested);
            } else {
                item.insert(key, Value::Null);
            }
            while *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_yaml_block(lines, index, nested_indent)?;
                if let Value::Object(map) = nested {
                    for (k, v) in map {
                        item.insert(k, v);
                    }
                } else {
                    break;
                }
            }
            items.push(Value::Object(item));
        }
        return Ok(Value::Array(items));
    }
    let mut mapping = Map::new();
    while *index < lines.len() && lines[*index].0 == indent && !lines[*index].1.starts_with("- ") {
        let line = lines[*index].1.clone();
        let Some((key_part, value_part)) = line.split_once(':') else {
            return Err(format!("expected 'key: value', got '{line}'"));
        };
        let key = key_part.trim().to_string();
        *index += 1;
        if !value_part.trim().is_empty() {
            mapping.insert(key, scalar(value_part));
        } else if *index < lines.len() && lines[*index].0 > indent {
            let nested_indent = lines[*index].0;
            let nested = parse_yaml_block(lines, index, nested_indent)?;
            mapping.insert(key, nested);
        } else {
            mapping.insert(key, Value::Null);
        }
    }
    Ok(Value::Object(mapping))
}

fn parse_simple_yaml(text: &str) -> Result<Value, String> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.len() - stripped.trim_start_matches(' ').len();
        lines.push((indent, stripped.trim().to_string()));
    }
    let mut index = 0usize;
    let first_indent = lines.first().map(|line| line.0).unwrap_or(0);
    let parsed = parse_yaml_block(&lines, &mut index, first_indent)?;
    if !parsed.is_object() {
        return Err("the Q04 config must be a mapping at the top level".to_string());
    }
    Ok(parsed)
}

fn extract_section(text: &str, key: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let target = format!("{key}:");
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == target.as_str())
        .map(|(index, _)| index)
        .collect();
    if starts.len() != 1 {
        return Err(format!("expected exactly one top-level '{key}' block"));
    }
    let start = starts[0];
    let mut stop = lines.len();
    for (offset, line) in lines.iter().enumerate().skip(start + 1) {
        let leading_space = line.chars().next().map(|ch| ch.is_whitespace()).unwrap_or(false);
        if !line.trim().is_empty() && !leading_space {
            stop = offset;
            break;
        }
    }
    Ok(lines[start..stop].join("\n"))
}

fn load_config(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let section = extract_section(&text, "office_q04")?;
    let parsed = parse_simple_yaml(&section)?;
    match parsed.get("office_q04") {
        Some(Value::Object(map)) => Ok(Value::Object(map.clone())),
        _ => Err(format!("{}: missing 'office_q04' mapping", path.display())),
    }
}

// ---------------------------------------------------------------------------
// Config validation and workload parsing
// ---------------------------------------------------------------------------

fn number_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    }
}

fn integer_i64(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => {
            if let Some(value) = number.as_i64() {
                Some(value)
            } else if let Some(value) = number.as_u64() {
                i64::try_from(value).ok()
            } else {
                number.as_f64().filter(|v| v.fract() == 0.0).map(|v| v as i64)
            }
        }
        _ => None,
    }
}

fn integer_u64(value: Option<&Value>) -> Option<u64> {
    match value {
        Some(Value::Number(number)) => {
            if let Some(value) = number.as_u64() {
                Some(value)
            } else if let Some(value) = number.as_i64() {
                u64::try_from(value).ok()
            } else {
                number
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 0.0 && v.fract() == 0.0)
                    .map(|v| v as u64)
            }
        }
        _ => None,
    }
}

fn number_eq_int(value: Option<&Value>, expected: i64) -> bool {
    number_f64(value).map(|value| value == expected as f64).unwrap_or(false)
}

fn list_of_strings(value: Option<&Value>) -> Option<Vec<String>> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

fn non_empty_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn read_sample_policy(config: &Value) -> Result<(i64, i64, String), String> {
    let policy = config
        .get("sample_policy")
        .and_then(Value::as_object)
        .ok_or_else(|| "office_q04.sample_policy must be a mapping".to_string())?;
    let cold = integer_i64(policy.get("cold_samples"))
        .ok_or_else(|| "sample_policy.cold_samples must be an integer".to_string())?;
    let warm = integer_i64(policy.get("warm_samples"))
        .ok_or_else(|| "sample_policy.warm_samples must be an integer".to_string())?;
    let aggregation = non_empty_string(policy.get("aggregation"))
        .ok_or_else(|| "sample_policy.aggregation must be a non-empty string".to_string())?;
    Ok((cold, warm, aggregation))
}

fn specs_from_config(config: &Value) -> Result<Vec<WorkloadSpec>, String> {
    let (cold_samples, warm_samples, _) = read_sample_policy(config)?;
    if cold_samples < 1 || warm_samples < 1 {
        return Err("sample counts must be positive".to_string());
    }
    let workloads = config
        .get("workloads")
        .and_then(Value::as_array)
        .ok_or_else(|| "office_q04.workloads must be a non-empty list".to_string())?;
    if workloads.is_empty() {
        return Err("office_q04.workloads must be a non-empty list".to_string());
    }
    let mut specs = Vec::new();
    let mut seen = BTreeSet::new();
    for item in workloads {
        let object = item
            .as_object()
            .ok_or_else(|| "every Q04 workload must be a mapping".to_string())?;
        let id = non_empty_string(object.get("id"))
            .ok_or_else(|| "every Q04 workload needs a non-empty id".to_string())?;
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate Q04 workload id '{id}'"));
        }
        let app = non_empty_string(object.get("app"))
            .ok_or_else(|| format!("Q04 workload {id}: missing app"))?;
        let class = non_empty_string(object.get("class"))
            .ok_or_else(|| format!("Q04 workload {id}: missing class"))?;
        let format = non_empty_string(object.get("format"))
            .ok_or_else(|| format!("Q04 workload {id}: missing format"))?;
        let fixture = non_empty_string(object.get("fixture"))
            .ok_or_else(|| format!("Q04 workload {id}: missing fixture"))?;
        if !REQUIRED_APPS.contains(&app.as_str()) {
            return Err(format!("Q04 workload {id}: unknown app '{app}'"));
        }
        if !REQUIRED_CLASSES.contains(&class.as_str()) {
            return Err(format!("Q04 workload {id}: unknown class '{class}'"));
        }
        if !ALLOWED_FORMATS.contains(&format.as_str()) {
            return Err(format!("Q04 workload {id}: unsupported format '{format}'"));
        }
        let fixture_bytes = integer_u64(object.get("fixture_bytes"))
            .filter(|value| *value > 0)
            .ok_or_else(|| format!("Q04 workload {id}: fixture_bytes must be positive"))?;
        let budget_object = object
            .get("budgets")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("Q04 workload {id}: budgets must be a mapping"))?;
        for key in budget_object.keys() {
            if !METRIC_FIELDS.contains(&key.as_str()) {
                return Err(format!("Q04 workload {id}: unknown budget key '{key}'"));
            }
        }
        let mut budgets = BTreeMap::new();
        for metric in METRIC_FIELDS {
            let value = number_f64(budget_object.get(metric))
                .filter(|value| value.is_finite() && *value > 0.0)
                .ok_or_else(|| format!("Q04 workload {id}: budget '{metric}' must be positive"))?;
            budgets.insert(metric.to_string(), value);
        }
        specs.push(WorkloadSpec {
            id,
            app,
            class,
            format,
            fixture,
            fixture_bytes,
            budgets,
            cold_samples,
            warm_samples,
        });
    }
    for app in REQUIRED_APPS {
        for class in REQUIRED_CLASSES {
            if !specs.iter().any(|spec| spec.app == app && spec.class == class) {
                return Err(format!("Q04 workload matrix is missing {app}-{class}"));
            }
        }
    }
    Ok(specs)
}

fn validate_config(config: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    if !number_eq_int(config.get("issue"), ISSUE) {
        problems.push(format!("office_q04.issue must be {ISSUE}"));
    }
    if non_empty_string(config.get("task")).as_deref() != Some(TASK) {
        problems.push(format!("office_q04.task must be {TASK}"));
    }
    if non_empty_string(config.get("baseline_task")).as_deref() != Some(BASELINE_TASK) {
        problems.push(format!("office_q04.baseline_task must be {BASELINE_TASK}"));
    }
    let status = non_empty_string(config.get("status")).unwrap_or_default();
    if !status.starts_with("declared") {
        problems.push(
            "office_q04.status must remain a declared-* budget table, not measured evidence"
                .to_string(),
        );
    }
    if non_empty_string(config.get("blocked_scope")).is_none() {
        problems.push("office_q04.blocked_scope must state explicit exclusions".to_string());
    }
    match read_sample_policy(config) {
        Ok((cold, warm, aggregation)) => {
            if cold != COLD_SAMPLES {
                problems.push(format!("sample_policy.cold_samples must be {COLD_SAMPLES}"));
            }
            if warm != WARM_SAMPLES {
                problems.push(format!("sample_policy.warm_samples must be {WARM_SAMPLES}"));
            }
            if aggregation != "per_sample_max" {
                problems.push("sample_policy.aggregation must be per_sample_max".to_string());
            }
        }
        Err(error) => problems.push(error),
    }
    let hardware_fields = list_of_strings(config.get("hardware_fields")).unwrap_or_default();
    for field in HARDWARE_FIELDS {
        if !hardware_fields.iter().any(|candidate| candidate == field) {
            problems.push(format!("office_q04.hardware_fields is missing '{field}'"));
        }
    }
    let metrics = list_of_strings(config.get("metrics")).unwrap_or_default();
    for metric in METRIC_FIELDS {
        if !metrics.iter().any(|candidate| candidate == metric) {
            problems.push(format!("office_q04.metrics is missing '{metric}'"));
        }
    }
    match specs_from_config(config) {
        Ok(specs) => {
            if specs.len() != REQUIRED_APPS.len() * REQUIRED_CLASSES.len() {
                problems.push(format!(
                    "office_q04.workloads must declare exactly {} docs/sheets/slides x small/typical/large cases",
                    REQUIRED_APPS.len()
                ));
            }
            for spec in &specs {
                if spec.budgets.get("decoded_bytes").copied().unwrap_or(0.0) < spec.fixture_bytes as f64 {
                    problems.push(format!(
                        "Q04 workload {}: decoded_bytes budget must be at least fixture_bytes",
                        spec.id
                    ));
                }
                if spec.budgets.get("bytes_rewritten").copied().unwrap_or(0.0) < spec.fixture_bytes as f64 {
                    problems.push(format!(
                        "Q04 workload {}: bytes_rewritten budget must be at least fixture_bytes",
                        spec.id
                    ));
                }
            }
        }
        Err(error) => problems.push(error),
    }
    problems
}

// ---------------------------------------------------------------------------
// Report validation and budget evaluation
// ---------------------------------------------------------------------------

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

fn validate_hardware(hardware: &Value) -> Vec<String> {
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
                if metric == "peak_rss_bytes" && value.as_f64().unwrap_or(0.0) <= 0.0 {
                    problems.push(format!("{label}.peak_rss_bytes must be positive"));
                }
            }
            Some(_) => problems.push(format!("{label}.{metric} must be finite and non-negative")),
            None => problems.push(format!("{label}.{metric} is missing")),
        }
    }
    problems
}

fn validate_report(report: &Value, config: &Value) -> Vec<String> {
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

fn max_metrics_for_case(case: &Value) -> BTreeMap<String, f64> {
    let mut maxima: BTreeMap<String, f64> = BTreeMap::new();
    for mode in ["cold", "warm"] {
        if let Some(samples) = case
            .get(mode)
            .and_then(|stage| stage.get("samples"))
            .and_then(Value::as_array)
        {
            for sample in samples {
                if let Some(object) = sample.as_object() {
                    for metric in METRIC_FIELDS {
                        if let Some(value) = object.get(metric).and_then(Value::as_f64) {
                            maxima
                                .entry(metric.to_string())
                                .and_modify(|current| {
                                    if value > *current {
                                        *current = value;
                                    }
                                })
                                .or_insert(value);
                        }
                    }
                }
            }
        }
    }
    maxima
}

fn hardware_equal(left: &Value, right: &Value) -> bool {
    match (left.as_object(), right.as_object()) {
        (Some(a), Some(b)) => HARDWARE_FIELDS
            .iter()
            .all(|field| a.get(*field) == b.get(*field)),
        _ => false,
    }
}

fn unverified_result(problems: Vec<String>, reason: Option<String>) -> Value {
    let breaches: Vec<Value> = problems
        .iter()
        .map(|problem| json!({"case": "-", "detail": problem}))
        .collect();
    let mut result = json!({
        "verdict": "UNVERIFIED",
        "checked": 0,
        "cases": [],
        "breaches": breaches,
        "comparison": "UNVERIFIED",
        "a02_comparison": "UNVERIFIED",
    });
    if let Some(object) = result.as_object_mut() {
        if let Some(reason) = reason {
            object.insert("reason".to_string(), Value::String(reason));
        }
    }
    result
}

pub fn evaluate_report(report: &Value, config: &Value, baseline: Option<&Value>) -> Value {
    let status = report.get("status").and_then(Value::as_str).unwrap_or("");
    let problems = validate_report(report, config);
    if status != "MEASURED" {
        let reason = report
            .get("reason")
            .or_else(|| report.get("skip_reason"))
            .and_then(Value::as_str)
            .map(str::to_string);
        return unverified_result(problems, reason);
    }
    if !problems.is_empty() {
        return unverified_result(problems, None);
    }
    let specs = match specs_from_config(config) {
        Ok(specs) => specs,
        Err(error) => return unverified_result(vec![error], None),
    };
    let baseline_eligible = baseline
        .map(|base| {
            validate_report(base, config).is_empty()
                && base.get("status").and_then(Value::as_str) == Some("MEASURED")
                && report.get("hardware").map(|hardware| {
                    base.get("hardware")
                        .map(|other| hardware_equal(hardware, other))
                        .unwrap_or(false)
                }).unwrap_or(false)
        })
        .unwrap_or(false);
    let baseline_peaks: BTreeMap<String, BTreeMap<String, f64>> = if baseline_eligible {
        baseline
            .and_then(|base| base.get("cases").and_then(Value::as_array))
            .map(|cases| {
                cases
                    .iter()
                    .filter_map(|case| {
                        case.get("id")
                            .and_then(Value::as_str)
                            .map(|id| (id.to_string(), max_metrics_for_case(case)))
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let cases_by_id: BTreeMap<String, &Value> = report
        .get("cases")
        .and_then(Value::as_array)
        .map(|cases| {
            cases
                .iter()
                .filter_map(|case| {
                    case.get("id")
                        .and_then(Value::as_str)
                        .map(|id| (id.to_string(), case))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut breaches: Vec<Value> = Vec::new();
    let mut results: Vec<Value> = Vec::new();
    for spec in &specs {
        let Some(case) = cases_by_id.get(&spec.id) else {
            continue;
        };
        let maxima = max_metrics_for_case(case);
        let mut local: Vec<String> = Vec::new();
        for metric in METRIC_FIELDS {
            let actual = maxima.get(metric).copied().unwrap_or(0.0);
            let budget = spec.budgets.get(metric).copied().unwrap_or(0.0);
            if actual > budget {
                local.push(format!(
                    "{metric} {actual:.2} exceeds budget {budget:.2}"
                ));
            }
        }
        if baseline_eligible {
            if let Some(base_metrics) = baseline_peaks.get(&spec.id) {
                for metric in METRIC_FIELDS {
                    let before = base_metrics.get(metric).copied().unwrap_or(0.0);
                    let after = maxima.get(metric).copied().unwrap_or(0.0);
                    if before > 0.0 {
                        let percent = (after - before) / before * 100.0;
                        if percent > REGRESSION_PCT {
                            local.push(format!(
                                "{metric} regressed {percent:.1}% over baseline (limit {REGRESSION_PCT:.0}%)"
                            ));
                        }
                    }
                }
            }
        }
        let met = local.is_empty();
        results.push(json!({
            "case": spec.id.clone(),
            "app": spec.app.clone(),
            "class": spec.class.clone(),
            "sample_counts": {"cold": spec.cold_samples, "warm": spec.warm_samples},
            "max_metrics": maxima,
            "budgets": spec.budgets.clone(),
            "met": met,
        }));
        if !met {
            breaches.push(json!({"case": spec.id, "detail": local.join("; ")}));
        }
    }
    let comparison = if baseline.is_none() {
        "UNVERIFIED"
    } else if baseline_eligible {
        "ENFORCED"
    } else if baseline
        .map(|base| {
            validate_report(base, config).is_empty()
                && base.get("status").and_then(Value::as_str) == Some("MEASURED")
        })
        .unwrap_or(false)
    {
        "UNVERIFIED_HARDWARE_MISMATCH"
    } else {
        "UNVERIFIED_BASELINE_INVALID"
    };
    let verdict = if breaches.is_empty() { "PASS" } else { "FAIL" };
    json!({
        "verdict": verdict,
        "checked": results.len(),
        "sample_counts": {"cold": COLD_SAMPLES, "warm": WARM_SAMPLES, "cases": specs.len()},
        "cases": results,
        "breaches": breaches,
        "comparison": comparison,
        "a02_comparison": "UNVERIFIED",
        "a02_reason": "A02 records the timing protocol only; no measured A02 baseline exists yet",
    })
}

pub fn render(result: &Value) -> String {
    let verdict = result.get("verdict").and_then(Value::as_str).unwrap_or("UNVERIFIED");
    let checked = result.get("checked").and_then(Value::as_i64).unwrap_or(0);
    let comparison = result.get("comparison").and_then(Value::as_str).unwrap_or("UNVERIFIED");
    let breaches = result
        .get("breaches")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut lines = vec![format!(
        "Rust Office Q04 gate: verdict={verdict} checked={checked} breaches={} comparison={comparison} a02_comparison=UNVERIFIED",
        breaches.len()
    )];
    if let Some(cases) = result.get("cases").and_then(Value::as_array) {
        for case in cases {
            let met = case.get("met").and_then(Value::as_bool).unwrap_or(false);
            let status = if met { "PASS" } else { "FAIL" };
            let id = case.get("case").and_then(Value::as_str).unwrap_or("");
            let counts = case.get("sample_counts").cloned().unwrap_or(Value::Null);
            lines.push(format!(
                "  {status} {id}: cold={} warm={} sample counts",
                counts.get("cold").and_then(Value::as_i64).unwrap_or(0),
                counts.get("warm").and_then(Value::as_i64).unwrap_or(0)
            ));
        }
    }
    for breach in &breaches {
        let id = breach.get("case").and_then(Value::as_str).unwrap_or("-");
        let detail = breach.get("detail").and_then(Value::as_str).unwrap_or("");
        lines.push(format!("  BREACH {id}: {detail}"));
    }
    if verdict == "UNVERIFIED" {
        if let Some(reason) = result.get("reason").and_then(Value::as_str) {
            lines.push(format!("  UNVERIFIED reason: {reason}"));
        }
        if result.get("a02_reason").is_some() {
            lines.push("  A02 comparison: UNVERIFIED (protocol only; no measured baseline)".to_string());
        }
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Repeatable plan (no measurements invented)
// ---------------------------------------------------------------------------

pub fn build_plan(config: &Value) -> Result<Value, String> {
    let specs = specs_from_config(config)?;
    let (cold, warm, aggregation) = read_sample_policy(config)?;
    let workloads: Vec<Value> = specs
        .iter()
        .map(|spec| {
            json!({
                "id": spec.id.clone(),
                "app": spec.app.clone(),
                "class": spec.class.clone(),
                "format": spec.format.clone(),
                "fixture": spec.fixture.clone(),
                "fixture_bytes": spec.fixture_bytes,
                "cold_samples": spec.cold_samples,
                "warm_samples": spec.warm_samples,
                "budgets": spec.budgets.clone(),
            })
        })
        .collect();
    Ok(json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "task": TASK,
        "baseline_task": BASELINE_TASK,
        "status": "UNVERIFIED",
        "measurements": Value::Null,
        "sample_policy": {
            "cold_samples": cold,
            "warm_samples": warm,
            "aggregation": aggregation,
            "required_sample_counts": {"cold": COLD_SAMPLES, "warm": WARM_SAMPLES},
        },
        "hardware_fields": HARDWARE_FIELDS,
        "metrics": METRIC_FIELDS,
        "workloads": workloads,
        "comparison_to_a02": {
            "status": "UNVERIFIED",
            "reason": "A02 records the timing protocol only; no measured A02 baseline exists yet",
        },
        "sample_file_contract": {
            "required_fields": SAMPLE_INPUT_FIELDS,
            "peak_rss_bytes": "measured by the harness from the process (VmHWM/ru_maxrss/time -v)",
            "no_document_content": true,
        },
    }))
}

// ---------------------------------------------------------------------------
// Runner: hardware capture and process measurements
// ---------------------------------------------------------------------------

fn read_text(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn detect_hardware() -> Value {
    let cpu_model = read_text("/proc/cpuinfo")
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("model name"))
                .and_then(|line| line.split_once(':'))
                .map(|(_, value)| value.trim().to_string())
        })
        .filter(|value| !value.is_empty());
    let logical_cpus = std::thread::available_parallelism()
        .map(|count| count.get() as i64)
        .unwrap_or(0);
    let memory_bytes = read_text("/proc/meminfo").and_then(|text| {
        text.lines()
            .find(|line| line.starts_with("MemTotal:"))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u64>().ok())
            .map(|kb| kb.saturating_mul(1024))
    });
    let os_kernel = read_text("/proc/sys/kernel/osrelease")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let runner_id = env::var("Q04_RUNNER_ID")
        .ok()
        .or_else(|| env::var("GITHUB_RUN_ID").ok())
        .or_else(|| env::var("HOSTNAME").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    json!({
        "cpu_model": cpu_model,
        "logical_cpus": logical_cpus,
        "memory_bytes": memory_bytes,
        "os_kernel": os_kernel,
        "runner_id": runner_id,
    })
}

fn write_json(report: &Value, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(report)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

fn load_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let document: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    if !document.is_object() {
        return Err(format!("{}: expected a JSON object", path.display()));
    }
    Ok(document)
}

fn validate_sample_input(sample: &Value, label: &str) -> Vec<String> {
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
            Some(value) if finite_non_negative(value) => {}
            Some(_) => problems.push(format!("{label}.{field} must be finite and non-negative")),
            None => problems.push(format!("{label}.{field} is missing")),
        }
    }
    problems
}

fn materialize_fixture(spec: &WorkloadSpec, out_dir: &Path) -> Result<String, String> {
    if let Some(corpus_id) = spec.fixture.strip_prefix("officestress:") {
        let ids = [corpus_id.to_string()];
        let corpus = crate::measure::generate_corpus(&ids, &out_dir.join("corpus"))?;
        let path = corpus
            .get(corpus_id)
            .and_then(|item| item.get("path"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("generated corpus has no path for {corpus_id}"))?;
        return Ok(path.to_string());
    }
    let path = repo_root().join(&spec.fixture);
    if !path.is_file() {
        return Err(format!("fixture not found: {}", path.display()));
    }
    Ok(path.to_string_lossy().into_owned())
}

fn read_measured_sample(
    sample_path: &Path,
    peak_rss_bytes: u64,
    label: &str,
) -> Result<Value, String> {
    let document = load_json(sample_path)?;
    let problems = validate_sample_input(&document, label);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let mut sample = Map::new();
    for field in SAMPLE_INPUT_FIELDS {
        sample.insert(field.to_string(), document.get(field).cloned().unwrap_or(Value::Null));
    }
    sample.insert("peak_rss_bytes".to_string(), json!(peak_rss_bytes));
    Ok(Value::Object(sample))
}

fn environment_report(env: &Environment) -> Value {
    json!({
        "time_binary": env.time_binary.clone(),
        "rss_sources": ["proc:/proc/<pid>/status", "/usr/bin/time -v", "os.wait4(ru_maxrss)"],
        "workload_configured": env.workload_template.is_some(),
    })
}

fn unverified_report(reason: String, hardware: Value, errors: Vec<String>) -> Value {
    json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "task": TASK,
        "baseline_task": BASELINE_TASK,
        "status": "UNVERIFIED",
        "reason": reason,
        "hardware": hardware,
        "cases": [],
        "errors": errors,
    })
}

fn run_measurements(config: &Value, args: &Args) -> Result<Value, String> {
    let specs = specs_from_config(config)?;
    let hardware = detect_hardware();
    let hardware_problems = validate_hardware(&hardware);
    if !hardware_problems.is_empty() {
        return Ok(unverified_report(
            format!("hardware capture incomplete: {}", hardware_problems.join("; ")),
            hardware,
            hardware_problems,
        ));
    }
    let template = args.workload_cmd.clone().unwrap_or_default();
    let env = detect_environment(Some(template.clone()), None);
    if !env.available() {
        return Ok(unverified_report(env.reason(), hardware, Vec::new()));
    }
    let out_dir = Path::new(&args.out);
    fs::create_dir_all(out_dir).map_err(|error| format!("{}: {error}", out_dir.display()))?;
    let mut cases: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for spec in &specs {
        let fixture_path = match materialize_fixture(spec, out_dir) {
            Ok(path) => path,
            Err(error) => return Ok(unverified_report(error.clone(), hardware, vec![error])),
        };
        let mut cold_samples: Vec<Value> = Vec::new();
        let mut warm_samples: Vec<Value> = Vec::new();
        for (mode, count) in [("cold", spec.cold_samples), ("warm", spec.warm_samples)] {
            let target = if mode == "cold" { &mut cold_samples } else { &mut warm_samples };
            for iteration in 1..=count {
                let sample_path = out_dir.join("samples").join(format!(
                    "{}-{}-{iteration}.json",
                    spec.id, mode
                ));
                if let Some(parent) = sample_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("{}: {error}", parent.display()))?;
                }
                let _ = fs::remove_file(&sample_path);
                let mut fields: BTreeMap<String, String> = BTreeMap::new();
                fields.insert("id".to_string(), spec.id.clone());
                fields.insert("app".to_string(), spec.app.clone());
                fields.insert("class".to_string(), spec.class.clone());
                fields.insert("format".to_string(), spec.format.clone());
                fields.insert("fixture".to_string(), fixture_path.clone());
                fields.insert("file".to_string(), fixture_path.clone());
                fields.insert("fixture_id".to_string(), spec.fixture.clone());
                fields.insert("fixture_bytes".to_string(), spec.fixture_bytes.to_string());
                fields.insert("mode".to_string(), mode.to_string());
                fields.insert("iteration".to_string(), iteration.to_string());
                fields.insert(
                    "sample_file".to_string(),
                    sample_path.to_string_lossy().into_owned(),
                );
                let label = format!("case {}.{mode}.iteration[{iteration}]", spec.id);
                let observed = match runner::run_once(&env, &fields, args.timeout, true) {
                    Ok(value) => value,
                    Err(error) => {
                        let message = format!("{label}: {error}");
                        errors.push(message.clone());
                        return Ok(unverified_report(message, hardware.clone(), errors));
                    }
                };
                let exit_code = observed.get("exit_code").and_then(Value::as_i64).unwrap_or(-1);
                if exit_code != 0 {
                    let message = format!("{label}: workload exited with code {exit_code}");
                    errors.push(message.clone());
                    return Ok(unverified_report(message, hardware.clone(), errors));
                }
                let peak_mb = observed
                    .get("peak_rss_mb")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                if !(peak_mb.is_finite() && peak_mb > 0.0) {
                    let message = format!("{label}: runner produced no positive peak RSS");
                    errors.push(message.clone());
                    return Ok(unverified_report(message, hardware.clone(), errors));
                }
                let peak_bytes = (peak_mb * 1024.0 * 1024.0).round() as u64;
                let sample = match read_measured_sample(&sample_path, peak_bytes, &label) {
                    Ok(sample) => sample,
                    Err(error) => {
                        errors.push(format!("{label}: {error}"));
                        return Ok(unverified_report(error, hardware.clone(), errors));
                    }
                };
                target.push(sample);
            }
        }
        cases.push(json!({
            "id": spec.id.clone(),
            "app": spec.app.clone(),
            "class": spec.class.clone(),
            "format": spec.format.clone(),
            "fixture": spec.fixture.clone(),
            "fixture_bytes": spec.fixture_bytes,
            "cold": {"sample_count": spec.cold_samples, "samples": cold_samples},
            "warm": {"sample_count": spec.warm_samples, "samples": warm_samples},
        }));
    }
    let mut report = json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "task": TASK,
        "baseline_task": BASELINE_TASK,
        "status": "MEASURED",
        "hardware": hardware,
        "environment": environment_report(&env),
        "sample_policy": {"cold_samples": COLD_SAMPLES, "warm_samples": WARM_SAMPLES, "aggregation": "per_sample_max"},
        "cases": cases,
    });
    let baseline = match args.baseline.as_ref() {
        Some(path) => Some(load_json(path)?),
        None => None,
    };
    let gate = evaluate_report(&report, config, baseline.as_ref());
    if let Some(object) = report.as_object_mut() {
        object.insert("gate".to_string(), gate);
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Args {
    action: String,
    config: PathBuf,
    report: PathBuf,
    baseline: Option<PathBuf>,
    workload_cmd: Option<String>,
    out: PathBuf,
    timeout: i64,
    require_runtime: bool,
    json: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            action: String::new(),
            config: default_config(),
            report: PathBuf::from(DEFAULT_REPORT),
            baseline: None,
            workload_cmd: None,
            out: PathBuf::from(DEFAULT_OUT),
            timeout: runner::DEFAULT_TIMEOUT_S,
            require_runtime: false,
            json: false,
        }
    }
}

fn take_arg(argv: &[String], index: &mut usize, inline: Option<&str>, error: &str) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    argv.get(*index).cloned().ok_or_else(|| error.to_string())
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];
        let (name, inline) = match arg.split_once('=') {
            Some((left, right)) if left.starts_with("--") => (left.to_string(), Some(right.to_string())),
            _ => (arg.clone(), None),
        };
        let inline_ref = inline.as_deref();
        match name.as_str() {
            "--self-test" => args.action = "self-test".to_string(),
            "--plan" => args.action = "plan".to_string(),
            "--run" => args.action = "run".to_string(),
            "--gate" => args.action = "gate".to_string(),
            "--config" => {
                args.config = PathBuf::from(take_arg(argv, &mut index, inline_ref, "argument --config: expected one argument")?)
            }
            "--report" => {
                args.report = PathBuf::from(take_arg(argv, &mut index, inline_ref, "argument --report: expected one argument")?)
            }
            "--baseline" => {
                args.baseline = Some(PathBuf::from(take_arg(argv, &mut index, inline_ref, "argument --baseline: expected one argument")?))
            }
            "--workload-cmd" => {
                args.workload_cmd = Some(take_arg(argv, &mut index, inline_ref, "argument --workload-cmd: expected one argument")?)
            }
            "--out" => {
                args.out = PathBuf::from(take_arg(argv, &mut index, inline_ref, "argument --out: expected one argument")?)
            }
            "--timeout" => {
                let value = take_arg(argv, &mut index, inline_ref, "argument --timeout: expected one argument")?;
                args.timeout = value.trim().parse::<i64>().map_err(|_| format!("argument --timeout: invalid int value: '{value}'"))?;
            }
            "--require-runtime" => args.require_runtime = true,
            "--json" => args.json = true,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    if args.action.is_empty() {
        return Err("one of --self-test --plan --run --gate is required".to_string());
    }
    Ok(args)
}

fn print_json(value: &Value) {
    match serde_json::to_string_pretty(value) {
        Ok(text) => println!("{text}"),
        Err(_) => println!("{{}}"),
    }
}

fn gate_mode(args: &Args, verbose: bool) -> i32 {
    let report = match load_json(&args.report) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let config = match load_config(&args.config) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let problems = validate_config(&config);
    if !problems.is_empty() {
        eprintln!("error: invalid Q04 declaration: {}", problems.join("; "));
        return 2;
    }
    let baseline = match args.baseline.as_ref() {
        Some(path) => match load_json(path) {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        },
        None => None,
    };
    let result = evaluate_report(&report, &config, baseline.as_ref());
    if verbose {
        if args.json {
            print_json(&result);
        } else {
            println!("{}", render(&result));
        }
    }
    if result.get("verdict").and_then(Value::as_str) == Some("PASS") {
        0
    } else {
        1
    }
}

pub fn run_cli(argv: &[String]) -> i32 {
    let args = match parse_args(argv) {
        Ok(args) => args,
        Err(error) => {
            if error.as_str() != USAGE {
                eprintln!("error: {error}");
            }
            eprintln!("{USAGE}");
            return if error.as_str() == USAGE { 0 } else { 2 };
        }
    };
    if args.action == "self-test" {
        return self_test_with_config(&args.config);
    }
    let config = match load_config(&args.config) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let problems = validate_config(&config);
    if !problems.is_empty() {
        for problem in problems {
            eprintln!("  PROBLEM {problem}");
        }
        return 1;
    }
    match args.action.as_str() {
        "plan" => match build_plan(&config) {
            Ok(plan) => {
                print_json(&plan);
                0
            }
            Err(error) => {
                eprintln!("error: {error}");
                2
            }
        },
        "gate" => gate_mode(&args, true),
        "run" => {
            let report = if args.workload_cmd.as_deref().unwrap_or("").is_empty() {
                json!({
                    "schema": SCHEMA,
                    "issue": ISSUE,
                    "task": TASK,
                    "baseline_task": BASELINE_TASK,
                    "status": "UNVERIFIED",
                    "reason": "no --workload-cmd supplied; Q04 measurements remain UNVERIFIED (never invented)",
                    "hardware": detect_hardware(),
                    "cases": [],
                })
            } else {
                match run_measurements(&config, &args) {
                    Ok(report) => report,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                }
            };
            if let Err(error) = write_json(&report, &args.report) {
                eprintln!("error: {error}");
                return 2;
            }
            if args.json {
                print_json(&report);
            } else {
                let gate = report.get("gate").cloned().unwrap_or_else(|| {
                    let baseline = args.baseline.as_ref().and_then(|path| load_json(path).ok());
                    evaluate_report(&report, &config, baseline.as_ref())
                });
                println!("{}", render(&gate));
                println!("report: {}", args.report.display());
            }
            let status = report.get("status").and_then(Value::as_str).unwrap_or("UNVERIFIED");
            if status == "UNVERIFIED" {
                if args.workload_cmd.as_deref().unwrap_or("").is_empty() {
                    return if args.require_runtime { 2 } else { 0 };
                }
                return 1;
            }
            let gate = report
                .get("gate")
                .cloned()
                .unwrap_or_else(|| evaluate_report(&report, &config, None));
            if gate.get("verdict").and_then(Value::as_str) == Some("PASS") { 0 } else { 1 }
        }
        _ => 2,
    }
}

// ---------------------------------------------------------------------------
// Offline self-test (synthetic fixtures validate logic only, not evidence)
// ---------------------------------------------------------------------------

struct Checks {
    checks: i64,
    failures: Vec<String>,
}

impl Checks {
    fn new() -> Self {
        Self { checks: 0, failures: Vec::new() }
    }

    fn check(&mut self, condition: bool, label: &str) {
        self.checks += 1;
        if !condition {
            self.failures.push(label.to_string());
        }
    }
}

fn synthetic_hardware() -> Value {
    json!({
        "cpu_model": "selftest-cpu",
        "logical_cpus": 8,
        "memory_bytes": 17_179_869_184u64,
        "os_kernel": "selftest-kernel",
        "runner_id": "selftest-runner",
    })
}

fn synthetic_sample(spec: &WorkloadSpec) -> Value {
    let mut sample = Map::new();
    for metric in METRIC_FIELDS {
        let budget = spec.budgets.get(metric).copied().unwrap_or(1.0);
        let value = if metric == "peak_rss_bytes" {
            (budget / 2.0).max(1.0)
        } else {
            budget / 2.0
        };
        sample.insert(metric.to_string(), Value::from(value));
    }
    Value::Object(sample)
}

fn synthetic_report(config: &Value) -> Result<Value, String> {
    let specs = specs_from_config(config)?;
    let mut cases = Vec::new();
    for spec in &specs {
        let cold: Vec<Value> = (0..spec.cold_samples).map(|_| synthetic_sample(spec)).collect();
        let warm: Vec<Value> = (0..spec.warm_samples).map(|_| synthetic_sample(spec)).collect();
        cases.push(json!({
            "id": spec.id.clone(),
            "app": spec.app.clone(),
            "class": spec.class.clone(),
            "format": spec.format.clone(),
            "fixture": spec.fixture.clone(),
            "fixture_bytes": spec.fixture_bytes,
            "cold": {"sample_count": spec.cold_samples, "samples": cold},
            "warm": {"sample_count": spec.warm_samples, "samples": warm},
        }));
    }
    Ok(json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "task": TASK,
        "baseline_task": BASELINE_TASK,
        "status": "MEASURED",
        "hardware": synthetic_hardware(),
        "cases": cases,
    }))
}

fn first_budget_mut<'a>(
    report: &'a mut Value,
    spec: &WorkloadSpec,
    metric: &str,
) -> Option<&'a mut Value> {
    report
        .get_mut("cases")?
        .as_array_mut()?
        .iter_mut()
        .find(|case| case.get("id").and_then(Value::as_str) == Some(spec.id.as_str()))?
        .get_mut("cold")?
        .get_mut("samples")?
        .as_array_mut()?
        .first_mut()?
        .get_mut(metric)
}

fn test_config(config: &Value, checks: &mut Checks) {
    checks.check(validate_config(config).is_empty(), "Q04 config validates declared workloads, metrics and budgets");
    let specs = specs_from_config(config).unwrap_or_default();
    checks.check(specs.len() == 9, "Q04 matrix has three apps x three classes");
    let mut bad_issue = config.clone();
    if let Some(object) = bad_issue.as_object_mut() {
        object.insert("issue".to_string(), json!(1));
    }
    checks.check(!validate_config(&bad_issue).is_empty(), "Q04 wrong issue rejected");
    let mut measured_status = config.clone();
    if let Some(object) = measured_status.as_object_mut() {
        object.insert("status".to_string(), json!("measured"));
    }
    checks.check(!validate_config(&measured_status).is_empty(), "Q04 measured status rejected in budget declaration");
    let mut short_policy = config.clone();
    if let Some(policy) = short_policy.get_mut("sample_policy").and_then(Value::as_object_mut) {
        policy.insert("cold_samples".to_string(), json!(2));
    }
    checks.check(!validate_config(&short_policy).is_empty(), "Q04 short sample policy rejected");
    let mut missing_metric = config.clone();
    if let Some(metrics) = missing_metric.get_mut("metrics").and_then(Value::as_array_mut) {
        metrics.retain(|item| item.as_str() != Some("cancellation_time_ms"));
    }
    checks.check(!validate_config(&missing_metric).is_empty(), "Q04 missing metric declaration rejected");
    let mut missing_workload = config.clone();
    if let Some(workloads) = missing_workload.get_mut("workloads").and_then(Value::as_array_mut) {
        workloads.pop();
    }
    checks.check(!validate_config(&missing_workload).is_empty(), "Q04 missing workload rejected");
}

fn test_plan(config: &Value, checks: &mut Checks) -> Result<(), String> {
    let plan = build_plan(config)?;
    checks.check(plan.get("status").and_then(Value::as_str) == Some("UNVERIFIED"), "Q04 plan status is UNVERIFIED");
    checks.check(plan.get("measurements").map(Value::is_null).unwrap_or(false), "Q04 plan contains no measurements");
    checks.check(plan.get("issue").and_then(Value::as_i64) == Some(ISSUE), "Q04 plan records issue 4718");
    checks.check(plan.get("baseline_task").and_then(Value::as_str) == Some("A02"), "Q04 plan names A02 baseline");
    checks.check(
        plan.get("sample_policy")
            .and_then(|policy| policy.get("required_sample_counts"))
            .map(|counts| counts.get("cold").and_then(Value::as_i64) == Some(COLD_SAMPLES)
                && counts.get("warm").and_then(Value::as_i64) == Some(WARM_SAMPLES))
            .unwrap_or(false),
        "Q04 plan states deterministic cold/warm sample counts",
    );
    let workload_count = plan
        .get("workloads")
        .and_then(Value::as_array)
        .map(|items| items.len())
        .unwrap_or(0);
    checks.check(workload_count == 9, "Q04 plan lists every workload");
    Ok(())
}

fn test_schema_and_gate(config: &Value, checks: &mut Checks) -> Result<(), String> {
    let specs = specs_from_config(config)?;
    let report = synthetic_report(config)?;
    checks.check(validate_report(&report, config).is_empty(), "Q04 synthetic in-budget report is valid");
    checks.check(
        evaluate_report(&report, config, None).get("verdict").and_then(Value::as_str) == Some("PASS"),
        "Q04 in-budget report passes the budget gate",
    );
    checks.check(
        evaluate_report(&report, config, None).get("a02_comparison").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 A02 comparison stays UNVERIFIED without measurements",
    );
    for spec in &specs {
        for metric in METRIC_FIELDS {
            let mut over = report.clone();
            let budget = spec.budgets.get(metric).copied().unwrap_or(0.0);
            if let Some(value) = first_budget_mut(&mut over, spec, metric) {
                *value = Value::from(budget + 1.0);
            }
            let result = evaluate_report(&over, config, None);
            let detail = result
                .get("breaches")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
                .and_then(|item| item.get("detail"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let label = format!("Q04 over-budget {metric} fails");
            checks.check(
                result.get("verdict").and_then(Value::as_str) == Some("FAIL")
                    && detail.contains(metric)
                    && detail.contains("exceeds budget"),
                &label,
            );
        }
    }
    let mut missing_cold = report.clone();
    if let Some(samples) = missing_cold
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
    {
        samples.pop();
    }
    checks.check(
        !validate_report(&missing_cold, config).is_empty()
            && evaluate_report(&missing_cold, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 missing cold sample stays UNVERIFIED",
    );
    let mut short_count = report.clone();
    if let Some(stage) = short_count
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(Value::as_object_mut)
    {
        stage.insert("sample_count".to_string(), json!(2));
    }
    checks.check(
        evaluate_report(&short_count, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 short sample count stays UNVERIFIED",
    );
    let mut missing_cancel = report.clone();
    if let Some(sample) = missing_cancel
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("warm"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.remove("cancellation_time_ms");
    }
    checks.check(
        evaluate_report(&missing_cancel, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 missing cancellation_time_ms stays UNVERIFIED",
    );
    let mut content = report.clone();
    if let Some(sample) = content
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.insert("body".to_string(), json!("private document text"));
    }
    checks.check(
        !validate_report(&content, config).is_empty()
            && evaluate_report(&content, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 content key in sample is rejected",
    );
    let mut no_hardware = report.clone();
    if let Some(object) = no_hardware.as_object_mut() {
        object.remove("hardware");
    }
    checks.check(
        evaluate_report(&no_hardware, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 missing hardware stays UNVERIFIED",
    );
    let mut regression = report.clone();
    if let Some(case) = regression
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
    {
        if let Some(sample) = case
            .get_mut("cold")
            .and_then(|stage| stage.get_mut("samples"))
            .and_then(Value::as_array_mut)
            .and_then(|samples| samples.first_mut())
            .and_then(Value::as_object_mut)
        {
            let before = sample.get("peak_rss_bytes").and_then(Value::as_f64).unwrap_or(1.0);
            sample.insert("peak_rss_bytes".to_string(), json!(((before * 1.25).max(1.0)).floor()));
        }
    }
    let baseline = report.clone();
    let regressed = evaluate_report(&regression, config, Some(&baseline));
    let regressed_ok = regressed
        .get("breaches")
        .and_then(Value::as_array)
        .map(|items| {
            items.iter().any(|item| {
                item.get("detail")
                    .and_then(Value::as_str)
                    .map(|detail| detail.contains("regressed"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    checks.check(
        regressed.get("verdict").and_then(Value::as_str) == Some("FAIL")
            && regressed.get("comparison").and_then(Value::as_str) == Some("ENFORCED")
            && regressed_ok,
        "Q04 matching-hardware 10% regression fails",
    );
    let mut different_hardware = baseline.clone();
    if let Some(object) = different_hardware.get_mut("hardware").and_then(Value::as_object_mut) {
        object.insert("cpu_model".to_string(), json!("other-cpu"));
    }
    let mismatch = evaluate_report(&report, config, Some(&different_hardware));
    checks.check(
        mismatch.get("comparison").and_then(Value::as_str) == Some("UNVERIFIED_HARDWARE_MISMATCH"),
        "Q04 mismatched hardware comparison stays UNVERIFIED",
    );
    let skip = json!({
        "schema": SCHEMA, "issue": ISSUE, "task": TASK, "baseline_task": BASELINE_TASK,
        "status": "SKIP", "skip_reason": "no workload command", "cases": [],
    });
    checks.check(validate_report(&skip, config).is_empty(), "Q04 SKIP report is valid");
    checks.check(
        evaluate_report(&skip, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 UNVERIFIED report never becomes PASS",
    );
    Ok(())
}

fn test_cli_gate(config_path: &Path, config: &Value, checks: &mut Checks, tmp: &Path) -> Result<(), String> {
    let measured = tmp.join("q04-measured.json");
    write_json(&synthetic_report(config)?, &measured)?;
    let good_args = Args {
        action: "gate".to_string(),
        config: config_path.to_path_buf(),
        report: measured,
        ..Args::default()
    };
    checks.check(gate_mode(&good_args, false) == 0, "Q04 gate CLI passes an in-budget report");
    let unverified = tmp.join("q04-unverified.json");
    write_json(
        &json!({
            "schema": SCHEMA, "issue": ISSUE, "task": TASK, "baseline_task": BASELINE_TASK,
            "status": "UNVERIFIED", "reason": "no measurements supplied", "cases": [],
        }),
        &unverified,
    )?;
    let bad_args = Args {
        action: "gate".to_string(),
        config: config_path.to_path_buf(),
        report: unverified,
        ..Args::default()
    };
    checks.check(gate_mode(&bad_args, false) == 1, "Q04 gate CLI fails closed on UNVERIFIED");
    Ok(())
}

fn self_test_with_config(config_path: &Path) -> i32 {
    let mut checks = Checks::new();
    let result = (|| -> Result<(), String> {
        let config = load_config(config_path)?;
        checks.check(validate_config(&config).is_empty(), "real Q04 declaration is valid");
        test_config(&config, &mut checks);
        test_plan(&config, &mut checks)?;
        test_schema_and_gate(&config, &mut checks)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("office-q04-selftest-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&tmp).map_err(|error| error.to_string())?;
        let cli_result = test_cli_gate(config_path, &config, &mut checks, &tmp);
        let _ = fs::remove_dir_all(&tmp);
        cli_result?;
        Ok(())
    })();
    if let Err(error) = result {
        println!("Q04 self-test: unexpected error: {error}");
        return 1;
    }
    println!(
        "Q04 harness self-test: {}/{} checks passed",
        checks.checks, checks.checks
    );
    if !checks.failures.is_empty() {
        for failure in &checks.failures {
            println!("  FAIL {failure}");
        }
        return 1;
    }
    0
}

pub fn self_test() -> i32 {
    let path = default_config();
    self_test_with_config(&path)
}
