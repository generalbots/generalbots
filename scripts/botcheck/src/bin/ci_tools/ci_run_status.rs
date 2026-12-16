use super::util::py_str;
use serde_json::{Map, Value};
use std::process::{Command, ExitCode};

#[path = "ci_run_status_report.rs"]
mod report;

struct InputError(String);

impl std::fmt::Display for InputError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

struct Counts {
    total: i64,
    active: i64,
    success: i64,
    failure: i64,
    cancelled: i64,
    skipped: i64,
    other: i64,
}

struct JobEntry {
    name: String,
    status: String,
    conclusion: String,
    url: String,
}

struct RunSummary {
    id: String,
    name: String,
    status: String,
    conclusion: String,
    head_sha: String,
    url: String,
    counts: Counts,
    active_jobs: Vec<JobEntry>,
    failed_jobs: Vec<JobEntry>,
    cancelled_jobs: Vec<JobEntry>,
}

fn gh_api(endpoint: &str, paginate: bool) -> Result<Value, InputError> {
    let mut command = Command::new("gh");
    command.arg("api").arg(endpoint);
    if paginate {
        command.arg("--paginate").arg("--slurp");
    }
    let output = command
        .output()
        .map_err(|error| InputError(format!("cannot run gh: {error}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let trimmed = stderr.trim();
        let detail = if trimmed.is_empty() {
            output
                .status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "-1".to_string())
        } else {
            trimmed
                .lines()
                .last()
                .unwrap_or("")
                .to_string()
        };
        return Err(InputError(format!("gh api {endpoint}: {detail}")));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&stdout)
        .map_err(|error| InputError(format!("gh api {endpoint}: invalid JSON ({error})")))
}

fn python_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) => {
            if number.is_i64() || number.is_u64() {
                "int"
            } else {
                "float"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn python_key_list(map: &Map<String, Value>) -> String {
    let mut keys: Vec<&str> = map.keys().map(|key| key.as_str()).collect();
    keys.sort_unstable();
    let rendered: Vec<String> = keys
        .iter()
        .map(|key| format!("'{key}'"))
        .collect();
    format!("[{}]", rendered.join(", "))
}

fn python_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::String(text) => format!("'{text}'"),
        other => other.to_string(),
    }
}

fn validate_pages(pages: &Value, run_id: &str) -> Result<(i64, Vec<Value>), InputError> {
    let items = match pages {
        Value::Array(items) if !items.is_empty() => items,
        _ => {
            return Err(InputError(format!(
                "run {run_id}: expected a non-empty list of job pages"
            )))
        }
    };
    let mut total: Option<i64> = None;
    let mut jobs: Vec<Value> = Vec::new();
    for page in items {
        let Some(object) = page.as_object() else {
            let name = python_type_name(page);
            return Err(InputError(format!(
                "run {run_id}: not a jobs response (keys={name}); a redirect/error body is not an empty job list"
            )));
        };
        let Some(job_values) = object.get("jobs").and_then(Value::as_array) else {
            let keys = python_key_list(object);
            return Err(InputError(format!(
                "run {run_id}: not a jobs response (keys={keys}); a redirect/error body is not an empty job list"
            )));
        };
        let Some(page_total_value) = object.get("total_count") else {
            return Err(InputError(format!(
                "run {run_id}: jobs response is missing total_count"
            )));
        };
        let page_total = match page_total_value {
            Value::Number(number) => {
                if let Some(value) = number.as_i64() {
                    value
                } else if let Some(value) = number.as_u64() {
                    if value > i64::MAX as u64 {
                        return Err(InputError(format!(
                            "run {run_id}: invalid total_count {}",
                            python_repr(page_total_value)
                        )));
                    }
                    value as i64
                } else {
                    return Err(InputError(format!(
                        "run {run_id}: invalid total_count {}",
                        python_repr(page_total_value)
                    )));
                }
            }
            _ => {
                return Err(InputError(format!(
                    "run {run_id}: invalid total_count {}",
                    python_repr(page_total_value)
                )))
            }
        };
        if page_total < 0 {
            return Err(InputError(format!(
                "run {run_id}: invalid total_count {}",
                python_repr(page_total_value)
            )));
        }
        if total.is_none() {
            total = Some(page_total);
        }
        for job in job_values {
            if job.is_object() {
                jobs.push(job.clone());
            }
        }
    }
    match total {
        Some(value) if jobs.len() as i64 == value => Ok((value, jobs)),
        other => {
            let shown = other
                .map(|value| value.to_string())
                .unwrap_or_else(|| "None".to_string());
            Err(InputError(format!(
                "run {run_id}: fetched {} jobs but API reported {shown}; refusing to report a partial count",
                jobs.len()
            )))
        }
    }
}

fn active_status(status: &str) -> bool {
    matches!(
        status,
        "queued" | "in_progress" | "waiting" | "pending" | "requested"
    )
}

fn failure_conclusion(conclusion: Option<&str>) -> bool {
    matches!(
        conclusion,
        Some("failure" | "timed_out" | "action_required" | "startup_failure")
    )
}

fn summarize(run: &Value, jobs: &[Value], total: i64) -> RunSummary {
    let object = run.as_object();
    let run_field = |key: &str, default: &str| -> String {
        object
            .and_then(|map| map.get(key))
            .map(py_str)
            .unwrap_or_else(|| default.to_string())
    };
    let mut counts = Counts {
        total,
        active: 0,
        success: 0,
        failure: 0,
        cancelled: 0,
        skipped: 0,
        other: 0,
    };
    let mut active_jobs = Vec::new();
    let mut failed_jobs = Vec::new();
    let mut cancelled_jobs = Vec::new();
    for job in jobs {
        let map = job.as_object();
        let name = map
            .and_then(|value| value.get("name"))
            .map(py_str)
            .unwrap_or_else(|| "?".to_string());
        let status = map
            .and_then(|value| value.get("status"))
            .map(py_str)
            .unwrap_or_else(|| "?".to_string());
        let conclusion_value = map.and_then(|value| value.get("conclusion"));
        let conclusion_raw = match conclusion_value {
            None | Some(Value::Null) => None,
            Some(value) => Some(py_str(value)),
        };
        let url = map
            .and_then(|value| value.get("html_url"))
            .map(py_str)
            .unwrap_or_default();
        let entry = JobEntry {
            name,
            status: status.clone(),
            conclusion: conclusion_raw
                .clone()
                .unwrap_or_else(|| "-".to_string()),
            url,
        };
        if active_status(&status) {
            counts.active += 1;
            active_jobs.push(entry);
        } else if failure_conclusion(conclusion_raw.as_deref()) {
            counts.failure += 1;
            failed_jobs.push(entry);
        } else if conclusion_raw.as_deref() == Some("cancelled") {
            counts.cancelled += 1;
            cancelled_jobs.push(entry);
        } else if matches!(conclusion_raw.as_deref(), Some("skipped" | "neutral")) {
            counts.skipped += 1;
        } else if conclusion_raw.as_deref() == Some("success") {
            counts.success += 1;
        } else {
            counts.other += 1;
            failed_jobs.push(entry);
        }
    }
    let run_conclusion = object
        .and_then(|map| map.get("conclusion"))
        .filter(|value| !value.is_null())
        .map(py_str)
        .unwrap_or_else(|| "running".to_string());
    let head_full = run_field("head_sha", "?");
    let head_sha: String = head_full.chars().take(10).collect();
    RunSummary {
        id: run_field("id", "?"),
        name: run_field("name", "?"),
        status: run_field("status", "?"),
        conclusion: run_conclusion,
        head_sha,
        url: run_field("html_url", ""),
        counts,
        active_jobs,
        failed_jobs,
        cancelled_jobs,
    }
}

fn load_summary(repo: &str, run_id: &str) -> Result<RunSummary, InputError> {
    let run = gh_api(&format!("repos/{repo}/actions/runs/{run_id}"), false)?;
    let valid = run
        .as_object()
        .map(|map| map.contains_key("status") && map.contains_key("id"))
        .unwrap_or(false);
    if !valid {
        let shown: String = run.to_string().chars().take(200).collect();
        return Err(InputError(format!(
            "run {run_id}: not a workflow-run response: {shown}"
        )));
    }
    let pages = gh_api(
        &format!("repos/{repo}/actions/runs/{run_id}/jobs?per_page=100"),
        true,
    )?;
    let (total, jobs) = validate_pages(&pages, run_id)?;
    Ok(summarize(&run, &jobs, total))
}

fn usage() -> String {
    "usage: ci_run_status.py [-h] [--repo REPO] [--require-complete] [--allow-cancelled]\n                        [--json] [--self-test] [run_ids ...]".to_string()
}

pub fn main(args: &[String]) -> ExitCode {
    let mut run_ids: Vec<String> = Vec::new();
    let mut repo = "GeneralBots/BotServer".to_string();
    let mut require_complete = false;
    let mut allow_cancelled = false;
    let mut json = false;
    let mut self_test_flag = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--require-complete" {
            require_complete = true;
        } else if arg == "--allow-cancelled" {
            allow_cancelled = true;
        } else if arg == "--json" {
            json = true;
        } else if arg == "--self-test" {
            self_test_flag = true;
        } else if arg == "--repo" {
            index += 1;
            match args.get(index) {
                Some(value) => repo = value.clone(),
                None => {
                    eprintln!("{}", usage());
                    eprintln!("ci_run_status.py: error: argument --repo: expected one argument");
                    return ExitCode::from(2);
                }
            }
        } else if let Some(value) = arg.strip_prefix("--repo=") {
            repo = value.to_string();
        } else if arg == "-h" || arg == "--help" {
            println!("{}", usage());
            return ExitCode::SUCCESS;
        } else if arg.starts_with('-') {
            eprintln!("{}", usage());
            eprintln!("ci_run_status.py: error: unrecognized arguments: {arg}");
            return ExitCode::from(2);
        } else {
            run_ids.push(arg.clone());
        }
        index += 1;
    }
    if self_test_flag {
        return match report::self_test() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    if run_ids.is_empty() {
        eprintln!("{}", usage());
        eprintln!("ci_run_status.py: error: provide at least one run id (or --self-test)");
        return ExitCode::from(2);
    }
    let mut summaries = Vec::new();
    for run_id in &run_ids {
        match load_summary(&repo, run_id) {
            Ok(summary) => {
                if !json {
                    report::print_report(&summary);
                }
                summaries.push(summary);
            }
            Err(error) => {
                eprintln!("ci_run_status: {error}");
                return ExitCode::from(2);
            }
        }
    }
    if json {
        report::print_json(&summaries);
    }
    if summaries
        .iter()
        .any(|summary| summary.counts.failure != 0 || summary.counts.other != 0)
    {
        return ExitCode::FAILURE;
    }
    if summaries.iter().any(|summary| summary.conclusion == "failure") {
        return ExitCode::FAILURE;
    }
    if summaries.iter().any(|summary| {
        summary.conclusion == "cancelled" && !allow_cancelled
    }) {
        return ExitCode::FAILURE;
    }
    if require_complete && summaries.iter().any(|summary| summary.counts.active != 0) {
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
