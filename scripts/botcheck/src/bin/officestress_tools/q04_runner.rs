//! Q04 hardware capture, workload invocation and sample ingestion.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;

use crate::runner::{self, detect_environment, Environment};

use super::config::{repo_root, specs_from_config};
use super::evaluate::evaluate_report;
use super::validate::{validate_hardware, validate_sample_input};
use super::{
    Args, WorkloadSpec, BASELINE_TASK, COLD_SAMPLES, ISSUE, SAMPLE_INPUT_FIELDS, SCHEMA, TASK,
    WARM_SAMPLES,
};

fn read_text(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub(super) fn detect_hardware() -> Value {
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

pub(super) fn write_json(report: &Value, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(report)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

pub(super) fn load_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let document: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    if !document.is_object() {
        return Err(format!("{}: expected a JSON object", path.display()));
    }
    Ok(document)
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

pub(super) fn run_measurements(config: &Value, args: &Args) -> Result<Value, String> {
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
