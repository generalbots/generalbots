//! Build metadata, rendering and CLI for the #3727 release-readiness report.

pub use super::readiness_eval::evaluate;
use super::codec::normalize_path;
use super::core::sha256_hex;
use super::readiness_manifest::{load_manifest, validate_manifest, PASS};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

static NULL_VALUE: Value = Value::Null;

fn repo_root() -> PathBuf {
    normalize_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn default_manifest() -> PathBuf {
    repo_root().join("ops").join("office-readiness-3727.yaml")
}

fn git_output(root: &Path, args: &[&str]) -> Option<String> {
    match Command::new("git").args(args).current_dir(root).output() {
        Ok(output) => Some(String::from_utf8_lossy(&output.stdout).to_string()),
        Err(_) => None,
    }
}

pub fn build_info(root: &Path) -> Value {
    let revision = match git_output(root, &["rev-parse", "HEAD"]) {
        Some(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                "unknown".to_string()
            } else {
                trimmed.to_string()
            }
        }
        None => "unknown".to_string(),
    };
    let dirty = git_output(root, &["status", "--porcelain"]).map(|text| !text.trim().is_empty());
    serde_json::json!({"revision": revision, "dirty": dirty})
}

pub fn report_manifest(path: &Path) -> Result<Value, String> {
    let root = repo_root();
    let display = match path.strip_prefix(&root) {
        Ok(relative) => relative.to_string_lossy().to_string(),
        Err(_) => path.to_string_lossy().to_string(),
    };
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({
        "path": display,
        "sha256": sha256_hex(&bytes),
    }))
}

fn text_of<'a>(value: Option<&'a Value>, default: &'a str) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Null) | None => default.to_string(),
        Some(other) => other.to_string(),
    }
}

pub fn render_text(report: &Value) -> String {
    let build = match report.get("build") {
        Some(value) => value,
        None => &NULL_VALUE,
    };
    let dirty = match build.get("dirty") {
        Some(Value::Bool(true)) => "dirty",
        _ => "clean",
    };
    let manifest_hash = match report
        .get("manifest")
        .and_then(Value::as_object)
        .and_then(|manifest| manifest.get("sha256"))
        .and_then(Value::as_str)
    {
        Some(hash) => hash.chars().take(16).collect::<String>(),
        None => "?".to_string(),
    };
    let mut lines = vec![
        "Office and SaaS release readiness — #3727".to_string(),
        format!(
            "build: {} ({dirty}) | baseline: {}",
            text_of(build.get("revision"), "unknown"),
            text_of(build.get("baseline_revision"), "?")
        ),
        format!(
            "mode: {} | manifest: {manifest_hash}",
            text_of(report.get("mode"), "?")
        ),
    ];
    if build.get("baseline_drift") == Some(&Value::Bool(true)) {
        lines.push(
            "BASELINE DRIFT: the evaluated build differs from the review baseline in #3727."
                .to_string(),
        );
    }
    lines.push("-".repeat(78));
    if let Some(claims) = report.get("claims").and_then(Value::as_array) {
        for claim in claims {
            let status = claim.get("status").and_then(Value::as_str).unwrap_or("");
            let id = claim.get("id").and_then(Value::as_str).unwrap_or("");
            let title = claim.get("title").and_then(Value::as_str).unwrap_or("");
            lines.push(format!("[{status:<4}] {id} — {title}"));
            if status != PASS {
                lines.push(format!(
                    "        {}",
                    claim.get("detail").and_then(Value::as_str).unwrap_or("")
                ));
            }
        }
    }
    lines.push("-".repeat(78));
    let counts = match report.get("counts") {
        Some(value) => value,
        None => &NULL_VALUE,
    };
    let count = |key: &str| counts.get(key).and_then(Value::as_i64).unwrap_or(0);
    lines.push(format!(
        "SUMMARY: claims={} pass={} fail={} gap={}",
        count("claims"),
        count("PASS"),
        count("FAIL"),
        count("GAP")
    ));
    lines.push(format!(
        "RESULT: {}",
        report.get("result").and_then(Value::as_str).unwrap_or("")
    ));
    if let Some(items) = report.get("fail_list").and_then(Value::as_array) {
        if !items.is_empty() {
            lines.push("FAILS:".to_string());
            for item in items {
                lines.push(format!(
                    "  - {}: {}",
                    item.get("id").and_then(Value::as_str).unwrap_or(""),
                    item.get("detail").and_then(Value::as_str).unwrap_or("")
                ));
            }
        }
    }
    if let Some(items) = report.get("gap_list").and_then(Value::as_array) {
        if !items.is_empty() {
            lines.push("GAPS:".to_string());
            for item in items {
                lines.push(format!(
                    "  - {}: {}",
                    item.get("id").and_then(Value::as_str).unwrap_or(""),
                    item.get("detail").and_then(Value::as_str).unwrap_or("")
                ));
            }
        }
    }
    lines.join("\n")
}

fn need(args: &[String], index: &mut usize, flag: &str, inline: &Option<String>) -> Result<String, i32> {
    if let Some(value) = inline {
        return Ok(value.clone());
    }
    if *index + 1 >= args.len() {
        eprintln!("office-readiness: {flag} requires a value");
        return Err(2);
    }
    *index += 1;
    Ok(args[*index].clone())
}

pub fn cli(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("usage: office_readiness_3727 [--manifest PATH] [--root PATH] [--run] [--json] [--report PATH]");
        return 0;
    }
    let mut manifest_path = default_manifest();
    let mut root = repo_root();
    let mut run = false;
    let mut json_output = false;
    let mut report_path: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name, Some(value.to_string()))
            }
            _ => (raw.as_str(), None),
        };
        match flag {
            "--run" => run = true,
            "--json" => json_output = true,
            "--manifest" => match need(args, &mut index, "--manifest", &inline) {
                Ok(value) => manifest_path = PathBuf::from(value),
                Err(code) => return code,
            },
            "--root" => match need(args, &mut index, "--root", &inline) {
                Ok(value) => root = PathBuf::from(value),
                Err(code) => return code,
            },
            "--report" => match need(args, &mut index, "--report", &inline) {
                Ok(value) => report_path = Some(PathBuf::from(value)),
                Err(code) => return code,
            },
            other => {
                eprintln!("office-readiness: unrecognized argument {other}");
                return 2;
            }
        }
        index += 1;
    }
    let root = normalize_path(&root);
    let manifest = match load_manifest(&manifest_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("office-readiness: unusable manifest: {error}");
            return 2;
        }
    };
    let problems = validate_manifest(&manifest);
    if !problems.is_empty() {
        eprintln!("office-readiness: manifest rejected:");
        for problem in problems {
            eprintln!("  - {problem}");
        }
        return 2;
    }
    let mut report = match evaluate(&manifest, &root, run, None) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("office-readiness: {error}");
            return 2;
        }
    };
    match report_manifest(&manifest_path) {
        Ok(info) => {
            if let Some(object) = report.as_object_mut() {
                object.insert("manifest".to_string(), info);
            }
        }
        Err(error) => {
            eprintln!("office-readiness: {error}");
            return 2;
        }
    }
    if let Some(report_path) = report_path {
        if let Some(parent) = report_path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!("office-readiness: {error}");
                    return 2;
                }
            }
        }
        match serde_json::to_string_pretty(&report) {
            Ok(text) => {
                if let Err(error) = fs::write(&report_path, format!("{text}\n")) {
                    eprintln!("office-readiness: {error}");
                    return 2;
                }
            }
            Err(error) => {
                eprintln!("office-readiness: {error}");
                return 2;
            }
        }
    }
    if json_output {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("office-readiness: {error}");
                return 2;
            }
        }
    } else {
        println!("{}", render_text(&report));
    }
    if report.get("result").and_then(Value::as_str) == Some("RELEASE READY") {
        0
    } else {
        1
    }
}
