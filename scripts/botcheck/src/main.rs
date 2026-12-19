//! Local and CI entry point for offline suite checks. No test path comes from argv.
mod catalog;
mod guard;
mod offline;
mod process;
mod runtimes;
mod settings;
mod ui;

use catalog::{CASES, MANIFEST};
use process::SafeCommand;
use serde_json::{json, Value};
use std::{env, path::Path, process::ExitCode, time::Instant};

const HELP: &str = "Run at the General Bots repository root:
  botcheck list [--json]
  botcheck test <feature|feature.case|--all|--changed> [--shard PART/TOTAL] [--json]
  botcheck guard [inventory|runtimes] [--strict] [--json]
  botcheck offline-inventory [--json]
  botcheck inventory [--json]

--all covers registered offline cases. Pending migration inputs have no execution rights.
Use guard --strict to require zero remaining runtime findings and no pending cases.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [mode, id] = &args[..] {
        if mode == "__worker" {
            let result = catalog::execute(Path::new("."), id);
            let summary = match &result {
                Ok(s) | Err(s) => s,
            };
            println!("{}", summary.chars().take(900).collect::<String>());
            return if result.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    }
    let json = args.iter().any(|arg| arg == "--json");
    let args: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    match run(&args, json) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            if json {
                println!("{}", json!({"error":message}));
            } else {
                eprintln!("botcheck: {message}");
            }
            ExitCode::from(2)
        }
    }
}

fn run(args: &[&str], json: bool) -> Result<bool, String> {
    if matches!(args, ["--help"] | ["-h"]) {
        println!("{HELP}");
        return Ok(true);
    }
    let root = env::current_dir().map_err(|e| e.to_string())?;
    if !root.join(".git").exists() || !root.join("scripts/botcheck/Cargo.toml").is_file() {
        return Err("run botcheck at the General Bots checkout root".into());
    }
    let mut paths = SafeCommand::Paths.paths(&root)?;
    paths.extend(SafeCommand::New.paths(&root)?);
    paths.sort();
    paths.dedup();
    match args {
        ["inventory"] => guard::inventory(&root, &paths, json),
        ["offline-inventory"] => {
            let report = offline::validate(&root, &paths)?;
            offline::print_report(&report, json)?;
            Ok(true)
        }
        ["guard", options @ ..] => guard::check(&root, &paths, options, json),
        ["list"] => {
            let pending = catalog::validate(&paths, &root)?;
            if json {
                println!("{}", json!({"cases":CASES, "manifest":MANIFEST, "pending":pending}));
            } else {
                for case in CASES {
                    println!("{}\t{}", case.id, case.path);
                }
                println!(
                    "{} registered, {} pending candidate files",
                    CASES.len(),
                    pending.len()
                );
            }
            Ok(true)
        }
        ["test", selector] => {
            let pending = catalog::validate(&paths, &root)?;
            let mut changes = Vec::new();
            if selector == &"--changed" {
                changes = SafeCommand::Changed.paths(&root)?;
                changes.extend(SafeCommand::New.paths(&root)?);
            }
            run_tests(&root, selector, &changes, pending.len(), None, json)
        }
        ["test", selector, "--shard", spec] => {
            let pending = catalog::validate(&paths, &root)?;
            let mut changes = Vec::new();
            if selector == &"--changed" {
                changes = SafeCommand::Changed.paths(&root)?;
                changes.extend(SafeCommand::New.paths(&root)?);
            }
            let (part, total) = parse_shard(spec)?;
            run_tests(
                &root,
                selector,
                &changes,
                pending.len(),
                Some((part, total)),
                json,
            )
        }
        _ => Err(HELP.into()),
    }
}

fn parse_shard(spec: &str) -> Result<(usize, usize), String> {
    let (part, total) = spec
        .split_once('/')
        .ok_or_else(|| format!("shard must be PART/TOTAL, got {spec:?}"))?;
    let part: usize = part
        .parse()
        .map_err(|_| format!("invalid shard part in {spec:?}"))?;
    let total: usize = total
        .parse()
        .map_err(|_| format!("invalid shard total in {spec:?}"))?;
    if total == 0 || part == 0 || part > total {
        return Err(format!("shard {spec:?} must satisfy 1 <= PART <= TOTAL"));
    }
    Ok((part, total))
}

fn run_tests(
    root: &Path,
    selector: &str,
    changes: &[String],
    pending: usize,
    shard_spec: Option<(usize, usize)>,
    json: bool,
) -> Result<bool, String> {
    let selected = catalog::select(selector, changes)?;
    let cases = match shard_spec {
        Some((part, total)) => catalog::shard(selected, part, total),
        None => selected,
    };
    if cases.is_empty() {
        return Err("empty selection".into());
    }
    let mut results = Vec::<Value>::new();
    let mut summary = Summary::default();
    for case in &cases {
        let metadata = catalog::manifest_entry(case.id).ok_or("missing manifest entry")?;
        let start = Instant::now();
        let (status, detail) = if metadata.status == "skipped" || metadata.status == "unavailable" {
            (metadata.status, metadata.reason.to_owned())
        } else {
            match process::run_worker(root, case.id) {
                Ok(message) => ("passed", message),
                Err(message) => ("failed", message),
            }
        };
        if !json {
            println!("[{status}] {} ({}): {detail}", case.id, case.path);
        }
        summary.record(case.id, status, metadata.required)?;
        let reason = if status == "skipped" || status == "unavailable" {
            detail.clone()
        } else {
            String::new()
        };
        results.push(json!({"id": case.id, "source":case.path,"status":status,
            "detail":detail,"reason":reason,"required":metadata.required,
            "duration_ms":start.elapsed().as_millis()}));
    }
    let pass = summary.passes();
    if json {
        let mut report = summary.to_json(pending, shard_spec);
        if let Value::Object(object) = &mut report {
            object.insert("scope".into(), json!("registered-offline"));
            object.insert("cases".into(), json!(results));
        }
        println!("{report}");
    } else {
        println!(
            "{}/{} passed ({} failed, {} skipped, {} unavailable). {pending} additional candidate files pending migration.",
            summary.passed,
            summary.selected,
            summary.failed,
            summary.skipped,
            summary.unavailable
        );
        if !summary.required_unmet.is_empty() {
            println!("required cases not passed: {}", summary.required_unmet.join(", "));
        }
    }
    Ok(pass)
}

#[derive(Default)]
struct Summary {
    selected: usize,
    passed: usize,
    failed: usize,
    skipped: usize,
    unavailable: usize,
    required_unmet: Vec<String>,
}

impl Summary {
    fn record(&mut self, id: &str, status: &str, required: bool) -> Result<(), String> {
        self.selected += 1;
        match status {
            "passed" => self.passed += 1,
            "failed" => self.failed += 1,
            "skipped" => self.skipped += 1,
            "unavailable" => self.unavailable += 1,
            other => return Err(format!("unknown result status {other:?}")),
        }
        if required && status != "passed" {
            self.required_unmet.push(id.to_owned());
        }
        Ok(())
    }

    fn passes(&self) -> bool {
        self.failed == 0 && self.required_unmet.is_empty()
    }

    fn to_json(&self, pending: usize, shard: Option<(usize, usize)>) -> Value {
        json!({"selected":self.selected,"passed":self.passed,"failed":self.failed,
            "skipped":self.skipped,"unavailable":self.unavailable,
            "required_unmet":self.required_unmet,"pending_files":pending,
            "shard":shard.map(|(part,total)|format!("{part}/{total}"))})
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_shard, Summary};
    use serde_json::json;

    #[test]
    fn shard_spec_is_one_based_and_bounded() {
        assert_eq!(parse_shard("1/3").expect("valid shard"), (1, 3));
        assert_eq!(parse_shard("3/3").expect("last shard"), (3, 3));
        for invalid in ["0/3", "4/3", "1/0", "1", "x/2", "-1/2"] {
            assert!(parse_shard(invalid).is_err(), "{invalid} must be rejected");
        }
    }

    #[test]
    fn skipped_and_unavailable_results_have_reasons_and_counts() {
        let mut summary = Summary::default();
        summary.record("ok", "passed", true).expect("passed");
        summary.record("skip", "skipped", true).expect("skipped");
        summary.record("off", "unavailable", false).expect("unavailable");
        summary.record("bad", "failed", true).expect("failed");
        let report = summary.to_json(2, Some((1, 2)));
        assert_eq!(report["selected"], json!(4));
        assert_eq!(report["passed"], json!(1));
        assert_eq!(report["failed"], json!(1));
        assert_eq!(report["skipped"], json!(1));
        assert_eq!(report["unavailable"], json!(1));
        assert_eq!(report["required_unmet"], json!(["skip", "bad"]));
        assert_eq!(report["pending_files"], json!(2));
        assert_eq!(report["shard"], json!("1/2"));
        assert!(!summary.passes());

        let mut missing = Summary::default();
        missing.record("required-missing", "unavailable", true).expect("record");
        assert!(!missing.passes());
        assert_eq!(missing.required_unmet, vec!["required-missing".to_string()]);
        assert!(summary.record("weird", "unknown", false).is_err());
    }
}
