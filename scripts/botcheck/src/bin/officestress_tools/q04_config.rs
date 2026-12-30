//! Q04 config loading, workload parsing and declaration validation.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    WorkloadSpec, ALLOWED_FORMATS, BASELINE_TASK, COLD_SAMPLES, GENERATED_FIXTURE_MAX_BYTES,
    GENERATED_FIXTURE_MIN_BYTES, HARDWARE_FIELDS, ISSUE, METRIC_FIELDS, REGRESSION_AGGREGATION,
    REQUIRED_APPS, REQUIRED_CLASSES, TASK, UNVERIFIED_METRICS, WARM_SAMPLES,
};

pub(super) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(super) fn default_config() -> PathBuf {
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

pub(super) fn load_config(path: &Path) -> Result<Value, String> {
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

pub(super) fn integer_i64(value: Option<&Value>) -> Option<i64> {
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

pub(super) fn integer_u64(value: Option<&Value>) -> Option<u64> {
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

pub(super) fn number_eq_int(value: Option<&Value>, expected: i64) -> bool {
    number_f64(value).map(|value| value == expected as f64).unwrap_or(false)
}

fn list_of_strings(value: Option<&Value>) -> Option<Vec<String>> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

pub(super) fn non_empty_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

pub(super) fn read_sample_policy(config: &Value) -> Result<(i64, i64, String), String> {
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

pub(super) fn read_regression_aggregation(config: &Value) -> Result<String, String> {
    let policy = config
        .get("sample_policy")
        .and_then(Value::as_object)
        .ok_or_else(|| "office_q04.sample_policy must be a mapping".to_string())?;
    non_empty_string(policy.get("regression_aggregation")).ok_or_else(|| {
        "sample_policy.regression_aggregation must be a non-empty string".to_string()
    })
}

pub(super) fn specs_from_config(config: &Value) -> Result<Vec<WorkloadSpec>, String> {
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
        if fixture.starts_with("officestress:")
            && !(GENERATED_FIXTURE_MIN_BYTES..=GENERATED_FIXTURE_MAX_BYTES).contains(&fixture_bytes)
        {
            return Err(format!(
                "Q04 workload {id}: generated fixture_bytes {fixture_bytes} outside {}-{} bytes (5..100 MiB corpus bounds)",
                GENERATED_FIXTURE_MIN_BYTES, GENERATED_FIXTURE_MAX_BYTES
            ));
        }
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

pub(super) fn validate_config(config: &Value) -> Vec<String> {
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
    match read_regression_aggregation(config) {
        Ok(aggregation) => {
            if aggregation != REGRESSION_AGGREGATION {
                problems.push(format!(
                    "sample_policy.regression_aggregation must be {REGRESSION_AGGREGATION}"
                ));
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
    for metric in &metrics {
        if UNVERIFIED_METRICS.contains(&metric.as_str()) {
            problems.push(format!(
                "office_q04.metrics must not declare unverified metric '{metric}'"
            ));
        } else if !METRIC_FIELDS.contains(&metric.as_str()) {
            problems.push(format!("office_q04.metrics declares unknown metric '{metric}'"));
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
