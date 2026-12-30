//! Q04 command-line parsing and gate/run dispatch.

use serde_json::{json, Value};
use std::path::PathBuf;

use super::config::{load_config, validate_config};
use super::evaluate::{build_plan, evaluate_report, render};
use super::runner_ext::{detect_hardware, load_json, run_measurements, write_json};
use super::selftest::self_test_with_config;
use super::{Args, BASELINE_TASK, ISSUE, SCHEMA, TASK, USAGE};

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
            "--cache-control-cmd" => {
                args.cache_control_cmd = Some(take_arg(argv, &mut index, inline_ref, "argument --cache-control-cmd: expected one argument")?)
            }
            "--release-profile" => {
                args.release_profile = take_arg(argv, &mut index, inline_ref, "argument --release-profile: expected one argument")?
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

pub(super) fn gate_mode(args: &Args, verbose: bool) -> i32 {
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
    let comparison_enforced =
        result.get("comparison").and_then(Value::as_str) == Some("ENFORCED");
    let passed = result.get("verdict").and_then(Value::as_str) == Some("PASS")
        && args.baseline.is_some()
        && comparison_enforced;
    if !passed && verbose && args.baseline.is_none() {
        eprintln!(
            "error: Q04 --gate fails closed without --baseline; comparison must be ENFORCED"
        );
    }
    if passed {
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
            let comparison_enforced =
                gate.get("comparison").and_then(Value::as_str) == Some("ENFORCED");
            let passed = gate.get("verdict").and_then(Value::as_str) == Some("PASS")
                && (args.baseline.is_none() || comparison_enforced);
            if passed { 0 } else { 1 }
        }
        _ => 2,
    }
}
