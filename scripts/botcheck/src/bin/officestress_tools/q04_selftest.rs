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
    WARM_SAMPLES,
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
    checks.check(gate_mode(&good_args, false) == 0, "Q04 gate CLI passes an in-budget report");
    let baseline = tmp.join("q04-baseline.json");
    write_json(&synthetic_report(config)?, &baseline)?;
    let matched_args = Args {
        baseline: Some(baseline),
        ..good_args.clone()
    };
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
