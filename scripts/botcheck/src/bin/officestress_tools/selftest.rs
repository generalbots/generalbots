//! Offline self-tests for the #2531 load-stress harness.

use crate::generator::generate;
use crate::matrix::resolve_simple;
use crate::measure::{gate_mode, parse_args, run_mode};
use crate::profiles::{
    self, evaluate, profile_rows, validate_observations, validate_report, CASE_SPECS, ISSUE,
    PROFILES, REFERENCE_PROFILE, SCHEMA, SOAK_CYCLES,
};
use crate::runner::{detect_environment, format_command, parse_time_stderr, read_proc_rss};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct State {
    checks: i64,
    failures: Vec<String>,
}

impl State {
    fn new() -> Self {
        Self {
            checks: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, condition: bool, label: &str) {
        self.checks += 1;
        if !condition {
            self.failures.push(label.to_string());
        }
    }
}

fn good_report(mode: &str, profile: &str) -> Value {
    let mut cases = Vec::new();
    for (case_id, _, _, _) in CASE_SPECS {
        cases.push(json!({
            "id": case_id,
            "baseline_rss_mb": 300.0,
            "peak_rss_mb": 320.0,
            "return_rss_mb": 310.0,
            "exit_code": 0,
            "cycles": if mode == "soak" { SOAK_CYCLES } else { 1 },
            "session_cache_growth_mb": 1.0,
            "events_with_content": 0,
            "browser_heap_mb": 120.0,
            "wire_bytes": 1024,
        }));
    }
    json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "status": "MEASURED",
        "mode": mode,
        "profile": profile,
        "cases": cases,
    })
}

fn set_case_field(report: &mut Value, index: usize, field: &str, value: Value) {
    if let Some(cases) = report.get_mut("cases").and_then(Value::as_array_mut) {
        if let Some(case) = cases.get_mut(index).and_then(Value::as_object_mut) {
            case.insert(field.to_string(), value);
        }
    }
}

fn remove_case_field(report: &mut Value, index: usize, field: &str) {
    if let Some(cases) = report.get_mut("cases").and_then(Value::as_array_mut) {
        if let Some(case) = cases.get_mut(index).and_then(Value::as_object_mut) {
            case.remove(field);
        }
    }
}

fn test_profiles(state: &mut State) {
    state.check(PROFILES.len() == 3, "three memory profiles declared");
    let limits: Vec<i64> = PROFILES.iter().map(|(_, limit)| *limit).collect();
    state.check(
        limits.contains(&2048) && limits.contains(&4096) && limits.contains(&8192),
        "profile limits are 2/4/8 GB",
    );
    state.check(
        profiles::profile_limit(REFERENCE_PROFILE).is_some(),
        "reference profile exists",
    );
    state.check(
        profiles::ceiling_for("docs-large", "laptop-4gb") == Ok(900.0),
        "4 GB docs ceiling",
    );
    state.check(
        profiles::ceiling_for("docs-large", "laptop-2gb") == Ok(450.0),
        "2 GB ceiling scales down",
    );
    state.check(
        profiles::ceiling_for("docs-large", "laptop-8gb") == Ok(1800.0),
        "8 GB ceiling scales up",
    );
    let rows = profile_rows(3000.0);
    let names: Vec<&str> = rows
        .iter()
        .filter_map(|row| row.get("name").and_then(Value::as_str))
        .collect();
    state.check(names == profiles::profile_names(), "profile rows ordered");
    let fits: Vec<bool> = rows
        .iter()
        .filter_map(|row| row.get("fits_limit").and_then(Value::as_bool))
        .collect();
    state.check(
        fits.len() == 3 && !fits[0] && fits[1] && fits[2],
        "peak evaluated against every profile",
    );
    state.check(
        profiles::ceiling_for("nope", "laptop-4gb").is_err(),
        "unknown case rejected",
    );
    state.check(
        profiles::ceiling_for("docs-large", "nope").is_err(),
        "unknown profile rejected",
    );
}

fn test_schema_and_gate(state: &mut State) {
    let report = good_report("measure", "laptop-4gb");
    state.check(validate_report(&report).is_empty(), "synthetic report is valid");
    state.check(
        evaluate(&report, None).get("verdict").and_then(Value::as_str) == Some("PASS"),
        "in-budget report passes",
    );
    state.check(
        evaluate(&report, None).get("regression").and_then(Value::as_str) == Some("UNVERIFIED"),
        "no baseline leaves regression UNVERIFIED",
    );
    let skip = json!({
        "schema": SCHEMA, "issue": ISSUE, "status": "SKIP",
        "mode": "measure", "profile": "laptop-4gb", "cases": [],
        "skip_reason": "no workload command",
    });
    state.check(validate_report(&skip).is_empty(), "SKIP report is valid");
    let skip_result = evaluate(&skip, None);
    state.check(
        skip_result.get("verdict").and_then(Value::as_str) == Some("SKIP")
            && skip_result
                .get("breaches")
                .and_then(Value::as_array)
                .map(|items| items.is_empty())
                .unwrap_or(false),
        "SKIP never becomes PASS",
    );
    let mut over = report.clone();
    set_case_field(&mut over, 0, "peak_rss_mb", json!(901.0));
    let over_result = evaluate(&over, None);
    state.check(
        over_result.get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "over-ceiling fails",
    );
    let breach_detail = over_result
        .get("breaches")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("detail"))
        .and_then(Value::as_str)
        .unwrap_or("");
    state.check(
        breach_detail.contains("exceeds ceiling"),
        "ceiling breach is explained",
    );
    let mut cgroup = report.clone();
    if let Some(object) = cgroup.as_object_mut() {
        object.insert("profile".to_string(), json!("laptop-2gb"));
    }
    set_case_field(&mut cgroup, 0, "peak_rss_mb", json!(2100.0));
    let cgroup_result = evaluate(&cgroup, None);
    let cgroup_reported = cgroup_result
        .get("breaches")
        .and_then(Value::as_array)
        .map(|items| {
            items.iter().any(|item| {
                item.get("detail")
                    .and_then(Value::as_str)
                    .map(|detail| detail.contains("cgroup limit"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    state.check(cgroup_reported, "cgroup-limit breach is reported");
    let mut regressed = report.clone();
    set_case_field(&mut regressed, 0, "peak_rss_mb", json!(400.0));
    let baseline = json!({"cases": {"docs-large": {"peak_rss_mb": 300.0}}});
    let reg = evaluate(&regressed, Some(&baseline));
    let regression_breach = reg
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
    state.check(
        reg.get("verdict").and_then(Value::as_str) == Some("FAIL") && regression_breach,
        "10% regression fails",
    );
    let mut short = good_report("soak", "laptop-4gb");
    set_case_field(&mut short, 0, "cycles", json!(3));
    state.check(
        evaluate(&short, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "short soak fails",
    );
    let mut leaky = good_report("soak", "laptop-4gb");
    set_case_field(&mut leaky, 0, "session_cache_growth_mb", json!(99.0));
    state.check(
        evaluate(&leaky, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "session cache growth fails",
    );
    let mut drifted = good_report("soak", "laptop-4gb");
    set_case_field(&mut drifted, 0, "return_rss_mb", json!(1000.0));
    state.check(
        evaluate(&drifted, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "RSS not returning to baseline fails",
    );
    let mut content = report.clone();
    set_case_field(&mut content, 0, "events_with_content", json!(1));
    state.check(
        evaluate(&content, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "content in events fails",
    );
    let mut bad_exit = report.clone();
    set_case_field(&mut bad_exit, 0, "exit_code", json!(500));
    state.check(
        evaluate(&bad_exit, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "nonzero workload exit fails",
    );
    let mut errored = report.clone();
    set_case_field(&mut errored, 0, "error", json!("binary missing"));
    state.check(
        evaluate(&errored, None).get("verdict").and_then(Value::as_str) == Some("FAIL"),
        "workload error fails",
    );
    let mut broken = report.clone();
    remove_case_field(&mut broken, 1, "cycles");
    state.check(
        !validate_report(&broken).is_empty(),
        "missing numeric field invalidates report",
    );
    let mut skip_cases = skip.clone();
    if let Some(object) = skip_cases.as_object_mut() {
        if let Some(cases) = report.get("cases") {
            object.insert("cases".to_string(), cases.clone());
        }
    }
    state.check(
        !validate_report(&skip_cases).is_empty(),
        "SKIP report with cases is invalid",
    );
}

fn test_observations(state: &mut State) {
    state.check(
        validate_observations(&json!({"cases": {"docs-large": {"browser_heap_mb": 1.5, "wire_bytes": 2}}}))
            .is_empty(),
        "valid observations accepted",
    );
    state.check(
        !validate_observations(&json!({"cases": {"docs-large": {"content": "secret"}}})).is_empty(),
        "document content in observations rejected",
    );
    state.check(
        !validate_observations(&json!({"cases": {"unknown": {"wire_bytes": 2}}})).is_empty(),
        "unknown case in observations rejected",
    );
    state.check(
        !validate_observations(&json!({"cases": {"docs-large": {"wire_bytes": -1}}})).is_empty(),
        "negative wire bytes rejected",
    );
}

fn test_runner(state: &mut State) {
    let text = "Command being timed: x\n\tMaximum resident set size (kbytes): 204800\n";
    state.check(parse_time_stderr(text) == Some(200.0), "time -v peak parsed");
    state.check(parse_time_stderr("no peak here").is_none(), "missing time peak is None");
    let env = detect_environment(None, None);
    state.check(
        !env.available() && env.reason().contains("--workload-cmd"),
        "absent runtime yields SKIP reason",
    );
    state.check(
        detect_environment(Some("true {file}".to_string()), None).available(),
        "workload command enables runtime",
    );
    state.check(
        !detect_environment(Some("true".to_string()), Some(999999)).available(),
        "unreadable server PID disables runtime",
    );
    let mut fields: BTreeMap<String, Value> = BTreeMap::new();
    fields.insert("file".to_string(), json!("/tmp/a.xlsx"));
    fields.insert("id".to_string(), json!("sheets-large"));
    fields.insert("mode".to_string(), json!("measure"));
    let formatted = format_command("tool --in {file} --case {id} --mode {mode}", &fields);
    let expected = vec![
        "tool".to_string(),
        "--in".to_string(),
        "/tmp/a.xlsx".to_string(),
        "--case".to_string(),
        "sheets-large".to_string(),
        "--mode".to_string(),
        "measure".to_string(),
    ];
    state.check(
        match formatted {
            Ok(command) => command == expected,
            Err(_) => false,
        },
        "workload template formats with fields",
    );
    state.check(
        format_command("", &BTreeMap::new()).is_err(),
        "empty workload template rejected",
    );
    let proc = read_proc_rss(std::process::id() as i64);
    state.check(
        match proc {
            None => true,
            Some((rss, peak)) => rss > 0.0 && peak > 0.0,
        },
        "proc RSS reader is sane",
    );
}

fn temp_dir() -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!(
        "officestress-selftest-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

fn test_cli_skip_and_generator(state: &mut State, tmp: &Path) -> Result<(), String> {
    let report_path = tmp.join("skip-report.json");
    let report_arg = report_path.to_string_lossy().into_owned();
    let args = parse_args(&["--run".to_string(), "--report".to_string(), report_arg.clone()])?;
    let skip_code = run_mode(&args, false);
    state.check(skip_code == 0, "SKIP run exits 0 without --require-runtime");
    let stored_text =
        fs::read_to_string(&report_path).map_err(|error| format!("{}: {error}", report_path.display()))?;
    let stored: Value =
        serde_json::from_str(&stored_text).map_err(|error| format!("invalid JSON: {error}"))?;
    state.check(
        stored.get("status").and_then(Value::as_str) == Some("SKIP")
            && stored
                .get("gate")
                .and_then(|gate| gate.get("verdict"))
                .and_then(Value::as_str)
                == Some("SKIP"),
        "stored SKIP report is explicit",
    );
    state.check(
        stored
            .get("cases")
            .and_then(Value::as_array)
            .map(|items| items.is_empty())
            .unwrap_or(false)
            && stored.get("skip_reason").is_some(),
        "SKIP carries no fabricated cases",
    );
    let strict = parse_args(&[
        "--run".to_string(),
        "--report".to_string(),
        report_arg,
        "--require-runtime".to_string(),
    ])?;
    let strict_code = run_mode(&strict, false);
    state.check(
        strict_code == 2,
        "--require-runtime turns SKIP into exit 2",
    );
    let config = resolve_simple("xlsx", 5, 2531, None, Some(64))?;
    let entry = generate(&config, &tmp.join("corpus"))?;
    state.check(
        entry.get("size_bytes").and_then(Value::as_i64) == Some(config.target_bytes),
        "generator honours target size",
    );
    state.check(
        entry
            .get("sha256")
            .and_then(Value::as_str)
            .map(|digest| digest.len() == 64)
            .unwrap_or(false),
        "generator emits a SHA-256",
    );
    let measured = tmp.join("measured.json");
    let measured_text = serde_json::to_string(&good_report("measure", "laptop-4gb"))
        .map_err(|error| format!("{error}"))?;
    fs::write(&measured, measured_text).map_err(|error| format!("{}: {error}", measured.display()))?;
    let gate_args = parse_args(&[
        "--gate".to_string(),
        "--report".to_string(),
        measured.to_string_lossy().into_owned(),
    ])?;
    let pass_code = gate_mode(&gate_args, false);
    state.check(pass_code == 0, "gate CLI passes an in-budget report");
    let breach = tmp.join("breach.json");
    let mut over = good_report("measure", "laptop-4gb");
    set_case_field(&mut over, 0, "peak_rss_mb", json!(2000.0));
    let breach_text = serde_json::to_string(&over).map_err(|error| format!("{error}"))?;
    fs::write(&breach, breach_text).map_err(|error| format!("{}: {error}", breach.display()))?;
    let breach_args = parse_args(&[
        "--gate".to_string(),
        "--report".to_string(),
        breach.to_string_lossy().into_owned(),
    ])?;
    let fail_code = gate_mode(&breach_args, false);
    state.check(fail_code == 1, "gate CLI fails closed on a breach");
    Ok(())
}

pub fn run() -> i32 {
    let mut state = State::new();
    let result = (|| -> Result<(), String> {
        let tmp = temp_dir()?;
        test_profiles(&mut state);
        test_schema_and_gate(&mut state);
        test_observations(&mut state);
        test_runner(&mut state);
        test_cli_skip_and_generator(&mut state, &tmp)?;
        let _ = fs::remove_dir_all(&tmp);
        Ok(())
    })();
    if let Err(error) = result {
        println!("self-test: unexpected error: {error}");
        return 1;
    }
    println!(
        "officestress harness self-test: {}/{} checks passed",
        state.checks, state.checks
    );
    if !state.failures.is_empty() {
        for failure in &state.failures {
            println!("  FAIL {failure}");
        }
        return 1;
    }
    0
}
