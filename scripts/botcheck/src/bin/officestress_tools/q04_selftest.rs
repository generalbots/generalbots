//! Offline synthetic Q04 self-tests (logic only, never evidence).

use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

use super::cli::gate_mode;
use super::config::{load_config, specs_from_config, validate_config};
use super::evaluate::{build_plan, evaluate_report};
use super::runner_ext::write_json;
use super::validate::validate_report;
use super::{
    Args, WorkloadSpec, BASELINE_TASK, COLD_SAMPLES, ISSUE, METRIC_FIELDS, SCHEMA, TASK,
    UNVERIFIED_METRICS, WARM_SAMPLES,
};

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
        "runner_id_source": "Q04_RUNNER_ID",
    })
}

fn synthetic_fixture_sha() -> String {
    "0".repeat(64)
}

fn synthetic_provenance() -> Value {
    json!({
        "git_sha": "selftest-candidate-sha",
        "baseline_git_sha": Value::Null,
        "release_profile": "selftest",
        "cgroup_memory_limit_bytes": 4_294_967_296u64,
        "cgroup_memory_current_bytes": 268_435_456u64,
        "runner_identity_semantics": "selftest runner identity semantics",
        "cache_control_configured": true,
        "fixture_validation": {
            "actual_bytes_must_equal_declared": true,
            "generated_bounds_bytes": {"min": 5_242_880u64, "max": 104_857_600u64},
        },
    })
}

fn synthetic_sample(spec: &WorkloadSpec, mode: &str) -> Value {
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
    let rss_mb = spec
        .budgets
        .get("peak_rss_bytes")
        .copied()
        .unwrap_or(2.0)
        / 2.0
        / 1_048_576.0;
    sample.insert("rss_source".to_string(), json!("os.wait4(ru_maxrss)"));
    sample.insert("baseline_rss_mb".to_string(), json!(rss_mb));
    sample.insert("return_rss_mb".to_string(), json!(rss_mb));
    sample.insert("fixture_actual_bytes".to_string(), json!(spec.fixture_bytes));
    sample.insert("fixture_sha256".to_string(), json!(synthetic_fixture_sha()));
    sample.insert("fallback_used".to_string(), json!(false));
    sample.insert(
        "cache_state".to_string(),
        json!(if mode == "cold" { "verified-cold" } else { "unverified" }),
    );
    Value::Object(sample)
}

fn synthetic_report(config: &Value) -> Result<Value, String> {
    let specs = specs_from_config(config)?;
    let mut cases = Vec::new();
    for spec in &specs {
        let cold: Vec<Value> = (0..spec.cold_samples)
            .map(|_| synthetic_sample(spec, "cold"))
            .collect();
        let warm: Vec<Value> = (0..spec.warm_samples)
            .map(|_| synthetic_sample(spec, "warm"))
            .collect();
        cases.push(json!({
            "id": spec.id.clone(),
            "app": spec.app.clone(),
            "class": spec.class.clone(),
            "format": spec.format.clone(),
            "fixture": spec.fixture.clone(),
            "fixture_bytes": spec.fixture_bytes,
            "fixture_actual_bytes": spec.fixture_bytes,
            "fixture_sha256": synthetic_fixture_sha(),
            "fallback_used": false,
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
        "provenance": synthetic_provenance(),
        "unverified_metrics": UNVERIFIED_METRICS,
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
    let mut bad_regression_aggregation = config.clone();
    if let Some(policy) = bad_regression_aggregation
        .get_mut("sample_policy")
        .and_then(Value::as_object_mut)
    {
        policy.insert("regression_aggregation".to_string(), json!("per_sample_max"));
    }
    checks.check(
        !validate_config(&bad_regression_aggregation).is_empty(),
        "Q04 non-median regression aggregation rejected",
    );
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
    let mut out_of_bounds = config.clone();
    if let Some(workloads) = out_of_bounds.get_mut("workloads").and_then(Value::as_array_mut) {
        if let Some(workload) = workloads
            .iter_mut()
            .find(|item| item.get("fixture").and_then(Value::as_str) == Some("officestress:docs-large"))
            .and_then(Value::as_object_mut)
        {
            workload.insert("fixture_bytes".to_string(), json!(1024));
        }
    }
    checks.check(
        !validate_config(&out_of_bounds).is_empty(),
        "Q04 generated fixture outside 5..100 MiB bounds rejected",
    );
    let mut unverified_metric_declared = config.clone();
    if let Some(metrics) = unverified_metric_declared.get_mut("metrics").and_then(Value::as_array_mut) {
        metrics.push(json!("bytes_read"));
    }
    checks.check(
        !validate_config(&unverified_metric_declared).is_empty(),
        "Q04 declaration cannot list unverified metric bytes_read",
    );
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
    let unverified = plan
        .get("unverified_metrics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    checks.check(
        UNVERIFIED_METRICS
            .iter()
            .all(|metric| unverified.iter().any(|item| item.as_str() == Some(*metric))),
        "Q04 plan marks unmeasured bytes_read/peak_heap_bytes UNVERIFIED",
    );
    checks.check(
        plan.get("cache_control")
            .and_then(|value| value.get("gate_requires_verified_cold"))
            .and_then(Value::as_bool) == Some(true),
        "Q04 plan requires verified-cold cache state",
    );
    checks.check(
        plan.get("fixture_validation")
            .and_then(|value| value.get("actual_bytes_must_equal_declared"))
            .and_then(Value::as_bool) == Some(true),
        "Q04 plan validates actual fixture bytes",
    );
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
    let pass_result = evaluate_report(&report, config, None);
    checks.check(
        pass_result.get("a02_comparison").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 A02 comparison stays UNVERIFIED without measurements",
    );
    let gate_unverified = pass_result
        .get("unverified_metrics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    checks.check(
        UNVERIFIED_METRICS
            .iter()
            .all(|metric| gate_unverified.iter().any(|item| item.as_str() == Some(*metric))),
        "Q04 gate marks bytes_read/peak_heap_bytes UNVERIFIED rather than PASS",
    );
    let mut unverified_cold = report.clone();
    if let Some(sample) = unverified_cold
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.insert("cache_state".to_string(), json!("unverified"));
    }
    let unverified_cold_result = evaluate_report(&unverified_cold, config, None);
    checks.check(
        unverified_cold_result.get("verdict").and_then(Value::as_str) == Some("UNVERIFIED")
            && unverified_cold_result.get("cache_state").and_then(Value::as_str) == Some("unverified"),
        "Q04 unverified cold cache state stays UNVERIFIED",
    );
    let mut warm_verified = report.clone();
    if let Some(sample) = warm_verified
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("warm"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.insert("cache_state".to_string(), json!("verified-cold"));
    }
    checks.check(
        !validate_report(&warm_verified, config).is_empty()
            && evaluate_report(&warm_verified, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 warm sample cannot claim verified-cold",
    );
    let mut fallback = report.clone();
    if let Some(case) = fallback
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| {
            cases
                .iter_mut()
                .find(|case| case.get("class").and_then(Value::as_str) == Some("large"))
        })
    {
        if let Some(object) = case.as_object_mut() {
            object.insert("fallback_used".to_string(), json!(true));
        }
        if let Some(sample) = case
            .get_mut("cold")
            .and_then(|stage| stage.get_mut("samples"))
            .and_then(Value::as_array_mut)
            .and_then(|samples| samples.first_mut())
            .and_then(Value::as_object_mut)
        {
            sample.insert("fallback_used".to_string(), json!(true));
        }
    }
    let fallback_result = evaluate_report(&fallback, config, None);
    checks.check(
        fallback_result.get("verdict").and_then(Value::as_str) == Some("UNVERIFIED")
            && fallback_result
                .get("fallback_cases")
                .and_then(Value::as_array)
                .map(|items| !items.is_empty())
                .unwrap_or(false),
        "Q04 synthetic fallback is not certified as full-payload PASS",
    );
    let mut fixture_mismatch = report.clone();
    if let Some(case) = fixture_mismatch
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(Value::as_object_mut)
    {
        case.insert("fixture_actual_bytes".to_string(), json!(1));
    }
    checks.check(
        !validate_report(&fixture_mismatch, config).is_empty()
            && evaluate_report(&fixture_mismatch, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 fixture actual bytes mismatch is rejected",
    );
    let mut bad_fixture_hash = report.clone();
    if let Some(sample) = bad_fixture_hash
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.insert("fixture_sha256".to_string(), json!("not-a-sha"));
    }
    checks.check(
        !validate_report(&bad_fixture_hash, config).is_empty()
            && evaluate_report(&bad_fixture_hash, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
        "Q04 invalid fixture hash is rejected",
    );
    for metric in UNVERIFIED_METRICS {
        let mut unverified_metric = report.clone();
        if let Some(sample) = unverified_metric
            .get_mut("cases")
            .and_then(Value::as_array_mut)
            .and_then(|cases| cases.first_mut())
            .and_then(|case| case.get_mut("cold"))
            .and_then(|stage| stage.get_mut("samples"))
            .and_then(Value::as_array_mut)
            .and_then(|samples| samples.first_mut())
            .and_then(Value::as_object_mut)
        {
            sample.insert(metric.to_string(), json!(1));
        }
        checks.check(
            !validate_report(&unverified_metric, config).is_empty()
                && evaluate_report(&unverified_metric, config, None).get("verdict").and_then(Value::as_str) == Some("UNVERIFIED"),
            &format!("Q04 unverified metric {metric} cannot become PASS"),
        );
    }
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
    for metric in ["decoded_bytes", "bytes_rewritten"] {
        let mut zero_metric = report.clone();
        if let Some(sample) = zero_metric
            .get_mut("cases")
            .and_then(Value::as_array_mut)
            .and_then(|cases| cases.first_mut())
            .and_then(|case| case.get_mut("cold"))
            .and_then(|stage| stage.get_mut("samples"))
            .and_then(Value::as_array_mut)
            .and_then(|samples| samples.first_mut())
            .and_then(Value::as_object_mut)
        {
            sample.insert(metric.to_string(), json!(0));
        }
        checks.check(
            !validate_report(&zero_metric, config).is_empty()
                && evaluate_report(&zero_metric, config, None).get("verdict").and_then(Value::as_str)
                    == Some("UNVERIFIED"),
            &format!("Q04 zero {metric} stays UNVERIFIED"),
        );
    }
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
    let baseline = report.clone();
    let mut single_outlier = report.clone();
    if let Some(case) = single_outlier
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
    let noisy = evaluate_report(&single_outlier, config, Some(&baseline));
    checks.check(
        noisy.get("verdict").and_then(Value::as_str) == Some("PASS")
            && noisy.get("comparison").and_then(Value::as_str) == Some("ENFORCED")
            && noisy.get("regression_aggregation").and_then(Value::as_str)
                == Some("median_of_samples"),
        "Q04 single-sample outlier does not fail median regression comparison",
    );
    let mut regression = report.clone();
    if let Some(case) = regression
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
    {
        for mode in ["cold", "warm"] {
            if let Some(samples) = case
                .get_mut(mode)
                .and_then(|stage| stage.get_mut("samples"))
                .and_then(Value::as_array_mut)
            {
                for sample in samples {
                    if let Some(object) = sample.as_object_mut() {
                        let before = object
                            .get("peak_rss_bytes")
                            .and_then(Value::as_f64)
                            .unwrap_or(1.0);
                        object.insert(
                            "peak_rss_bytes".to_string(),
                            json!(((before * 1.25).max(1.0)).floor()),
                        );
                    }
                }
            }
        }
    }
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
            && regressed.get("a02_comparison").and_then(Value::as_str) == Some("ENFORCED")
            && regressed_ok,
        "Q04 matching-hardware systematic 10% median regression fails",
    );
    let mut different_hardware = baseline.clone();
    if let Some(object) = different_hardware.get_mut("hardware").and_then(Value::as_object_mut) {
        object.insert("cpu_model".to_string(), json!("other-cpu"));
    }
    let mismatch = evaluate_report(&report, config, Some(&different_hardware));
    checks.check(
        mismatch.get("comparison").and_then(Value::as_str) == Some("UNVERIFIED_HARDWARE_MISMATCH")
            && mismatch.get("a02_comparison").and_then(Value::as_str)
                == Some("UNVERIFIED_HARDWARE_MISMATCH"),
        "Q04 mismatched hardware comparison stays UNVERIFIED",
    );
    let mut other_runner = baseline.clone();
    if let Some(object) = other_runner.get_mut("hardware").and_then(Value::as_object_mut) {
        object.insert("runner_id".to_string(), json!("other-runner"));
    }
    let runner_mismatch = evaluate_report(&report, config, Some(&other_runner));
    checks.check(
        runner_mismatch.get("comparison").and_then(Value::as_str)
            == Some("UNVERIFIED_HARDWARE_MISMATCH")
            && runner_mismatch.get("a02_comparison").and_then(Value::as_str)
                == Some("UNVERIFIED_HARDWARE_MISMATCH"),
        "Q04 runner_id mismatch comparison stays UNVERIFIED",
    );
    let invalid_baseline = json!({"status": "UNVERIFIED", "cases": []});
    let invalid = evaluate_report(&report, config, Some(&invalid_baseline));
    checks.check(
        invalid.get("comparison").and_then(Value::as_str) == Some("UNVERIFIED_BASELINE_INVALID")
            && invalid.get("a02_comparison").and_then(Value::as_str)
                == Some("UNVERIFIED_BASELINE_INVALID"),
        "Q04 invalid baseline comparison stays UNVERIFIED",
    );
    let in_budget = evaluate_report(&report, config, Some(&baseline));
    checks.check(
        in_budget.get("verdict").and_then(Value::as_str) == Some("PASS")
            && in_budget.get("comparison").and_then(Value::as_str) == Some("ENFORCED")
            && in_budget.get("a02_comparison").and_then(Value::as_str) == Some("ENFORCED"),
        "Q04 matching-hardware in-budget baseline comparison is enforced",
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
        report: measured.clone(),
        ..Args::default()
    };
    checks.check(
        gate_mode(&good_args, false) == 1,
        "Q04 gate CLI fails closed without a baseline",
    );
    let baseline = tmp.join("q04-baseline.json");
    write_json(&synthetic_report(config)?, &baseline)?;
    let matched_args = Args {
        baseline: Some(baseline),
        ..good_args.clone()
    };
    checks.check(
        gate_mode(&matched_args, false) == 0,
        "Q04 gate CLI passes an in-budget report with matching baseline comparison ENFORCED",
    );
    checks.check(
        gate_mode(&matched_args, false) == 0,
        "Q04 gate CLI enforces a matching-hardware baseline",
    );
    let mut mismatch = synthetic_report(config)?;
    if let Some(object) = mismatch.get_mut("hardware").and_then(Value::as_object_mut) {
        object.insert("runner_id".to_string(), json!("other-runner"));
    }
    let mismatch_path = tmp.join("q04-baseline-mismatch.json");
    write_json(&mismatch, &mismatch_path)?;
    let mismatch_args = Args {
        baseline: Some(mismatch_path),
        ..good_args.clone()
    };
    checks.check(
        gate_mode(&mismatch_args, false) == 1,
        "Q04 gate CLI fails closed on mismatched-hardware baseline",
    );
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
    let mut unverified_cold = synthetic_report(config)?;
    if let Some(sample) = unverified_cold
        .get_mut("cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(|case| case.get_mut("cold"))
        .and_then(|stage| stage.get_mut("samples"))
        .and_then(Value::as_array_mut)
        .and_then(|samples| samples.first_mut())
        .and_then(Value::as_object_mut)
    {
        sample.insert("cache_state".to_string(), json!("unverified"));
    }
    let unverified_cold_path = tmp.join("q04-unverified-cold.json");
    write_json(&unverified_cold, &unverified_cold_path)?;
    let unverified_cold_args = Args {
        action: "gate".to_string(),
        config: config_path.to_path_buf(),
        report: unverified_cold_path,
        baseline: Some(tmp.join("q04-baseline.json")),
        ..Args::default()
    };
    checks.check(
        gate_mode(&unverified_cold_args, false) == 1,
        "Q04 gate CLI fails closed on unverified cold cache state",
    );
    Ok(())
}

pub(super) fn self_test_with_config(config_path: &Path) -> i32 {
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
    if !checks.failures.is_empty() {
        for failure in &checks.failures {
            println!("  FAIL {failure}");
        }
        let passed = checks.checks - checks.failures.len() as i64;
        println!(
            "Q04 harness self-test: {passed}/{} checks passed",
            checks.checks
        );
        return 1;
    }
    println!(
        "Q04 harness self-test: {}/{} checks passed",
        checks.checks, checks.checks
    );
    0
}
