//! Office large-file load-stress measurement harness (#2531).

use crate::generator::generate;
use crate::matrix::{resolve_simple, DEFAULT_SEED};
use crate::profiles::{
    self, evaluate, profile_rows, py_str, render, validate_observations, CASE_SPECS, ISSUE,
    MAX_SOAK_CYCLES, REFERENCE_LIMIT_MB, SCHEMA, SOAK_CYCLES,
};
use crate::runner::{self, detect_environment, run_once, run_soak, Environment};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const DEFAULT_OUT: &str = "/tmp/opencode/officestress-measure";
pub const DEFAULT_REPORT: &str = "/tmp/opencode/officestress-measure/report.json";

#[derive(Debug, Clone)]
pub struct Args {
    pub run: bool,
    pub gate: bool,
    pub self_test: bool,
    pub report: String,
    pub out: String,
    pub case: Vec<String>,
    pub profile: String,
    pub mode: String,
    pub soak: bool,
    pub cycles: i64,
    pub timeout: i64,
    pub workload_cmd: Option<String>,
    pub server_pid: Option<i64>,
    pub no_time: bool,
    pub observations: Option<String>,
    pub baseline: Option<String>,
    pub require_runtime: bool,
    pub json: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            run: false,
            gate: false,
            self_test: false,
            report: DEFAULT_REPORT.to_string(),
            out: DEFAULT_OUT.to_string(),
            case: Vec::new(),
            profile: profiles::REFERENCE_PROFILE.to_string(),
            mode: "measure".to_string(),
            soak: false,
            cycles: SOAK_CYCLES,
            timeout: runner::DEFAULT_TIMEOUT_S,
            workload_cmd: None,
            server_pid: None,
            no_time: false,
            observations: None,
            baseline: None,
            require_runtime: false,
            json: false,
        }
    }
}

fn parse_i64_option(name: &str, value: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| format!("argument {name}: invalid int value: '{value}'"))
}

fn take_arg(
    argv: &[String],
    index: &mut usize,
    inline: Option<&str>,
    error: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    argv.get(*index)
        .cloned()
        .ok_or_else(|| error.to_string())
}

pub fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];
        let (name, inline) = match arg.split_once('=') {
            Some((left, right)) if left.starts_with("--") => {
                (left.to_string(), Some(right.to_string()))
            }
            _ => (arg.clone(), None),
        };
        let inline_ref = inline.as_deref();
        match name.as_str() {
            "--run" => args.run = true,
            "--gate" => args.gate = true,
            "--self-test" => args.self_test = true,
            "--report" => {
                args.report = take_arg(argv, &mut index, inline_ref, "argument --report: expected one argument")?
            }
            "--out" => {
                args.out = take_arg(argv, &mut index, inline_ref, "argument --out: expected one argument")?
            }
            "--case" => {
                let value = take_arg(argv, &mut index, inline_ref, "argument --case: expected one argument")?;
                if profiles::case_spec(&value).is_none() {
                    return Err(format!(
                        "argument --case: invalid choice: '{value}' (choose from 'docs-large', 'sheets-large', 'slides-large')"
                    ));
                }
                args.case.push(value);
            }
            "--profile" => {
                let value =
                    take_arg(argv, &mut index, inline_ref, "argument --profile: expected one argument")?;
                if profiles::profile_limit(&value).is_none() {
                    return Err(format!(
                        "argument --profile: invalid choice: '{value}' (choose from 'laptop-2gb', 'laptop-4gb', 'laptop-8gb')"
                    ));
                }
                args.profile = value;
            }
            "--mode" => {
                let value =
                    take_arg(argv, &mut index, inline_ref, "argument --mode: expected one argument")?;
                if !matches!(value.as_str(), "measure" | "soak") {
                    return Err(format!(
                        "argument --mode: invalid choice: '{value}' (choose from 'measure', 'soak')"
                    ));
                }
                args.mode = value;
            }
            "--soak" => args.soak = true,
            "--cycles" => {
                let value =
                    take_arg(argv, &mut index, inline_ref, "argument --cycles: expected one argument")?;
                args.cycles = parse_i64_option("--cycles", &value)?;
            }
            "--timeout" => {
                let value =
                    take_arg(argv, &mut index, inline_ref, "argument --timeout: expected one argument")?;
                args.timeout = parse_i64_option("--timeout", &value)?;
            }
            "--workload-cmd" => {
                args.workload_cmd = Some(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --workload-cmd: expected one argument",
                )?)
            }
            "--server-pid" => {
                let value = take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --server-pid: expected one argument",
                )?;
                args.server_pid = Some(parse_i64_option("--server-pid", &value)?);
            }
            "--no-time" => args.no_time = true,
            "--observations" => {
                args.observations = Some(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --observations: expected one argument",
                )?)
            }
            "--baseline" => {
                args.baseline = Some(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --baseline: expected one argument",
                )?)
            }
            "--require-runtime" => args.require_runtime = true,
            "--json" => args.json = true,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    let action_count = [args.run, args.gate, args.self_test]
        .iter()
        .filter(|flag| **flag)
        .count();
    if action_count == 0 {
        return Err("one of the arguments --run --gate --self-test is required".to_string());
    }
    if action_count > 1 {
        return Err("argument --run/--gate/--self-test: not allowed with each other".to_string());
    }
    Ok(args)
}

fn load_json(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let document: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{path}: invalid JSON: {error}"))?;
    if !document.is_object() {
        return Err(format!("{path}: expected a JSON object"));
    }
    Ok(document)
}

fn load_optional(path: Option<&str>) -> Result<Option<Value>, String> {
    match path {
        Some(value) if !value.is_empty() => Ok(Some(load_json(value)?)),
        _ => Ok(None),
    }
}

fn load_observations(path: Option<&str>) -> Result<Map<String, Value>, String> {
    let Some(value) = path.filter(|text| !text.is_empty()) else {
        return Ok(Map::new());
    };
    let document = load_json(value)?;
    let problems = validate_observations(&document);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    document
        .get("cases")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| "observations must be an object with a 'cases' object".to_string())
}

pub fn generate_corpus(
    case_ids: &[String],
    out_dir: &Path,
) -> Result<BTreeMap<String, Value>, String> {
    fs::create_dir_all(out_dir).map_err(|error| format!("{}: {error}", out_dir.display()))?;
    let mut corpus = BTreeMap::new();
    for case_id in case_ids {
        let (kind, size_mb, _) = profiles::case_spec(case_id)
            .ok_or_else(|| format!("unknown case '{case_id}'"))?;
        let config = resolve_simple(kind, size_mb, DEFAULT_SEED, None, None)?;
        let entry = generate(&config, out_dir)?;
        let file = entry.get("file").and_then(Value::as_str).unwrap_or("");
        let path = out_dir.join(file).to_string_lossy().into_owned();
        corpus.insert(
            case_id.clone(),
            json!({"entry": entry, "path": path}),
        );
    }
    Ok(corpus)
}

#[cfg(unix)]
fn access_writable(path: &str) -> bool {
    extern "C" {
        fn access(path: *const i8, mode: i32) -> i32;
    }
    let mut bytes = path.as_bytes().to_vec();
    bytes.push(0);
    let result = unsafe { access(bytes.as_ptr() as *const i8, 2) };
    result == 0
}

#[cfg(not(unix))]
fn access_writable(path: &str) -> bool {
    let _ = path;
    false
}

fn cgroup_writable() -> bool {
    let mount = "/sys/fs/cgroup";
    if !Path::new(mount).is_dir() {
        return false;
    }
    access_writable(mount)
}

fn environment_dict(env: &Environment, args: &Args) -> Value {
    json!({
        "python": env.python,
        "time_binary": env.time_binary.clone().map(Value::String).unwrap_or(Value::Null),
        "server_pid": env.server_pid.map(|pid| json!(pid)).unwrap_or(Value::Null),
        "proc_readable": env.proc_readable,
        "workload_configured": env.workload_template.is_some(),
        "cgroup_reference_mb": REFERENCE_LIMIT_MB,
        "cgroup_writable": cgroup_writable(),
        "profile": args.profile,
        "mode": args.mode,
    })
}

fn skip_report(env: &Environment, args: &Args) -> Value {
    let mut report = json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "status": "SKIP",
        "mode": args.mode,
        "profile": args.profile,
        "skip_reason": env.reason(),
        "environment": environment_dict(env, args),
        "corpus": {},
        "profiles": [],
        "cases": [],
    });
    let baseline = load_optional(args.baseline.as_deref()).ok().flatten();
    let gate = evaluate(&report, baseline.as_ref());
    if let Some(object) = report.as_object_mut() {
        object.insert("gate".to_string(), gate);
    }
    report
}

fn py_int(value: &Value) -> Result<i64, String> {
    match value {
        Value::Bool(flag) => Ok(if *flag { 1 } else { 0 }),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Ok(integer)
            } else if let Some(unsigned) = number.as_u64() {
                Ok(unsigned as i64)
            } else if let Some(float) = number.as_f64() {
                Ok(float.trunc() as i64)
            } else {
                Err(format!("cannot convert {} to int", py_str(value)))
            }
        }
        Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("invalid literal for int(): '{}'", text)),
        _ => Err(format!("int() argument must be a number, not {}", py_str(value))),
    }
}

fn build_case(
    case_id: &str,
    corpus: &BTreeMap<String, Value>,
    observed: &Value,
    observations: &Map<String, Value>,
    mode: &str,
) -> Result<Value, String> {
    let (kind, size_mb, _) = profiles::case_spec(case_id)
        .ok_or_else(|| format!("unknown case '{case_id}'"))?;
    let entry = corpus
        .get(case_id)
        .and_then(|item| item.get("entry"))
        .ok_or_else(|| format!("missing corpus entry for {case_id}"))?;
    let observed_obj = observed
        .as_object()
        .ok_or_else(|| "observed measurement must be an object".to_string())?;
    let external = observations
        .get(case_id)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let exit_code = py_int(
        observed_obj
            .get("exit_code")
            .ok_or_else(|| "'exit_code'".to_string())?,
    )?;
    let baseline_rss = observed_obj
        .get("baseline_rss_mb")
        .cloned()
        .ok_or_else(|| "'baseline_rss_mb'".to_string())?;
    let peak_rss = observed_obj
        .get("peak_rss_mb")
        .cloned()
        .ok_or_else(|| "'peak_rss_mb'".to_string())?;
    let return_rss = observed_obj
        .get("return_rss_mb")
        .cloned()
        .ok_or_else(|| "'return_rss_mb'".to_string())?;
    let cycles_value = observed_obj
        .get("cycles")
        .cloned()
        .unwrap_or_else(|| json!(if mode == "measure" { 1 } else { SOAK_CYCLES }));
    let cycles = py_int(&cycles_value)?;
    let growth = observed_obj
        .get("session_cache_growth_mb")
        .cloned()
        .unwrap_or_else(|| Value::from(0.0));
    let rss_source = observed_obj
        .get("rss_source")
        .cloned()
        .unwrap_or_else(|| json!("unknown"));
    let browser_heap = external
        .get("browser_heap_mb")
        .cloned()
        .unwrap_or(Value::Null);
    let wire_bytes = external.get("wire_bytes").cloned().unwrap_or(Value::Null);
    let browser_source = if external.contains_key("browser_heap_mb") {
        json!("observations")
    } else {
        Value::Null
    };
    let wire_source = if external.contains_key("wire_bytes") {
        json!("observations")
    } else {
        Value::Null
    };
    let mut case = json!({
        "id": case_id,
        "kind": kind,
        "size_mb": size_mb,
        "sha256": entry.get("sha256").cloned().unwrap_or(Value::Null),
        "exit_code": exit_code,
        "baseline_rss_mb": baseline_rss,
        "peak_rss_mb": peak_rss,
        "return_rss_mb": return_rss,
        "cycles": cycles,
        "session_cache_growth_mb": growth,
        "rss_source": rss_source,
        "events_with_content": 0,
        "browser_heap_mb": browser_heap,
        "wire_bytes": wire_bytes,
        "browser_heap_source": browser_source,
        "wire_bytes_source": wire_source,
    });
    if let Some(error) = observed_obj.get("error") {
        let truthy = match error {
            Value::Null => false,
            Value::Bool(flag) => *flag,
            Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(true),
            Value::String(text) => !text.is_empty(),
            Value::Array(items) => !items.is_empty(),
            Value::Object(map) => !map.is_empty(),
        };
        if truthy {
            if let Some(object) = case.as_object_mut() {
                object.insert("error".to_string(), json!(py_str(error)));
            }
        }
    }
    Ok(case)
}

fn write_report(report: &Value, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(report)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

fn print_result(report: &Value, as_json: bool) {
    if as_json {
        match serde_json::to_string_pretty(report) {
            Ok(text) => println!("{text}"),
            Err(_) => println!("{{}}"),
        }
        return;
    }
    if let Some(gate) = report.get("gate") {
        println!("{}", render(gate));
    }
    if report.get("status").and_then(Value::as_str) == Some("SKIP") {
        let reason = report.get("skip_reason").map(py_str).unwrap_or_default();
        println!("SKIP: {reason}");
    }
    let report_path = match report.get("report_path") {
        Some(value) => py_str(value),
        None => "(not written)".to_string(),
    };
    println!("report: {report_path}");
}

pub fn run_mode(args: &Args, verbose: bool) -> i32 {
    if args.mode == "soak" && !(1..=MAX_SOAK_CYCLES).contains(&args.cycles) {
        eprintln!("error: --cycles must be between 1 and {MAX_SOAK_CYCLES}");
        return 2;
    }
    let env = detect_environment(args.workload_cmd.clone(), args.server_pid);
    if !env.available() {
        let mut report = skip_report(&env, args);
        if let Some(object) = report.as_object_mut() {
            object.insert("report_path".to_string(), json!(args.report));
        }
        let mut stored = report.clone();
        if let Some(object) = stored.as_object_mut() {
            object.remove("report_path");
        }
        if let Err(error) = write_report(&stored, Path::new(&args.report)) {
            eprintln!("error: {error}");
            return 2;
        }
        if verbose {
            print_result(&report, args.json);
        }
        return if args.require_runtime { 2 } else { 0 };
    }
    let case_ids: Vec<String> = if args.case.is_empty() {
        CASE_SPECS.iter().map(|(id, _, _, _)| (*id).to_string()).collect()
    } else {
        args.case.clone()
    };
    let loaded = (|| -> Result<(Map<String, Value>, Option<Value>, BTreeMap<String, Value>), String> {
        let observations = load_observations(args.observations.as_deref())?;
        let baseline = load_optional(args.baseline.as_deref())?;
        let corpus = generate_corpus(&case_ids, Path::new(&args.out))?;
        Ok((observations, baseline, corpus))
    })();
    let (observations, baseline, corpus) = match loaded {
        Ok(values) => values,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let mut cases: Vec<Value> = Vec::new();
    for case_id in &case_ids {
        let (kind, size_mb, _) = match profiles::case_spec(case_id) {
            Some(spec) => spec,
            None => {
                eprintln!("error: unknown case '{case_id}'");
                return 2;
            }
        };
        let entry = corpus
            .get(case_id)
            .and_then(|item| item.get("entry"))
            .cloned()
            .unwrap_or(Value::Null);
        let file = corpus
            .get(case_id)
            .and_then(|item| item.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let sha256 = entry.get("sha256").and_then(Value::as_str).unwrap_or("").to_string();
        let mut fields = BTreeMap::new();
        fields.insert("file".to_string(), file);
        fields.insert("id".to_string(), case_id.clone());
        fields.insert("kind".to_string(), kind.to_string());
        fields.insert("size_mb".to_string(), size_mb.to_string());
        fields.insert("sha256".to_string(), sha256);
        fields.insert("mode".to_string(), args.mode.clone());
        let observed = if args.mode == "soak" {
            run_soak(&env, &fields, args.cycles, args.timeout, !args.no_time)
        } else {
            run_once(&env, &fields, args.timeout, !args.no_time)
        };
        let observed = match observed {
            Ok(value) => value,
            Err(error) => json!({
                "exit_code": -1,
                "peak_rss_mb": 0.0,
                "baseline_rss_mb": 0.0,
                "return_rss_mb": 0.0,
                "cycles": 0,
                "error": error.to_string(),
                "rss_source": "unavailable",
            }),
        };
        match build_case(case_id, &corpus, &observed, &observations, &args.mode) {
            Ok(case) => cases.push(case),
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        }
    }
    let peak = cases
        .iter()
        .filter_map(|case| case.get("peak_rss_mb").and_then(Value::as_f64))
        .fold(0.0f64, f64::max);
    let mut corpus_report = Map::new();
    for case_id in &case_ids {
        if let Some(item) = corpus.get(case_id) {
            let entry = item.get("entry").cloned().unwrap_or(Value::Null);
            corpus_report.insert(
                case_id.clone(),
                json!({
                    "file": entry.get("file").cloned().unwrap_or(Value::Null),
                    "sha256": entry.get("sha256").cloned().unwrap_or(Value::Null),
                }),
            );
        }
    }
    let mut report = json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "status": "MEASURED",
        "mode": args.mode,
        "profile": args.profile,
        "environment": environment_dict(&env, args),
        "corpus": corpus_report,
        "profiles": profile_rows(peak),
        "cases": cases,
    });
    let gate = evaluate(&report, baseline.as_ref());
    let verdict = gate.get("verdict").and_then(Value::as_str).unwrap_or("FAIL").to_string();
    if let Some(object) = report.as_object_mut() {
        object.insert("gate".to_string(), gate);
        object.insert("report_path".to_string(), json!(args.report));
    }
    let mut stored = report.clone();
    if let Some(object) = stored.as_object_mut() {
        object.remove("report_path");
    }
    if let Err(error) = write_report(&stored, Path::new(&args.report)) {
        eprintln!("error: {error}");
        return 2;
    }
    if verbose {
        print_result(&report, args.json);
    }
    if verdict == "PASS" || verdict == "SKIP" { 0 } else { 1 }
}

pub fn gate_mode(args: &Args, verbose: bool) -> i32 {
    let loaded = (|| -> Result<(Value, Option<Value>), String> {
        let report = load_json(&args.report)?;
        let baseline = load_optional(args.baseline.as_deref())?;
        Ok((report, baseline))
    })();
    let (report, baseline) = match loaded {
        Ok(values) => values,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let result = evaluate(&report, baseline.as_ref());
    let verdict = result.get("verdict").and_then(Value::as_str).unwrap_or("FAIL").to_string();
    if verbose {
        if args.json {
            match serde_json::to_string_pretty(&result) {
                Ok(text) => println!("{text}"),
                Err(_) => println!("{{}}"),
            }
        } else {
            println!("{}", render(&result));
        }
    }
    if verdict == "PASS" || verdict == "SKIP" { 0 } else { 1 }
}
