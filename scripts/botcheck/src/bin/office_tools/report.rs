//! Rows and reports for the #3721 key-lifecycle verifier.

use super::core::{
    EvidenceError, PASS, FAIL, GAP, ISSUE, REQUIRED_CHECKS, SOURCE_MARKERS, SUPPORT, UNRUN,
    CONTROL_EVIDENCE, DEFAULT_EVIDENCE,
};
use super::codec::normalize_path;
use super::drill::{run_drill, Check, DrillResult};
use super::validate::{validate_control, validate_evidence};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

static NULL_VALUE: Value = Value::Null;

pub fn repo_root() -> PathBuf {
    normalize_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    match command.output() {
        Ok(output) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).to_string())
        }
        _ => None,
    }
}

pub fn detect_build(root: &Path) -> Value {
    let revision = run_git(root, &["rev-parse", "--short=12", "HEAD"])
        .map(|text| text.trim().to_string())
        .unwrap_or_default();
    let dirty = run_git(root, &["status", "--porcelain"])
        .map(|text| !text.trim().is_empty());
    json!({
        "revision": if revision.is_empty() { "unknown".to_string() } else { revision },
        "dirty": dirty,
    })
}

pub fn source_contract(root: &Path) -> (String, String) {
    let mut missing = Vec::new();
    let mut checked = 0usize;
    for (relative, markers) in SOURCE_MARKERS.iter() {
        let path = root.join(*relative);
        let text = match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
            Err(error) => {
                missing.push(format!("{relative}: unreadable ({error})"));
                continue;
            }
        };
        checked += 1;
        for marker in markers.iter() {
            if !text.contains(*marker) {
                missing.push(format!("{relative}: missing marker '{marker}'"));
            }
        }
    }
    if !missing.is_empty() {
        return (FAIL.to_string(), missing.join("; "));
    }
    (
        SUPPORT.to_string(),
        format!("{checked} source file(s) carry the key lifecycle markers; not executed (cargo out of scope)"),
    )
}

pub fn rows_for(
    run: bool,
    drill: Option<&DrillResult>,
    evidence_path: &Path,
    control_path: &Path,
    build: &Value,
    root: &Path,
    strict_match: bool,
) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut checks: std::collections::HashMap<String, &Check> = std::collections::HashMap::new();
    if let Some(drill) = drill {
        for item in &drill.checks {
            checks.insert(item.id.clone(), item);
        }
    }
    for check_id in REQUIRED_CHECKS.iter() {
        if !run {
            rows.push(json!({
                "id": check_id,
                "title": format!("drill check {check_id}"),
                "status": UNRUN,
                "detail": "not executed (pass --run to execute the offline drill)",
            }));
            continue;
        }
        match checks.get(*check_id) {
            None => rows.push(json!({
                "id": check_id,
                "title": format!("drill check {check_id}"),
                "status": FAIL,
                "detail": "the drill did not report this required check",
            })),
            Some(item) => rows.push(json!({
                "id": check_id,
                "title": format!("drill check {check_id}"),
                "status": item.status,
                "detail": item.detail,
            })),
        }
    }

    if !run {
        rows.push(json!({
            "id": "evidence.machine-transcript",
            "title": "persisted key-lifecycle transcript",
            "status": UNRUN,
            "detail": format!("not checked; run --run with {}", evidence_path.display()),
        }));
        rows.push(json!({
            "id": "control.reviewed-record-3727",
            "title": "reviewed #3727 control record",
            "status": UNRUN,
            "detail": format!("not checked; run --run with {}", control_path.display()),
        }));
    } else {
        let mut evidence: Option<Value> = None;
        if !evidence_path.is_file() {
            rows.push(json!({
                "id": "evidence.machine-transcript",
                "title": "persisted key-lifecycle transcript",
                "status": GAP,
                "detail": format!(
                    "missing evidence record {}; run --run --write-evidence <path>",
                    evidence_path.display()
                ),
            }));
        } else {
            let loaded = fs::read_to_string(evidence_path)
                .map_err(|error| error.to_string())
                .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|error| error.to_string()));
            match loaded {
                Err(error) => rows.push(json!({
                    "id": "evidence.machine-transcript",
                    "title": "persisted key-lifecycle transcript",
                    "status": GAP,
                    "detail": format!("evidence record is unreadable: {error}"),
                })),
                Ok(loaded) => {
                    let matched = if strict_match { drill } else { None };
                    let (status, detail) = validate_evidence(&loaded, Some(build), matched);
                    rows.push(json!({
                        "id": "evidence.machine-transcript",
                        "title": "persisted key-lifecycle transcript",
                        "status": status,
                        "detail": detail,
                    }));
                    if loaded.is_object() {
                        evidence = Some(loaded);
                    }
                }
            }
        }
        if !control_path.is_file() {
            rows.push(json!({
                "id": "control.reviewed-record-3727",
                "title": "reviewed #3727 control record",
                "status": GAP,
                "detail": format!(
                    "missing control record {}; this script does not manufacture it",
                    control_path.display()
                ),
            }));
        } else {
            let loaded = fs::read_to_string(control_path)
                .map_err(|error| error.to_string())
                .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|error| error.to_string()));
            match loaded {
                Err(error) => rows.push(json!({
                    "id": "control.reviewed-record-3727",
                    "title": "reviewed #3727 control record",
                    "status": GAP,
                    "detail": format!("control record is unreadable: {error}"),
                })),
                Ok(control) => {
                    let (status, detail) =
                        validate_control(&control, Some(build), evidence.as_ref());
                    rows.push(json!({
                        "id": "control.reviewed-record-3727",
                        "title": "reviewed #3727 control record",
                        "status": status,
                        "detail": detail,
                    }));
                }
            }
        }
    }

    let (status, detail) = source_contract(root);
    rows.push(json!({
        "id": "source.rust-contract",
        "title": "shipped Rust key-lifecycle markers",
        "status": status,
        "detail": detail,
    }));
    rows.push(json!({
        "id": "shipped.runtime",
        "title": "shipped Rust implementation executed",
        "status": SUPPORT,
        "detail": "not executed: cargo and browser are out of scope; the drill proves the model, not the binary. This is a stated limitation, not a pass.",
    }));
    rows
}

pub struct Summary {
    pub counts: Value,
    pub gap_list: Vec<String>,
    pub fail_list: Vec<String>,
    pub result: String,
}

pub fn summarize(rows: &[Value]) -> Summary {
    let status_of = |row: &Value| -> String {
        row.get("status").and_then(Value::as_str).unwrap_or("").to_string()
    };
    let id_of = |row: &Value| -> String {
        row.get("id").and_then(Value::as_str).unwrap_or("").to_string()
    };
    let count = |want: &str| rows.iter().filter(|row| status_of(row) == want).count();
    let gaps: Vec<String> = rows
        .iter()
        .filter(|row| matches!(status_of(row).as_str(), GAP | UNRUN))
        .map(|row| id_of(row))
        .collect();
    let fails: Vec<String> = rows
        .iter()
        .filter(|row| status_of(row) == FAIL)
        .map(|row| id_of(row))
        .collect();
    let result = if !fails.is_empty() {
        "FAIL"
    } else if !gaps.is_empty() {
        "NOT PROVEN"
    } else {
        "PASS"
    };
    Summary {
        counts: json!({
            "rows": rows.len(),
            "pass": count(PASS),
            "fail": count(FAIL),
            "gap": count(GAP),
            "unrun": count(UNRUN),
            "support": count(SUPPORT),
        }),
        gap_list: gaps,
        fail_list: fails,
        result: result.to_string(),
    }
}

fn value_line(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => "?".to_string(),
    }
}

pub fn render_text(report: &Value) -> String {
    let build = match report.get("build") {
        Some(value) => value,
        None => &NULL_VALUE,
    };
    let dirty = match build.get("dirty") {
        Some(Value::Bool(true)) => "dirty",
        Some(Value::Bool(false)) => "clean",
        Some(Value::Null) | None => "dirty state unknown",
        _ => "unknown",
    };
    let drill = report.get("drill").filter(|value| !value.is_null());
    let drill_line = match drill {
        Some(drill) => format!(
            "{}/{} checks passed",
            drill.get("passed").and_then(Value::as_i64).unwrap_or(0),
            drill.get("checks").and_then(Value::as_i64).unwrap_or(0)
        ),
        None => "not executed (pass --run)".to_string(),
    };
    let mut lines = vec![
        format!("Protected Office artifact key lifecycle — #{ISSUE}"),
        format!(
            "build: {} ({dirty}) | mode: offline (no cargo, no browser, no network)",
            build.get("revision").and_then(Value::as_str).unwrap_or("unknown")
        ),
        format!("drill: {drill_line}"),
        format!("evidence: {}", value_line(report.get("evidence_path"))),
        format!("control:  {}", value_line(report.get("control_path"))),
        "-".repeat(78),
    ];
    if let Some(rows) = report.get("rows").and_then(Value::as_array) {
        for row in rows {
            let status = row.get("status").and_then(Value::as_str).unwrap_or("");
            let id = row.get("id").and_then(Value::as_str).unwrap_or("");
            let detail = row.get("detail").and_then(Value::as_str).unwrap_or("");
            lines.push(format!("[{status:<7}] {id}"));
            lines.push(format!("          {detail}"));
        }
    }
    lines.push("-".repeat(78));
    let counts = match report.get("counts") {
        Some(value) => value,
        None => &NULL_VALUE,
    };
    let count = |name: &str| counts.get(name).and_then(Value::as_i64).unwrap_or(0);
    lines.push(format!(
        "SUMMARY: rows={} pass={} fail={} gap={} unrun={} support={}",
        count("rows"),
        count("pass"),
        count("fail"),
        count("gap"),
        count("unrun"),
        count("support")
    ));
    if let Some(fails) = report.get("fail_list").and_then(Value::as_array) {
        if !fails.is_empty() {
            lines.push("FAILS:".to_string());
            for item in fails {
                lines.push(format!("  - {}", item.as_str().unwrap_or("")));
            }
        }
    }
    if let Some(gaps) = report.get("gap_list").and_then(Value::as_array) {
        if !gaps.is_empty() {
            lines.push("GAPS:".to_string());
            for item in gaps {
                lines.push(format!("  - {}", item.as_str().unwrap_or("")));
            }
        }
    }
    lines.push(format!(
        "RESULT: {}",
        report.get("result").and_then(Value::as_str).unwrap_or("")
    ));
    lines.join("\n")
}

pub fn evaluate(
    root: &Path,
    run: bool,
    build: Option<&Value>,
    evidence_path: Option<&Path>,
    control_path: Option<&Path>,
    write_evidence: Option<&Path>,
    force: bool,
    strict_match: bool,
) -> Result<Value, EvidenceError> {
    let root = normalize_path(root);
    let build_value = match build {
        Some(value) => value.clone(),
        None => detect_build(&root),
    };
    let explicit_evidence = evidence_path.is_some();
    let evidence_path_buf: Option<PathBuf> = evidence_path.map(|path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        }
    });
    let control_path_buf: Option<PathBuf> = control_path.map(|path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        }
    });
    let mut drill: Option<DrillResult> = None;
    let mut write_evidence_buf: Option<PathBuf> = write_evidence.map(Path::to_path_buf);
    if run {
        let result = run_drill(Some(&build_value), None).map_err(EvidenceError)?;
        if let Some(write_path) = write_evidence_buf.as_ref() {
            let target = if write_path.is_absolute() {
                write_path.clone()
            } else {
                root.join(write_path)
            };
            write_evidence_file(&target, &result.evidence, force)?;
            write_evidence_buf = Some(target);
        }
        drill = Some(result);
    }
    let evidence_final = match evidence_path_buf {
        Some(path) => path,
        None => {
            if !explicit_evidence {
                if let Some(write_path) = write_evidence_buf.as_ref() {
                    write_path.clone()
                } else {
                    root.join(DEFAULT_EVIDENCE)
                }
            } else {
                root.join(DEFAULT_EVIDENCE)
            }
        }
    };
    let control_final = control_path_buf.unwrap_or_else(|| root.join(CONTROL_EVIDENCE));
    let rows = rows_for(
        run,
        drill.as_ref(),
        &evidence_final,
        &control_final,
        &build_value,
        &root,
        strict_match,
    );
    let summary = summarize(&rows);
    let drill_value = match drill.as_ref() {
        Some(result) => {
            let passed = result.checks.iter().filter(|item| item.status == PASS).count();
            let journal_head = result
                .evidence
                .get("journal")
                .and_then(Value::as_object)
                .and_then(|journal| journal.get("head"))
                .cloned()
                .unwrap_or(Value::Null);
            json!({
                "checks": result.checks.len(),
                "passed": passed,
                "status": result.evidence.get("status").cloned().unwrap_or(Value::Null),
                "run_id": result.evidence.get("run_id").cloned().unwrap_or(Value::Null),
                "journal_head": journal_head,
            })
        }
        None => Value::Null,
    };
    let mut report = Map::new();
    report.insert("issue".to_string(), json!(ISSUE));
    report.insert("schema".to_string(), json!("office-key-lifecycle-report-v1"));
    report.insert(
        "mode".to_string(),
        json!(if run { "offline" } else { "validate-only" }),
    );
    report.insert("build".to_string(), build_value);
    report.insert(
        "evidence_path".to_string(),
        json!(evidence_final.to_string_lossy()),
    );
    report.insert(
        "control_path".to_string(),
        json!(control_final.to_string_lossy()),
    );
    report.insert("drill".to_string(), drill_value);
    report.insert("rows".to_string(), Value::Array(rows));
    report.insert("counts".to_string(), summary.counts);
    report.insert(
        "gap_list".to_string(),
        Value::Array(summary.gap_list.into_iter().map(Value::String).collect()),
    );
    report.insert(
        "fail_list".to_string(),
        Value::Array(summary.fail_list.into_iter().map(Value::String).collect()),
    );
    report.insert("result".to_string(), Value::String(summary.result));
    Ok(Value::Object(report))
}

pub fn write_evidence_file(path: &Path, evidence: &Value, force: bool) -> Result<(), EvidenceError> {
    if path.exists() && !force {
        return Err(EvidenceError(format!(
            "{} already exists; pass --force to replace evidence",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| EvidenceError(error.to_string()))?;
        }
    }
    let mut record = evidence.clone();
    let absolute = if path.is_absolute() {
        normalize_path(path)
    } else {
        let cwd = std::env::current_dir().map_err(|error| EvidenceError(error.to_string()))?;
        normalize_path(&cwd.join(path))
    };
    let root = repo_root();
    let reference = match absolute.strip_prefix(&root) {
        Ok(relative) => format!("repo:{}", relative.to_string_lossy()),
        Err(_) => format!("private:{}", absolute.display()),
    };
    if let Some(object) = record.as_object_mut() {
        object.insert("evidence_ref".to_string(), Value::String(reference));
    }
    let text = serde_json::to_string_pretty(&record)
        .map_err(|error| EvidenceError(error.to_string()))?;
    fs::write(path, format!("{text}\n")).map_err(|error| EvidenceError(error.to_string()))
}

fn need_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, i32> {
    if *index + 1 >= args.len() {
        eprintln!("office_key_lifecycle_3721: {flag} requires a value");
        return Err(2);
    }
    *index += 1;
    Ok(args[*index].clone())
}

fn take_arg(
    args: &[String],
    index: &mut usize,
    flag: &str,
    inline: &Option<String>,
) -> Result<String, i32> {
    match inline {
        Some(value) => Ok(value.clone()),
        None => need_value(args, index, flag),
    }
}

pub fn lifecycle_cli(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("usage: office_key_lifecycle_3721 [--run] [--json] [--report PATH] [--root PATH] [--evidence PATH] [--control PATH] [--write-evidence [PATH]] [--force] [--revision REV] [--dirty true|false] [--allow-stale-evidence]");
        return 0;
    }
    let mut run = false;
    let mut json_output = false;
    let mut report_path: Option<PathBuf> = None;
    let mut root = repo_root();
    let mut evidence: Option<PathBuf> = None;
    let mut control: Option<PathBuf> = None;
    let mut write_evidence: Option<PathBuf> = None;
    let mut force = false;
    let mut revision: Option<String> = None;
    let mut dirty_override: Option<bool> = None;
    let mut allow_stale = false;
    let mut index = 0usize;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        match flag {
            "--run" => run = true,
            "--json" => json_output = true,
            "--force" => force = true,
            "--allow-stale-evidence" => allow_stale = true,
            "--report" => match take_arg(args, &mut index, "--report", &inline) {
                Ok(value) => report_path = Some(PathBuf::from(value)),
                Err(code) => return code,
            },
            "--root" => match take_arg(args, &mut index, "--root", &inline) {
                Ok(value) => root = PathBuf::from(value),
                Err(code) => return code,
            },
            "--evidence" => match take_arg(args, &mut index, "--evidence", &inline) {
                Ok(value) => evidence = Some(PathBuf::from(value)),
                Err(code) => return code,
            },
            "--control" => match take_arg(args, &mut index, "--control", &inline) {
                Ok(value) => control = Some(PathBuf::from(value)),
                Err(code) => return code,
            },
            "--revision" => match take_arg(args, &mut index, "--revision", &inline) {
                Ok(value) => revision = Some(value),
                Err(code) => return code,
            },
            "--dirty" => match take_arg(args, &mut index, "--dirty", &inline) {
                Ok(value) => match value.as_str() {
                    "true" => dirty_override = Some(true),
                    "false" => dirty_override = Some(false),
                    _ => {
                        eprintln!("office_key_lifecycle_3721: --dirty must be true or false");
                        return 2;
                    }
                },
                Err(code) => return code,
            },
            "--write-evidence" => {
                if let Some(value) = inline.as_ref() {
                    write_evidence = Some(PathBuf::from(value.as_str()));
                } else if index + 1 < args.len() && !args[index + 1].starts_with("--") {
                    index += 1;
                    write_evidence = Some(PathBuf::from(args[index].as_str()));
                } else {
                    write_evidence = Some(PathBuf::from(DEFAULT_EVIDENCE));
                }
            }
            other => {
                eprintln!("office_key_lifecycle_3721: unrecognized argument {other}");
                return 2;
            }
        }
        index += 1;
    }
    if write_evidence.is_some() && !run {
        eprintln!("office_key_lifecycle_3721: --write-evidence requires --run");
        return 2;
    }
    let mut build = detect_build(&root);
    if let Some(object) = build.as_object_mut() {
        if let Some(value) = revision {
            object.insert("revision".to_string(), Value::String(value));
        }
        if let Some(value) = dirty_override {
            object.insert("dirty".to_string(), Value::Bool(value));
        }
    }
    let report = match evaluate(
        &root,
        run,
        Some(&build),
        evidence.as_deref(),
        control.as_deref(),
        write_evidence.as_deref(),
        force,
        !allow_stale,
    ) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("office_key_lifecycle_3721: {error}");
            return 2;
        }
    };
    if let Some(report_path) = report_path {
        if let Some(parent) = report_path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!("office_key_lifecycle_3721: {error}");
                    return 2;
                }
            }
        }
        match serde_json::to_string_pretty(&report) {
            Ok(text) => {
                if let Err(error) = fs::write(&report_path, format!("{text}\n")) {
                    eprintln!("office_key_lifecycle_3721: {error}");
                    return 2;
                }
            }
            Err(error) => {
                eprintln!("office_key_lifecycle_3721: {error}");
                return 2;
            }
        }
    }
    if json_output {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("office_key_lifecycle_3721: {error}");
                return 2;
            }
        }
    } else {
        println!("{}", render_text(&report));
    }
    if report.get("result").and_then(Value::as_str) == Some(PASS) {
        0
    } else {
        1
    }
}
