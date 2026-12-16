//! Allowlisted execution receipts for the production-readiness report (#4160).
//!
//! A receipt records only allowlisted, redacted execution facts from the
//! data-integrity job (commit, run ID, job conclusion, nonzero counts and
//! separate migration/restore/tenancy results). Raw logs, dump contents,
//! connection strings and tenant rows are rejected, never stored or rendered.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA: &str = "production-readiness-receipt/1";
pub(crate) const CI_CLASS: &str = "ci-job";
pub(crate) const OPERATOR_CLASS: &str = "operator-exercise";

pub struct ReceiptSource {
    pub label: String,
    pub value: Result<Value, String>,
}

pub struct ReceiptContext {
    pub expected_commit: Option<String>,
    pub expected_run_id: Option<String>,
    pub receipts: Vec<ReceiptSource>,
}

impl ReceiptContext {
    pub fn new(
        expected_commit: Option<String>,
        expected_run_id: Option<String>,
        receipts: Vec<ReceiptSource>,
    ) -> Self {
        Self {
            expected_commit,
            expected_run_id,
            receipts,
        }
    }
}

pub struct Counts {
    pub(crate) migrations: i64,
    pub(crate) tables: i64,
    pub(crate) rows: i64,
    pub(crate) tenant_probes: i64,
}

pub struct Results {
    pub(crate) migration: String,
    pub(crate) restore: String,
    pub(crate) tenancy: String,
}

pub struct ReceiptRecord {
    pub(crate) evidence_class: String,
    pub(crate) job: String,
    pub(crate) commit: String,
    pub(crate) run_id: Option<String>,
    pub(crate) job_conclusion: Option<String>,
    pub(crate) counts: Counts,
    pub(crate) results: Results,
    pub(crate) operator: Option<String>,
    pub(crate) quarter: Option<String>,
    pub(crate) completed_at: Option<String>,
    pub(crate) evidence_ref: Option<String>,
}

fn safe_text(text: &str) -> bool {
    if text.len() > 256 || text.contains('\n') || text.contains('\r') || text.contains('\0') {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    for needle in [
        "postgres://",
        "postgresql://",
        "password=",
        "database_url",
        "-----begin",
        "bearer ",
    ] {
        if lower.contains(needle) {
            return false;
        }
    }
    true
}

fn scan_value(value: &Value, depth: usize) -> Result<(), String> {
    if depth > 6 {
        return Err("receipt is nested too deeply".to_string());
    }
    match value {
        Value::String(text) => {
            if !safe_text(text) {
                return Err("contains disallowed sensitive or raw-log content".to_string());
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                scan_value(item, depth + 1)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            for item in map.values() {
                scan_value(item, depth + 1)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn required_str(map: &serde_json::Map<String, Value>, key: &str) -> Result<String, String> {
    match map.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.trim().to_string()),
        Some(Value::String(_)) | None => Err(format!("missing required field `{key}`")),
        _ => Err(format!("field `{key}` must be a string")),
    }
}

fn id_str(map: &serde_json::Map<String, Value>, key: &str) -> Result<String, String> {
    match map.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.trim().to_string()),
        Some(Value::Number(number)) => Ok(number.to_string()),
        _ => Err(format!("missing required `{key}`")),
    }
}

fn required_count(map: &serde_json::Map<String, Value>, key: &str) -> Result<i64, String> {
    match map.get(key) {
        Some(Value::Number(number)) => match number.as_i64() {
            Some(value) if value >= 0 => Ok(value),
            _ => Err(format!("count `{key}` must be a non-negative integer")),
        },
        _ => Err(format!("missing required count `{key}`")),
    }
}

fn result_value(map: &serde_json::Map<String, Value>, key: &str) -> Result<String, String> {
    let text = required_str(map, key)?;
    let lower = text.to_ascii_lowercase();
    if ["pass", "fail", "skipped", "cancelled"].contains(&lower.as_str()) {
        Ok(lower)
    } else {
        Err(format!("result `{key}` has unknown value `{text}`"))
    }
}

pub(crate) fn classify(value: &Value) -> Result<ReceiptRecord, String> {
    let map = match value.as_object() {
        Some(map) => map,
        None => return Err("receipt must be a JSON object".to_string()),
    };
    let schema = required_str(map, "schema")?;
    if schema != SCHEMA {
        return Err(format!("unsupported schema `{schema}`"));
    }
    let evidence_class = required_str(map, "evidence_class")?;
    let allowed: &[&str] = match evidence_class.as_str() {
        CI_CLASS => &[
            "schema",
            "evidence_class",
            "job",
            "commit",
            "run_id",
            "job_conclusion",
            "counts",
            "results",
        ],
        OPERATOR_CLASS => &[
            "schema",
            "evidence_class",
            "job",
            "commit",
            "quarter",
            "operator",
            "completed_at",
            "evidence_ref",
            "counts",
            "results",
        ],
        other => return Err(format!("unknown evidence class `{other}`")),
    };
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for key in keys {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("non-allowlisted field `{key}`"));
        }
    }
    scan_value(value, 0)?;
    let counts_map = match map.get("counts").and_then(Value::as_object) {
        Some(counts) => counts,
        None => return Err("missing required `counts` object".to_string()),
    };
    for key in counts_map.keys() {
        if !["migrations", "tables", "rows", "tenant_probes"].contains(&key.as_str()) {
            return Err(format!("non-allowlisted count field `{key}`"));
        }
    }
    let results_map = match map.get("results").and_then(Value::as_object) {
        Some(results) => results,
        None => return Err("missing required `results` object".to_string()),
    };
    for key in results_map.keys() {
        if !["migration", "restore", "tenancy"].contains(&key.as_str()) {
            return Err(format!("non-allowlisted result field `{key}`"));
        }
    }
    let record = ReceiptRecord {
        evidence_class: evidence_class.clone(),
        job: required_str(map, "job")?,
        commit: required_str(map, "commit")?,
        run_id: if evidence_class == CI_CLASS {
            Some(id_str(map, "run_id")?)
        } else {
            None
        },
        job_conclusion: if evidence_class == CI_CLASS {
            Some(required_str(map, "job_conclusion")?)
        } else {
            None
        },
        counts: Counts {
            migrations: required_count(counts_map, "migrations")?,
            tables: required_count(counts_map, "tables")?,
            rows: required_count(counts_map, "rows")?,
            tenant_probes: required_count(counts_map, "tenant_probes")?,
        },
        results: Results {
            migration: result_value(results_map, "migration")?,
            restore: result_value(results_map, "restore")?,
            tenancy: result_value(results_map, "tenancy")?,
        },
        operator: if evidence_class == OPERATOR_CLASS {
            Some(required_str(map, "operator")?)
        } else {
            None
        },
        quarter: if evidence_class == OPERATOR_CLASS {
            Some(required_str(map, "quarter")?)
        } else {
            None
        },
        completed_at: if evidence_class == OPERATOR_CLASS {
            Some(required_str(map, "completed_at")?)
        } else {
            None
        },
        evidence_ref: if evidence_class == OPERATOR_CLASS {
            Some(required_str(map, "evidence_ref")?)
        } else {
            None
        },
    };
    Ok(record)
}

pub(crate) fn short(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 12 {
        text.to_string()
    } else {
        chars.into_iter().take(12).collect()
    }
}

pub(crate) fn check_commit(context: &ReceiptContext, commit: &str) -> Result<(), String> {
    let expected = match context.expected_commit.as_deref() {
        Some(value) if !value.trim().is_empty() => value.trim(),
        _ => {
            return Err(
                "receipt ignored: current commit unavailable (pass --commit or set GITHUB_SHA)"
                    .to_string(),
            )
        }
    };
    let left = expected.to_ascii_lowercase();
    let right = commit.to_ascii_lowercase();
    if left == right || (right.len() >= 7 && left.starts_with(&right)) {
        Ok(())
    } else {
        Err(format!(
            "receipt ignored: commit mismatch (receipt {} != current {})",
            short(commit),
            short(expected)
        ))
    }
}

pub(crate) fn check_run(context: &ReceiptContext, run_id: &str) -> Result<(), String> {
    let expected = match context.expected_run_id.as_deref() {
        Some(value) if !value.trim().is_empty() => value.trim(),
        _ => {
            return Err(
                "receipt ignored: current run ID unavailable (pass --run-id or set GITHUB_RUN_ID)"
                    .to_string(),
            )
        }
    };
    if expected == run_id.trim() {
        Ok(())
    } else {
        Err(format!(
            "receipt ignored: run ID mismatch (receipt {} != current {})",
            short(run_id),
            short(expected)
        ))
    }
}

pub(crate) fn failed_result_names(results: &Results) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    if results.migration == "fail" {
        names.push("migration");
    }
    if results.restore == "fail" {
        names.push("restore");
    }
    if results.tenancy == "fail" {
        names.push("tenancy");
    }
    names
}

pub(crate) fn unverified_result_names(results: &Results) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    if results.migration != "pass" && results.migration != "fail" {
        names.push("migration");
    }
    if results.restore != "pass" && results.restore != "fail" {
        names.push("restore");
    }
    if results.tenancy != "pass" && results.tenancy != "fail" {
        names.push("tenancy");
    }
    names
}

pub fn load_receipt_files(root: &Path, explicit: &[String]) -> Vec<ReceiptSource> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for item in explicit {
        let candidate = PathBuf::from(item);
        paths.push(if candidate.is_absolute() {
            candidate
        } else {
            root.join(candidate)
        });
    }
    let default_dir = root.join("ops/evidence/production-readiness");
    if default_dir.is_dir() {
        let mut discovered: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = fs::read_dir(&default_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.is_file()
                    && name.ends_with(".json")
                    && !name.contains(".example.")
                {
                    discovered.push(path);
                }
            }
        }
        discovered.sort();
        paths.extend(discovered);
    }
    let mut sources: Vec<ReceiptSource> = Vec::new();
    for path in paths {
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "receipt.json".to_string());
        let value = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => Ok(value),
                Err(error) => Err(format!("invalid JSON: {error}")),
            },
            Err(_) => Err("receipt file is missing or unreadable".to_string()),
        };
        sources.push(ReceiptSource { label, value });
    }
    sources
}
