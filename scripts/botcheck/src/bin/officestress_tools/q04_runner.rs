//! Q04 hardware capture, workload invocation and sample ingestion.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::runner::{self, detect_environment, Environment};
use crate::zip::{sha256_file, Sha256};

use super::config::{repo_root, specs_from_config};
use super::evaluate::evaluate_report;
use super::validate::{validate_hardware, validate_sample_input};
use super::{
    Args, WorkloadSpec, BASELINE_TASK, CACHE_CONTROL_UNVERIFIED, CACHE_CONTROL_VERIFIED_COLD,
    COLD_SAMPLES, GENERATED_FIXTURE_MAX_BYTES, GENERATED_FIXTURE_MIN_BYTES, ISSUE,
    RUNNER_IDENTITY_SEMANTICS, SAMPLE_INPUT_FIELDS, SCHEMA, TASK, UNVERIFIED_METRICS,
    WARM_SAMPLES,
};

fn read_text(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn non_empty_env(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn sha256_text(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher.hexdigest()
}

fn detect_git_sha() -> String {
    if let Some(sha) = non_empty_env("Q04_GIT_SHA") {
        return sha;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root())
        .args(["rev-parse", "HEAD"])
        .output();
    match output {
        Ok(output) if output.status.success() => {
            let sha = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if sha.is_empty() { "unknown".to_string() } else { sha }
        }
        _ => "unknown".to_string(),
    }
}

fn detect_cgroup_memory_limit() -> Value {
    for path in [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ] {
        let Some(text) = read_text(path).map(|value| value.trim().to_string()) else {
            continue;
        };
        if text == "max" {
            return Value::Null;
        }
        if let Ok(bytes) = text.parse::<u64>() {
            return json!(bytes);
        }
    }
    Value::Null
}

fn detect_cgroup_memory_current() -> Option<u64> {
    for path in [
        "/sys/fs/cgroup/memory.current",
        "/sys/fs/cgroup/memory/memory.usage_in_bytes",
    ] {
        if let Some(bytes) = read_text(path)
            .and_then(|value| value.trim().parse::<u64>().ok())
        {
            return Some(bytes);
        }
    }
    None
}

fn provenance_report(args: &Args) -> Value {
    let cache_control_configured = args
        .cache_control_cmd
        .as_deref()
        .map(|command| !command.trim().is_empty())
        .unwrap_or(false);
    let release_profile = if args.release_profile.trim().is_empty() {
        "unspecified".to_string()
    } else {
        args.release_profile.trim().to_string()
    };
    json!({
        "git_sha": detect_git_sha(),
        "baseline_git_sha": Value::Null,
        "release_profile": release_profile,
        "cgroup_memory_limit_bytes": detect_cgroup_memory_limit(),
        "cgroup_memory_current_bytes": detect_cgroup_memory_current(),
        "runner_identity_semantics": RUNNER_IDENTITY_SEMANTICS,
        "cache_control_configured": cache_control_configured,
        "fixture_validation": {
            "actual_bytes_must_equal_declared": true,
            "generated_bounds_bytes": {
                "min": GENERATED_FIXTURE_MIN_BYTES,
                "max": GENERATED_FIXTURE_MAX_BYTES,
            },
        },
    })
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
    let (runner_id, runner_id_source) = if let Some(value) = non_empty_env("Q04_RUNNER_ID") {
        (Some(value), Some("Q04_RUNNER_ID"))
    } else if let Some(value) = non_empty_env("GITHUB_RUN_ID") {
        (Some(value), Some("GITHUB_RUN_ID"))
    } else if let Some(value) = non_empty_env("HOSTNAME") {
        (Some(value), Some("HOSTNAME"))
    } else {
        (None, None)
    };
    json!({
        "cpu_model": cpu_model,
        "logical_cpus": logical_cpus,
        "memory_bytes": memory_bytes,
        "os_kernel": os_kernel,
        "runner_id": runner_id,
        "runner_id_source": runner_id_source,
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

struct MaterializedFixture {
    path: String,
    actual_bytes: u64,
    sha256: String,
}

fn verify_fixture_size(spec: &WorkloadSpec, path: &Path) -> Result<u64, String> {
    let actual = fs::metadata(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len();
    if actual != spec.fixture_bytes {
        return Err(format!(
            "Q04 fixture {} at {} has {} bytes, declared {}",
            spec.id,
            path.display(),
            actual,
            spec.fixture_bytes
        ));
    }
    if spec.fixture.starts_with("officestress:")
        && !(GENERATED_FIXTURE_MIN_BYTES..=GENERATED_FIXTURE_MAX_BYTES).contains(&actual)
    {
        return Err(format!(
            "Q04 generated fixture {} has {} bytes, outside {}-{} bytes (5..100 MiB)",
            spec.id, actual, GENERATED_FIXTURE_MIN_BYTES, GENERATED_FIXTURE_MAX_BYTES
        ));
    }
    Ok(actual)
}

fn materialize_fixture(spec: &WorkloadSpec, out_dir: &Path) -> Result<MaterializedFixture, String> {
    let (path_string, actual_bytes) = if let Some(corpus_id) = spec.fixture.strip_prefix("officestress:") {
        let ids = [corpus_id.to_string()];
        let corpus = crate::measure::generate_corpus(&ids, &out_dir.join("corpus"))?;
        let path = corpus
            .get(corpus_id)
            .and_then(|item| item.get("path"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("generated corpus has no path for {corpus_id}"))?
            .to_string();
        let actual = verify_fixture_size(spec, Path::new(&path))?;
        (path, actual)
    } else {
        let path = repo_root().join(&spec.fixture);
        if !path.is_file() {
            return Err(format!("fixture not found: {}", path.display()));
        }
        let actual = verify_fixture_size(spec, &path)?;
        (path.to_string_lossy().into_owned(), actual)
    };
    let sha256 = sha256_file(Path::new(&path_string))?;
    Ok(MaterializedFixture {
        path: path_string,
        actual_bytes,
        sha256,
    })
}

fn run_cache_control(
    command: &str,
    spec: &WorkloadSpec,
    fixture_path: &str,
    iteration: i64,
) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(command)
        .env("Q04_FIXTURE_PATH", fixture_path)
        .env("Q04_CASE_ID", &spec.id)
        .env("Q04_APP", &spec.app)
        .env("Q04_MODE", "cold")
        .env("Q04_ITERATION", iteration.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn read_measured_sample(
    sample_path: &Path,
    observed: &Value,
    fixture: &MaterializedFixture,
    cache_state: &str,
    label: &str,
) -> Result<Value, String> {
    let document = load_json(sample_path)?;
    let problems = validate_sample_input(&document, label);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let peak_mb = observed
        .get("peak_rss_mb")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if !(peak_mb.is_finite() && peak_mb > 0.0) {
        return Err(format!("{label}: runner produced no positive peak RSS"));
    }
    let peak_rss_bytes = (peak_mb * 1024.0 * 1024.0).round() as u64;
    let rss_source = observed
        .get("rss_source")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{label}: runner produced no rss_source"))?;
    let baseline_rss_mb = observed
        .get("baseline_rss_mb")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| format!("{label}: runner produced no baseline_rss_mb"))?;
    let return_rss_mb = observed
        .get("return_rss_mb")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| format!("{label}: runner produced no return_rss_mb"))?;
    let fallback_used = document
        .get("fallback_used")
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{label}: sample is missing boolean fallback_used"))?;
    let mut sample = Map::new();
    for field in SAMPLE_INPUT_FIELDS {
        sample.insert(field.to_string(), document.get(field).cloned().unwrap_or(Value::Null));
    }
    sample.insert("peak_rss_bytes".to_string(), json!(peak_rss_bytes));
    sample.insert("rss_source".to_string(), json!(rss_source));
    sample.insert("baseline_rss_mb".to_string(), json!(baseline_rss_mb));
    sample.insert("return_rss_mb".to_string(), json!(return_rss_mb));
    sample.insert("fixture_actual_bytes".to_string(), json!(fixture.actual_bytes));
    sample.insert("fixture_sha256".to_string(), json!(fixture.sha256.clone()));
    sample.insert("fallback_used".to_string(), json!(fallback_used));
    sample.insert("cache_state".to_string(), json!(cache_state));
    Ok(Value::Object(sample))
}

fn environment_report(env: &Environment, args: &Args) -> Value {
    let cache_control_cmd = args
        .cache_control_cmd
        .as_deref()
        .filter(|command| !command.trim().is_empty());
    json!({
        "time_binary": env.time_binary.clone(),
        "rss_sources": ["proc:/proc/<pid>/status", "/usr/bin/time -v", "os.wait4(ru_maxrss)"],
        "workload_configured": env.workload_template.is_some(),
        "cache_control_configured": cache_control_cmd.is_some(),
        "cache_control_cmd_sha256": cache_control_cmd.map(sha256_text),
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
        let fixture = match materialize_fixture(spec, out_dir) {
            Ok(fixture) => fixture,
            Err(error) => return Ok(unverified_report(error.clone(), hardware, vec![error])),
        };
        let fixture_path = fixture.path.clone();
        let mut cold_samples: Vec<Value> = Vec::new();
        let mut warm_samples: Vec<Value> = Vec::new();
        for (mode, count) in [("cold", spec.cold_samples), ("warm", spec.warm_samples)] {
            let target = if mode == "cold" { &mut cold_samples } else { &mut warm_samples };
            for iteration in 1..=count {
                let cache_state = if mode == "cold" {
                    match args
                        .cache_control_cmd
                        .as_deref()
                        .filter(|command| !command.trim().is_empty())
                    {
                        Some(command)
                            if run_cache_control(command, spec, &fixture_path, iteration) =>
                        {
                            CACHE_CONTROL_VERIFIED_COLD
                        }
                        _ => CACHE_CONTROL_UNVERIFIED,
                    }
                } else {
                    CACHE_CONTROL_UNVERIFIED
                };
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
                    let stderr_tail = observed
                        .get("stderr_tail")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty());
                    let message = match stderr_tail {
                        Some(tail) => format!(
                            "{label}: workload exited with code {exit_code}; stderr tail: {tail}"
                        ),
                        None => format!("{label}: workload exited with code {exit_code}"),
                    };
                    errors.push(message.clone());
                    return Ok(unverified_report(message, hardware.clone(), errors));
                }
                let sample = match read_measured_sample(
                    &sample_path,
                    &observed,
                    &fixture,
                    cache_state,
                    &label,
                ) {
                    Ok(sample) => sample,
                    Err(error) => {
                        errors.push(format!("{label}: {error}"));
                        return Ok(unverified_report(error, hardware.clone(), errors));
                    }
                };
                target.push(sample);
            }
        }
        let fallback_used = cold_samples
            .iter()
            .chain(warm_samples.iter())
            .any(|sample| sample.get("fallback_used").and_then(Value::as_bool) == Some(true));
        cases.push(json!({
            "id": spec.id.clone(),
            "app": spec.app.clone(),
            "class": spec.class.clone(),
            "format": spec.format.clone(),
            "fixture": spec.fixture.clone(),
            "fixture_bytes": spec.fixture_bytes,
            "fixture_actual_bytes": fixture.actual_bytes,
            "fixture_sha256": fixture.sha256,
            "fallback_used": fallback_used,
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
        "environment": environment_report(&env, args),
        "provenance": provenance_report(args),
        "unverified_metrics": UNVERIFIED_METRICS,
        "sample_policy": {"cold_samples": COLD_SAMPLES, "warm_samples": WARM_SAMPLES, "aggregation": "per_sample_max"},
        "cases": cases,
    });
    let baseline = match args.baseline.as_ref() {
        Some(path) => Some(load_json(path)?),
        None => None,
    };
    if let Some(base) = baseline.as_ref() {
        if let Some(sha) = base
            .get("provenance")
            .and_then(|value| value.get("git_sha"))
            .and_then(Value::as_str)
        {
            if let Some(provenance) = report.get_mut("provenance").and_then(Value::as_object_mut) {
                provenance.insert("baseline_git_sha".to_string(), json!(sha));
            }
        }
    }
    let gate = evaluate_report(&report, config, baseline.as_ref());
    if let Some(object) = report.as_object_mut() {
        object.insert("gate".to_string(), gate);
    }
    Ok(report)
}
