//! Q04 budget evaluation, rendering and plan construction.

use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::config::{read_regression_aggregation, read_sample_policy, specs_from_config};
use super::validate::validate_report;
use super::{
    WorkloadSpec, BASELINE_TASK, CACHE_CONTROL_UNVERIFIED, CACHE_CONTROL_VERIFIED_COLD,
    COLD_SAMPLES, GENERATED_FIXTURE_MAX_BYTES, GENERATED_FIXTURE_MIN_BYTES, HARDWARE_FIELDS,
    ISSUE, METRIC_FIELDS, REGRESSION_PCT, RUNNER_IDENTITY_SEMANTICS, SAMPLE_INPUT_FIELDS,
    SCHEMA, TASK, UNVERIFIED_METRICS, WARM_SAMPLES,
};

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

fn median_metrics_for_case(case: &Value) -> BTreeMap<String, f64> {
    let mut values: BTreeMap<String, Vec<f64>> = BTreeMap::new();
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
                            values.entry(metric.to_string()).or_default().push(value);
                        }
                    }
                }
            }
        }
    }
    let mut medians = BTreeMap::new();
    for (metric, mut list) in values {
        if list.is_empty() {
            continue;
        }
        list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let middle = list.len() / 2;
        let median = if list.len() % 2 == 1 {
            list[middle]
        } else {
            (list[middle - 1] + list[middle]) / 2.0
        };
        medians.insert(metric, (median * 1_000_000.0).round() / 1_000_000.0);
    }
    medians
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
        "cache_state": CACHE_CONTROL_UNVERIFIED,
        "unverified_cold_cases": [],
        "fallback_cases": [],
        "unverified_metrics": UNVERIFIED_METRICS,
    });
    if let Some(object) = result.as_object_mut() {
        if let Some(reason) = reason {
            object.insert("reason".to_string(), Value::String(reason));
        }
    }
    result
}

fn case_cache_and_fallback(case: &Value) -> (String, bool) {
    let mut all_cold_verified = true;
    let mut saw_cold = false;
    let mut fallback_used = false;
    for mode in ["cold", "warm"] {
        if let Some(samples) = case
            .get(mode)
            .and_then(|stage| stage.get("samples"))
            .and_then(Value::as_array)
        {
            for sample in samples {
                if let Some(object) = sample.as_object() {
                    if object.get("fallback_used").and_then(Value::as_bool) == Some(true) {
                        fallback_used = true;
                    }
                    if mode == "cold" {
                        saw_cold = true;
                        if object.get("cache_state").and_then(Value::as_str)
                            != Some(CACHE_CONTROL_VERIFIED_COLD)
                        {
                            all_cold_verified = false;
                        }
                    }
                }
            }
        }
    }
    let state = if saw_cold && all_cold_verified {
        CACHE_CONTROL_VERIFIED_COLD
    } else {
        CACHE_CONTROL_UNVERIFIED
    };
    (state.to_string(), fallback_used)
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
    let regression_aggregation = match read_regression_aggregation(config) {
        Ok(aggregation) => aggregation,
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
    let baseline_medians: BTreeMap<String, BTreeMap<String, f64>> = if baseline_eligible {
        baseline
            .and_then(|base| base.get("cases").and_then(Value::as_array))
            .map(|cases| {
                cases
                    .iter()
                    .filter_map(|case| {
                        case.get("id")
                            .and_then(Value::as_str)
                            .map(|id| (id.to_string(), median_metrics_for_case(case)))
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
    let mut unverified_cold: Vec<String> = Vec::new();
    let mut fallback_cases: Vec<String> = Vec::new();
    for spec in &specs {
        let Some(case) = cases_by_id.get(&spec.id) else {
            continue;
        };
        let maxima = max_metrics_for_case(case);
        let medians = median_metrics_for_case(case);
        let mut local: Vec<String> = Vec::new();
        let (cache_state, fallback_used) = case_cache_and_fallback(case);
        if cache_state != CACHE_CONTROL_VERIFIED_COLD {
            unverified_cold.push(spec.id.clone());
        }
        if fallback_used {
            fallback_cases.push(spec.id.clone());
        }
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
            if let Some(base_metrics) = baseline_medians.get(&spec.id) {
                for metric in METRIC_FIELDS {
                    let before = base_metrics.get(metric).copied().unwrap_or(0.0);
                    let after = medians.get(metric).copied().unwrap_or(0.0);
                    if before > 0.0 {
                        let percent = (after - before) / before * 100.0;
                        if percent > REGRESSION_PCT {
                            local.push(format!(
                                "{metric} median regressed {percent:.1}% over baseline median (limit {REGRESSION_PCT:.0}%)"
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
            "comparison_metrics": medians,
            "budgets": spec.budgets.clone(),
            "met": met,
            "cache_state": cache_state,
            "fallback_used": fallback_used,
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
    let a02_reason = match comparison {
        "ENFORCED" => {
            "candidate compared with a measured baseline on matching hardware (10% regression limit)"
        }
        "UNVERIFIED_HARDWARE_MISMATCH" => {
            "baseline hardware fields or runner_id do not match the candidate"
        }
        "UNVERIFIED_BASELINE_INVALID" => {
            "supplied baseline is not a valid MEASURED Q04 report for this workload matrix"
        }
        _ => "no measured baseline report supplied; A02 records the timing protocol only",
    };
    let mut unverified_reasons: Vec<String> = Vec::new();
    if !unverified_cold.is_empty() {
        unverified_reasons.push(format!(
            "cold cache state is unverified for cases {}; gate does not ratify unproven cold",
            unverified_cold.join(", ")
        ));
    }
    if !fallback_cases.is_empty() {
        unverified_reasons.push(format!(
            "bounded synthetic fallback was used for cases {}; fallback does not prove full-payload parsing",
            fallback_cases.join(", ")
        ));
    }
    let verdict = if !breaches.is_empty() {
        "FAIL"
    } else if !unverified_reasons.is_empty() {
        "UNVERIFIED"
    } else {
        "PASS"
    };
    let cache_state = if unverified_cold.is_empty() {
        CACHE_CONTROL_VERIFIED_COLD
    } else {
        CACHE_CONTROL_UNVERIFIED
    };
    let reason = if unverified_reasons.is_empty() {
        Value::Null
    } else {
        Value::String(unverified_reasons.join("; "))
    };
    json!({
        "verdict": verdict,
        "checked": results.len(),
        "sample_counts": {"cold": COLD_SAMPLES, "warm": WARM_SAMPLES, "cases": specs.len()},
        "cases": results,
        "breaches": breaches,
        "comparison": comparison,
        "a02_comparison": comparison,
        "regression_aggregation": regression_aggregation,
        "a02_reason": a02_reason,
        "cache_state": cache_state,
        "unverified_cold_cases": unverified_cold,
        "fallback_cases": fallback_cases,
        "unverified_metrics": UNVERIFIED_METRICS,
        "metrics_status": {
            "measured": METRIC_FIELDS,
            "unverified": UNVERIFIED_METRICS,
        },
        "reason": reason,
    })
}

pub fn render(result: &Value) -> String {
    let verdict = result.get("verdict").and_then(Value::as_str).unwrap_or("UNVERIFIED");
    let checked = result.get("checked").and_then(Value::as_i64).unwrap_or(0);
    let comparison = result.get("comparison").and_then(Value::as_str).unwrap_or("UNVERIFIED");
    let a02_comparison = result
        .get("a02_comparison")
        .and_then(Value::as_str)
        .unwrap_or("UNVERIFIED");
    let cache_state = result
        .get("cache_state")
        .and_then(Value::as_str)
        .unwrap_or("unverified");
    let unverified_metrics = result
        .get("unverified_metrics")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    let breaches = result
        .get("breaches")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut lines = vec![format!(
        "Rust Office Q04 gate: verdict={verdict} checked={checked} breaches={} comparison={comparison} a02_comparison={a02_comparison} cache_state={cache_state} unverified_metrics={unverified_metrics}",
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
    }
    if let Some(reason) = result.get("a02_reason").and_then(Value::as_str) {
        lines.push(format!("  A02 comparison: {a02_comparison} ({reason})"));
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Repeatable plan (no measurements invented)
// ---------------------------------------------------------------------------

pub fn build_plan(config: &Value) -> Result<Value, String> {
    let specs = specs_from_config(config)?;
    let (cold, warm, aggregation) = read_sample_policy(config)?;
    let regression_aggregation = read_regression_aggregation(config)?;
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
            "regression_aggregation": regression_aggregation,
            "required_sample_counts": {"cold": COLD_SAMPLES, "warm": WARM_SAMPLES},
        },
        "hardware_fields": HARDWARE_FIELDS,
        "metrics": METRIC_FIELDS,
        "unverified_metrics": UNVERIFIED_METRICS,
        "unverified_metrics_reason": "bytes_read and peak_heap_bytes are not in the schema v2 measurement contract; they stay UNVERIFIED rather than PASS",
        "provenance_requirements": {
            "git_sha": "candidate repository HEAD at measurement time",
            "baseline_git_sha": "baseline repository HEAD when a baseline report is compared",
            "release_profile": "adapter build profile (release required for budget comparison)",
            "cgroup_memory_limit_bytes": "observed cgroup memory limit or null",
            "runner_identity_semantics": RUNNER_IDENTITY_SEMANTICS,
        },
        "cache_control": {
            "option": "--cache-control-cmd",
            "invoked_before": "every cold sample",
            "verified_state": CACHE_CONTROL_VERIFIED_COLD,
            "unverified_state": CACHE_CONTROL_UNVERIFIED,
            "gate_requires_verified_cold": true,
        },
        "fixture_validation": {
            "actual_bytes_must_equal_declared": true,
            "generated_bounds_bytes": {
                "min": GENERATED_FIXTURE_MIN_BYTES,
                "max": GENERATED_FIXTURE_MAX_BYTES,
            },
        },
        "workloads": workloads,
        "comparison_to_a02": {
            "status": "UNVERIFIED",
            "reason": "A02 records the timing protocol only; no measured A02 baseline exists yet",
        },
        "sample_file_contract": {
            "required_fields": SAMPLE_INPUT_FIELDS,
            "provenance_fields": ["fallback_used"],
            "peak_rss_bytes": "measured by the harness from the process (VmHWM/ru_maxrss/time -v)",
            "harness_fields": ["rss_source", "baseline_rss_mb", "return_rss_mb", "fixture_actual_bytes", "fixture_sha256", "cache_state"],
            "no_document_content": true,
        },
    }))
}

// ---------------------------------------------------------------------------
// Runner: hardware capture and process measurements
// ---------------------------------------------------------------------------
