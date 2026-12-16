//! Memory profiles, case ceilings and the offline gate for #2531.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const ISSUE: i64 = 2531;
pub const SCHEMA: i64 = 1;
pub const REFERENCE_PROFILE: &str = "laptop-4gb";
pub const REFERENCE_LIMIT_MB: i64 = 4096;
pub const REGRESSION_PCT: f64 = 10.0;
pub const SOAK_CYCLES: i64 = 20;
pub const MAX_SOAK_CYCLES: i64 = 100;
pub const SOAK_RETURN_TOLERANCE_PCT: f64 = 10.0;
pub const MAX_SESSION_CACHE_GROWTH_MB: f64 = 16.0;

pub const PROFILES: [(&str, i64); 3] = [
    ("laptop-2gb", 2048),
    ("laptop-4gb", 4096),
    ("laptop-8gb", 8192),
];

pub const CASE_SPECS: [(&str, &str, i64, i64); 3] = [
    ("docs-large", "docx", 25, 900),
    ("sheets-large", "xlsx", 25, 1200),
    ("slides-large", "pptx", 50, 1100),
];

pub const NUMERIC_CASE_FIELDS: [&str; 7] = [
    "baseline_rss_mb",
    "peak_rss_mb",
    "return_rss_mb",
    "exit_code",
    "cycles",
    "session_cache_growth_mb",
    "events_with_content",
];
pub const OPTIONAL_CASE_FIELDS: [&str; 2] = ["browser_heap_mb", "wire_bytes"];
pub const FORBIDDEN_OBSERVATION_KEYS: [&str; 14] = [
    "content",
    "text",
    "document",
    "body",
    "value",
    "cells",
    "paragraphs",
    "rows",
    "payload",
    "data",
    "snippet",
    "raw",
    "html",
    "xml",
];

pub fn case_spec(case_id: &str) -> Option<(&'static str, i64, i64)> {
    CASE_SPECS
        .iter()
        .find(|(id, _, _, _)| *id == case_id)
        .map(|(_, kind, size_mb, ceiling)| (*kind, *size_mb, *ceiling))
}

pub fn profile_limit(profile: &str) -> Option<i64> {
    PROFILES
        .iter()
        .find(|(name, _)| *name == profile)
        .map(|(_, limit)| *limit)
}

pub fn profile_names() -> Vec<&'static str> {
    let mut names = PROFILES.to_vec();
    names.sort_by_key(|(_, limit)| *limit);
    names.into_iter().map(|(name, _)| name).collect()
}

pub fn round_ties_even(value: f64) -> f64 {
    let floor = value.floor();
    let fraction = value - floor;
    if fraction < 0.5 {
        floor
    } else if fraction > 0.5 {
        floor + 1.0
    } else if (floor as i64) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    }
}

pub fn round_digits(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    round_ties_even(value * factor) / factor
}

pub fn ceiling_for(case_id: &str, profile: &str) -> Result<f64, String> {
    let (_, _, _, base) =
        case_spec(case_id).ok_or_else(|| format!("unknown case '{case_id}'"))?;
    let limit =
        profile_limit(profile).ok_or_else(|| format!("unknown profile '{profile}'"))?;
    let scaled = base as f64 * limit as f64 / REFERENCE_LIMIT_MB as f64;
    Ok(round_ties_even(scaled))
}

pub fn profile_rows(peak_rss_mb: f64) -> Vec<Value> {
    let mut rows = Vec::new();
    for name in profile_names() {
        let limit = profile_limit(name).unwrap_or(0);
        rows.push(json!({
            "name": name,
            "limit_mb": limit,
            "observed_peak_mb": Value::from(round_digits(peak_rss_mb, 2)),
            "fits_limit": peak_rss_mb <= limit as f64,
            "headroom_mb": Value::from(round_digits(limit as f64 - peak_rss_mb, 2)),
        }));
    }
    rows
}

fn is_number(value: &Value) -> bool {
    value.is_number()
}

fn number_f64(value: &Value) -> Option<f64> {
    if value.is_number() {
        value.as_f64()
    } else {
        None
    }
}

fn int_trunc(value: &Value) -> i64 {
    if let Some(integer) = value.as_i64() {
        integer
    } else if let Some(unsigned) = value.as_u64() {
        unsigned as i64
    } else if let Some(float) = value.as_f64() {
        float.trunc() as i64
    } else {
        0
    }
}

pub fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                integer.to_string()
            } else if let Some(unsigned) = number.as_u64() {
                unsigned.to_string()
            } else if let Some(float) = number.as_f64() {
                if float.fract() == 0.0 {
                    format!("{float:.1}")
                } else {
                    format!("{float}")
                }
            } else {
                number.to_string()
            }
        }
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
        other => py_str(other),
    }
}

fn list_repr(items: &[String]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", rendered.join(", "))
}

pub fn validate_observations(document: &Value) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let Some(root) = document.as_object() else {
        return vec!["observations must be an object with a 'cases' object".to_string()];
    };
    let Some(cases) = root.get("cases").and_then(Value::as_object) else {
        return vec!["observations must be an object with a 'cases' object".to_string()];
    };
    for (case_id, values) in cases {
        if case_spec(case_id).is_none() {
            problems.push(format!("observations: unknown case '{}'", case_id));
        }
        let Some(object) = values.as_object() else {
            problems.push(format!("observations: case '{case_id}' must be an object"));
            continue;
        };
        let forbidden: Vec<String> = object
            .keys()
            .filter(|key| FORBIDDEN_OBSERVATION_KEYS.contains(&key.as_str()))
            .cloned()
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        if !forbidden.is_empty() {
            problems.push(format!(
                "observations: case '{case_id}' has content/PII keys {}",
                list_repr(&forbidden)
            ));
        }
        let mut extra: Vec<String> = object
            .keys()
            .filter(|key| !OPTIONAL_CASE_FIELDS.contains(&key.as_str()))
            .cloned()
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        extra.sort();
        if !extra.is_empty() {
            problems.push(format!(
                "observations: case '{case_id}' has unknown keys {}",
                list_repr(&extra)
            ));
        }
        for field in OPTIONAL_CASE_FIELDS {
            if let Some(value) = object.get(field) {
                let invalid = !is_number(value)
                    || value.as_f64().map(|number| number < 0.0).unwrap_or(true);
                if invalid {
                    problems.push(format!(
                        "observations: {case_id}.{field} must be non-negative"
                    ));
                }
            }
        }
    }
    problems
}

fn numeric_eq_int(value: Option<&Value>, expected: i64) -> bool {
    match value {
        Some(Value::Number(number)) => {
            if number.as_i64() == Some(expected) {
                true
            } else {
                number
                    .as_f64()
                    .map(|float| float == expected as f64)
                    .unwrap_or(false)
            }
        }
        _ => false,
    }
}

pub fn validate_report(report: &Value) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let Some(root) = report.as_object() else {
        return vec!["report must be an object".to_string()];
    };
    if !numeric_eq_int(root.get("schema"), SCHEMA) {
        problems.push(format!("schema must be {SCHEMA}"));
    }
    if !numeric_eq_int(root.get("issue"), ISSUE) {
        problems.push(format!("issue must be {ISSUE}"));
    }
    let status = root.get("status").and_then(Value::as_str);
    if !matches!(status, Some("MEASURED") | Some("SKIP")) {
        problems.push("status must be MEASURED or SKIP".to_string());
    }
    let profile = root.get("profile").and_then(Value::as_str);
    if !profile.map(|name| profile_limit(name).is_some()).unwrap_or(false) {
        let names: Vec<String> = profile_names()
            .iter()
            .map(|name| format!("'{name}'"))
            .collect();
        problems.push(format!("profile must be one of ({})", names.join(", ")));
    }
    let mode = root.get("mode").and_then(Value::as_str);
    if !matches!(mode, Some("measure") | Some("soak")) {
        problems.push("mode must be measure or soak".to_string());
    }
    let Some(cases) = root.get("cases").and_then(Value::as_array) else {
        problems.push("cases must be a list".to_string());
        return problems;
    };
    if status == Some("SKIP") && !cases.is_empty() {
        problems.push("a SKIP report must not carry measured cases".to_string());
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for case in cases {
        let Some(object) = case.as_object() else {
            problems.push("every case must be an object".to_string());
            continue;
        };
        let case_id_value = object.get("id");
        let case_id_str = case_id_value.and_then(Value::as_str);
        let valid_id = case_id_str.map(|id| case_spec(id).is_some()).unwrap_or(false);
        if !valid_id {
            problems.push(format!(
                "unknown case id {}",
                py_repr(case_id_value.unwrap_or(&Value::Null))
            ));
        } else if let Some(id) = case_id_str {
            if seen.contains(id) {
                problems.push(format!("duplicate case id '{id}'"));
            } else {
                seen.insert(id.to_string());
            }
        }
        let case_id_display = py_str(case_id_value.unwrap_or(&Value::Null));
        for field in NUMERIC_CASE_FIELDS {
            if !object.get(field).map(is_number).unwrap_or(false) {
                problems.push(format!("{case_id_display}.{field} must be numeric"));
            }
        }
        for field in OPTIONAL_CASE_FIELDS {
            if let Some(value) = object.get(field) {
                if !value.is_null() && !is_number(value) {
                    problems.push(format!(
                        "{case_id_display}.{field} must be numeric or null"
                    ));
                }
            }
        }
        let bad_keys: Vec<String> = object
            .keys()
            .filter(|key| FORBIDDEN_OBSERVATION_KEYS.contains(&key.as_str()))
            .cloned()
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        if !bad_keys.is_empty() {
            problems.push(format!(
                "{case_id_display} has content/PII keys {}",
                list_repr(&bad_keys)
            ));
        }
        let mut unknown: Vec<String> = object
            .keys()
            .filter(|key| {
                key.as_str() != "id"
                    && !NUMERIC_CASE_FIELDS.contains(&key.as_str())
                    && !OPTIONAL_CASE_FIELDS.contains(&key.as_str())
            })
            .cloned()
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        unknown.sort();
        if !unknown.is_empty() {
            problems.push(format!(
                "{case_id_display} has unknown keys {}",
                list_repr(&unknown)
            ));
        }
    }
    problems
}

fn baseline_peaks(baseline: Option<&Value>) -> Option<BTreeMap<String, f64>> {
    let baseline = baseline?;
    let cases = baseline.get("cases").and_then(Value::as_object)?;
    let mut peaks = BTreeMap::new();
    for (case_id, value) in cases {
        if let Some(object) = value.as_object() {
            if let Some(peak) = object.get("peak_rss_mb").and_then(number_f64) {
                peaks.insert(case_id.clone(), peak);
                continue;
            }
        }
        if let Some(number) = number_f64(value) {
            peaks.insert(case_id.clone(), number);
        }
    }
    Some(peaks)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(true),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

pub fn evaluate(report: &Value, baseline: Option<&Value>) -> Value {
    let problems = validate_report(report);
    if !problems.is_empty() {
        let breaches: Vec<Value> = problems
            .iter()
            .map(|problem| json!({"case": "-", "detail": problem}))
            .collect();
        return json!({
            "verdict": "FAIL",
            "checked": 0,
            "cases": [],
            "breaches": breaches,
            "regression": "UNVERIFIED",
        });
    }
    if report.get("status").and_then(Value::as_str) == Some("SKIP") {
        let skip_reason = report.get("skip_reason").cloned().unwrap_or(json!(""));
        return json!({
            "verdict": "SKIP",
            "checked": 0,
            "cases": [],
            "breaches": [],
            "regression": "UNVERIFIED",
            "skip_reason": skip_reason,
        });
    }
    let baseline_peaks = baseline_peaks(baseline);
    let profile = report
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or("");
    let limit = profile_limit(profile).unwrap_or(0);
    let mode = report.get("mode").and_then(Value::as_str).unwrap_or("measure");
    let required_cycles = if mode == "soak" { SOAK_CYCLES } else { 1 };
    let mut breaches: Vec<Value> = Vec::new();
    let mut results: Vec<Value> = Vec::new();
    let cases = report
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for case in &cases {
        let case_id = case.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let ceiling = ceiling_for(&case_id, profile).unwrap_or(0.0);
        let mut local: Vec<String> = Vec::new();
        let peak = case.get("peak_rss_mb").and_then(number_f64).unwrap_or(0.0);
        if peak > ceiling {
            local.push(format!(
                "peak RSS {peak:.1} MB exceeds ceiling {ceiling:.0} MB"
            ));
        }
        if peak > limit as f64 {
            local.push(format!(
                "peak RSS {peak:.1} MB exceeds {profile} cgroup limit {limit} MB"
            ));
        }
        let cycles = int_trunc(case.get("cycles").unwrap_or(&Value::Null));
        if cycles < required_cycles {
            local.push(format!("only {cycles} cycles, need {required_cycles}"));
        }
        if mode == "soak" {
            let baseline_rss = case
                .get("baseline_rss_mb")
                .and_then(number_f64)
                .unwrap_or(0.0);
            let returned = case
                .get("return_rss_mb")
                .and_then(number_f64)
                .unwrap_or(0.0);
            if baseline_rss <= 0.0 {
                local.push("baseline_rss_mb must be positive".to_string());
            } else {
                let allowed = baseline_rss * (1.0 + SOAK_RETURN_TOLERANCE_PCT / 100.0);
                if returned > allowed {
                    local.push(format!(
                        "RSS returned to {returned:.1} MB, over {allowed:.1} MB ({}% of baseline)",
                        SOAK_RETURN_TOLERANCE_PCT
                    ));
                }
            }
            let growth = case
                .get("session_cache_growth_mb")
                .and_then(number_f64)
                .unwrap_or(0.0);
            if growth > MAX_SESSION_CACHE_GROWTH_MB {
                local.push(format!(
                    "session cache grew {growth:.1} MB, over {MAX_SESSION_CACHE_GROWTH_MB:.1} MB"
                ));
            }
        }
        let exit_code = int_trunc(case.get("exit_code").unwrap_or(&Value::Null));
        if exit_code != 0 {
            local.push(format!("workload exited with code {exit_code}"));
        }
        if let Some(error) = case.get("error") {
            if truthy(error) {
                local.push(format!("workload error: {}", py_str(error)));
            }
        }
        let events = int_trunc(case.get("events_with_content").unwrap_or(&Value::Null));
        if events != 0 {
            local.push("a structured event included document content".to_string());
        }
        let mut regression: Option<f64> = None;
        if let Some(peaks) = &baseline_peaks {
            if let Some(&base_peak) = peaks.get(&case_id) {
                if base_peak > 0.0 {
                    let percent = (peak - base_peak) / base_peak * 100.0;
                    if percent > REGRESSION_PCT {
                        local.push(format!(
                            "peak regressed {percent:.1}% over baseline (limit {REGRESSION_PCT:.0}%)"
                        ));
                    }
                    regression = Some(percent);
                }
            }
        }
        if !local.is_empty() {
            breaches.push(json!({"case": case_id, "detail": local.join("; ")}));
        }
        results.push(json!({
            "case": case_id,
            "peak_rss_mb": Value::from(round_digits(peak, 2)),
            "ceiling_mb": Value::from(ceiling),
            "regression_pct": match regression {
                Some(value) => Value::from(round_digits(value, 2)),
                None => Value::Null,
            },
            "met": local.is_empty(),
        }));
    }
    let verdict = if breaches.is_empty() { "PASS" } else { "FAIL" };
    let regression_status = if baseline_peaks.is_some() {
        "ENFORCED"
    } else {
        "UNVERIFIED"
    };
    json!({
        "verdict": verdict,
        "checked": results.len(),
        "cases": results,
        "breaches": breaches,
        "regression": regression_status,
    })
}

pub fn render(result: &Value) -> String {
    let verdict = result.get("verdict").and_then(Value::as_str).unwrap_or("");
    let checked = result.get("checked").and_then(Value::as_i64).unwrap_or(0);
    let breaches = result
        .get("breaches")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let regression = result
        .get("regression")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut lines = vec![format!(
        "Office load-stress gate: verdict={verdict} checked={checked} breaches={} regression={regression}",
        breaches.len()
    )];
    let cases = result
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for case in &cases {
        let met = case.get("met").and_then(Value::as_bool).unwrap_or(false);
        let status = if met { "PASS" } else { "FAIL" };
        let case_id = case.get("case").and_then(Value::as_str).unwrap_or("");
        let empty = Value::Null;
        let peak = case.get("peak_rss_mb").unwrap_or(&empty);
        let ceiling = case
            .get("ceiling_mb")
            .and_then(number_f64)
            .unwrap_or(0.0);
        let suffix = match case.get("regression_pct").and_then(number_f64) {
            Some(value) => format!(", regression {value:.1}%"),
            None => String::new(),
        };
        lines.push(format!(
            "  {status} {case_id}: peak {} MB (ceiling {ceiling:.0} MB{suffix})",
            py_str(peak)
        ));
    }
    for breach in &breaches {
        let case_id = breach.get("case").and_then(Value::as_str).unwrap_or("-");
        let detail = breach.get("detail").and_then(Value::as_str).unwrap_or("");
        lines.push(format!("  BREACH {case_id}: {detail}"));
    }
    if verdict == "SKIP" {
        let reason = result
            .get("skip_reason")
            .map(py_str)
            .unwrap_or_else(|| "runtime environment absent".to_string());
        lines.push(format!("  SKIP reason: {reason}"));
    }
    lines.join("\n")
}
