//! Offline corpus cache resolution and combined-case controls (#4246).
//!
//! The manifest pins every input by SHA-256. This module resolves those pins
//! from an explicit local cache (`BOTSAMPLEDOCS_CACHE/<sha256>/<basename>`),
//! then the repository local_path, and fails explicitly when neither is
//! available offline. It also executes the combined DOCX/XLSX/PPTX controls:
//! no-edit green control, allowed-edit green control, and one failing mutation
//! per combined fixture with the exact failing object reported.

use super::super::support::{json_pretty, sha256_hex};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const CACHE_ENV: &str = "BOTSAMPLEDOCS_CACHE";

#[derive(Debug, Clone)]
pub struct ResolvedInput {
    pub path: PathBuf,
    pub source_kind: String,
}

pub(crate) fn get_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

pub(crate) fn read_manifest(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read manifest {}: {}", path.display(), e))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("invalid manifest JSON {}: {}", path.display(), e))
}

fn default_root(manifest_path: &Path) -> PathBuf {
    let parent = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    if parent.file_name().and_then(|n| n.to_str()) == Some("botsampledocs") {
        parent.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
    } else {
        PathBuf::from(".")
    }
}

pub(crate) fn resolve_root(root: Option<&Path>, manifest_path: &Path) -> PathBuf {
    match root {
        Some(path) => path.to_path_buf(),
        None => default_root(manifest_path),
    }
}

pub fn cache_dir_from_env() -> Option<PathBuf> {
    std::env::var_os(CACHE_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn case_local_rel(case: &Value) -> Option<&str> {
    case.get("source")
        .and_then(|source| source.get("local_path"))
        .and_then(|value| value.as_str())
        .or_else(|| case.get("local_path").and_then(|value| value.as_str()))
}

fn case_expected_sha(case: &Value) -> &str {
    let from_source = case
        .get("source")
        .and_then(|source| source.get("sha256"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if !from_source.is_empty() {
        return from_source;
    }
    case.get("sha256").and_then(|value| value.as_str()).unwrap_or("")
}

fn basename_of(rel: &str) -> Option<&str> {
    Path::new(rel).file_name().and_then(|name| name.to_str())
}

/// Resolve and hash-check one pinned case input before any work starts.
pub fn resolve_pinned_input(
    root: &Path,
    case: &Value,
    cache: Option<&Path>,
) -> Result<ResolvedInput, String> {
    let id = get_str(case, "id");
    let label = if id.is_empty() { "<unknown>" } else { id };
    let expected = case_expected_sha(case);
    if expected.is_empty() {
        return Err(format!("missing pinned SHA-256 for {}", label));
    }
    let local_rel = case_local_rel(case);
    let fallback_path = case
        .get("source")
        .and_then(|source| source.get("path"))
        .and_then(|value| value.as_str());
    let basename = local_rel
        .and_then(basename_of)
        .or_else(|| fallback_path.and_then(basename_of));
    let env_cache = cache_dir_from_env();
    let cache_root = cache.or(env_cache.as_deref());
    if let (Some(cache_root), Some(base)) = (cache_root, basename) {
        let cached = cache_root.join(expected).join(base);
        if cached.is_file() {
            let bytes = fs::read(&cached)
                .map_err(|e| format!("cannot read cached fixture {}: {}", cached.display(), e))?;
            let actual = sha256_hex(&bytes);
            if actual != expected {
                return Err(format!(
                    "cache hash mismatch for {}: expected {}, actual {} at {}",
                    label,
                    expected,
                    actual,
                    cached.display()
                ));
            }
            return Ok(ResolvedInput {
                path: cached,
                source_kind: "cache".to_string(),
            });
        }
    }
    if let Some(rel) = local_rel {
        let candidate = root.join(rel);
        if candidate.is_file() {
            let bytes = fs::read(&candidate)
                .map_err(|e| format!("cannot read fixture {}: {}", candidate.display(), e))?;
            let actual = sha256_hex(&bytes);
            if actual != expected {
                return Err(format!(
                    "hash mismatch for {}: expected {}, actual {}",
                    label, expected, actual
                ));
            }
            return Ok(ResolvedInput {
                path: candidate,
                source_kind: "repository".to_string(),
            });
        }
    }
    let repository = case
        .get("source")
        .and_then(|source| source.get("repository"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let revision = case
        .get("source")
        .and_then(|source| source.get("revision"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    Err(format!(
        "missing pinned fixture for {}: not found in {} cache, repository local_path, or source {}/{} (offline fetch unavailable; run prepare-cache first)",
        label, CACHE_ENV, repository, revision
    ))
}

fn pinned_entries(manifest: &Value, errors: &mut Vec<String>) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for key in ["cases", "negative_controls"] {
        let Some(items) = manifest.get(key).and_then(Value::as_array) else {
            if key == "cases" || manifest.get(key).is_some() {
                errors.push(format!("missing or invalid {key} array"));
            }
            continue;
        };
        if key == "cases" && items.is_empty() {
            errors.push("manifest has no cases".to_string());
        }
        for (index, item) in items.iter().enumerate() {
            let id = get_str(item, "id");
            if id.trim().is_empty() || !ids.insert(id) {
                errors.push(format!("{key}[{index}] has a missing or duplicate id: {id}"));
                continue;
            }
            let sha = case_expected_sha(item);
            // Generated negative controls explicitly declare a null local_path.
            if key == "negative_controls" && sha.is_empty()
                && item.pointer("/source/local_path") == Some(&Value::Null)
            {
                continue;
            }
            let Some(rel) = case_local_rel(item).filter(|path| !path.trim().is_empty()) else {
                errors.push(format!("{id}: missing local_path"));
                continue;
            };
            if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                errors.push(format!("{id}: missing or invalid SHA-256"));
                continue;
            }
            out.push((id.to_owned(), sha.to_owned(), rel.to_owned()));
        }
    }
    out
}

pub(crate) fn write_json_report(report: &Value, json_path: Option<&Path>) -> Result<(), String> {
    let text = format!("{}\n", json_pretty(report));
    match json_path {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            fs::write(path, text).map_err(|e| e.to_string())
        }
        None => {
            print!("{}", text);
            Ok(())
        }
    }
}

pub fn run_prepare_cache(
    manifest_arg: Option<&Path>,
    root_arg: Option<&Path>,
    cache_arg: Option<&Path>,
    json_path: Option<&Path>,
) -> i32 {
    let manifest_path = match manifest_arg {
        Some(path) => path,
        None => {
            eprintln!("error: --manifest is required");
            return 2;
        }
    };
    let cache_env = cache_dir_from_env();
    let cache_dir = match cache_arg {
        Some(path) => path.to_path_buf(),
        None => match cache_env {
            Some(path) => path,
            None => {
                eprintln!("error: --cache PATH or {} is required", CACHE_ENV);
                return 2;
            }
        },
    };
    let root = resolve_root(root_arg, manifest_path);
    let manifest = match read_manifest(manifest_path) {
        Ok(manifest) => manifest,
        Err(err) => {
            eprintln!("error: {}", err);
            return 2;
        }
    };
    let mut entries_report: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for (id, expected, rel) in pinned_entries(&manifest, &mut errors) {
        let source_path = root.join(&rel);
        if !source_path.is_file() {
            errors.push(format!(
                "cannot prepare {}: missing local fixture {}",
                id,
                source_path.display()
            ));
            continue;
        }
        let bytes = match fs::read(&source_path) {
            Ok(bytes) => bytes,
            Err(err) => {
                errors.push(format!("cannot read {}: {}", source_path.display(), err));
                continue;
            }
        };
        let actual = sha256_hex(&bytes);
        if actual != expected {
            errors.push(format!(
                "cannot prepare {}: hash mismatch expected {}, actual {}",
                id, expected, actual
            ));
            continue;
        }
        let base = match basename_of(&rel) {
            Some(base) => base,
            None => {
                errors.push(format!("cannot prepare {}: invalid local_path {}", id, rel));
                continue;
            }
        };
        let target = cache_dir.join(&expected).join(base);
        let action = if target.is_file() {
            let existing = fs::read(&target).unwrap_or_default();
            if sha256_hex(&existing) != expected {
                errors.push(format!(
                    "cannot prepare {}: existing cache file {} has wrong hash",
                    id,
                    target.display()
                ));
                continue;
            }
            "already-cached"
        } else {
            if let Some(parent) = target.parent() {
                if let Err(err) = fs::create_dir_all(parent) {
                    errors.push(format!("cannot create cache dir {}: {}", parent.display(), err));
                    continue;
                }
            }
            if let Err(err) = fs::write(&target, &bytes) {
                errors.push(format!("cannot write cache file {}: {}", target.display(), err));
                continue;
            }
            "copied"
        };
        let mut item = Map::new();
        item.insert("id".to_string(), Value::String(id));
        item.insert("sha256".to_string(), Value::String(expected));
        item.insert(
            "source_path".to_string(),
            Value::String(source_path.to_string_lossy().into_owned()),
        );
        item.insert(
            "cache_path".to_string(),
            Value::String(target.to_string_lossy().into_owned()),
        );
        item.insert("action".to_string(), Value::String(action.to_string()));
        entries_report.push(Value::Object(item));
    }
    let ok = errors.is_empty() && !entries_report.is_empty();
    if entries_report.is_empty() && errors.is_empty() {
        errors.push("manifest has no pinned inputs to cache".to_string());
    }
    let mut report = Map::new();
    report.insert(
        "tool".to_string(),
        Value::String("office-fidelity-prepare-cache".to_string()),
    );
    report.insert("schema_version".to_string(), Value::Number(1.into()));
    report.insert("ok".to_string(), Value::Bool(ok));
    report.insert(
        "cache_dir".to_string(),
        Value::String(cache_dir.to_string_lossy().into_owned()),
    );
    report.insert("entries".to_string(), Value::Array(entries_report));
    report.insert(
        "errors".to_string(),
        Value::Array(errors.iter().map(|e| Value::String(e.clone())).collect()),
    );
    if let Err(err) = write_json_report(&Value::Object(report), json_path) {
        eprintln!("error: cannot write report: {}", err);
        return 2;
    }
    if ok { 0 } else { 1 }
}

