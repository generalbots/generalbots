//! Candidate-derived inventory from Cargo workspace members and app registry.

use super::constants::{validate_revision, APP_ENTRY_DIR, APP_REGISTRY, WORKSPACE_MANIFEST};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct AppOwnership {
    pub owner: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct Derived {
    pub packages: BTreeSet<String>,
    pub apps: BTreeMap<String, AppOwnership>,
}

fn parse_workspace_members(root: &Path) -> Result<BTreeSet<String>, String> {
    let path = root.join(WORKSPACE_MANIFEST);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document: toml::Value = toml::from_str(&text)
        .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
    let members = document
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or_else(|| format!("{} has no workspace.members array", path.display()))?;
    let mut packages = BTreeSet::new();
    for item in members {
        let member = item
            .as_str()
            .ok_or_else(|| "workspace.members entries must be strings".to_string())?;
        if member.trim().is_empty() {
            return Err("workspace.members has an empty member path".to_string());
        }
        let manifest_path = root.join(member).join("Cargo.toml");
        let manifest_text = fs::read_to_string(&manifest_path).map_err(|error| {
            format!("workspace member `{member}` has no readable Cargo.toml: {error}")
        })?;
        let manifest: toml::Value = toml::from_str(&manifest_text)
            .map_err(|error| format!("cannot parse {}: {error}", manifest_path.display()))?;
        let raw_id = manifest
            .get("package")
            .and_then(toml::Value::as_table)
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
            .ok_or_else(|| {
                format!(
                    "workspace member `{member}` Cargo.toml has no package.name"
                )
            })?;
        let id = raw_id.trim();
        if id.is_empty() || id.chars().any(|ch| ch.is_whitespace()) {
            return Err(format!(
                "workspace member `{member}` has an invalid package name `{raw_id}`"
            ));
        }
        if !packages.insert(id.to_string()) {
            return Err(format!("duplicate workspace package id `{id}`"));
        }
    }
    if packages.is_empty() {
        return Err("workspace.members is empty".to_string());
    }
    Ok(packages)
}

fn parse_ownership(text: &str) -> Result<BTreeMap<String, AppOwnership>, String> {
    let mut apps = BTreeMap::new();
    let mut in_table = false;
    let mut found_table = false;
    let mut closed = false;
    for (line_number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if !in_table {
            if line.starts_with("pub const OWNERSHIP:") {
                in_table = true;
                found_table = true;
            }
            continue;
        }
        if line.starts_with("];") {
            closed = true;
            break;
        }
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let Some(rest) = line.strip_prefix("(\"") else {
            return Err(format!(
                "unexpected ownership table line at {}:{}",
                APP_REGISTRY,
                line_number + 1
            ));
        };
        let Some((id, after_id)) = rest.split_once("\", \"") else {
            return Err(format!(
                "cannot parse ownership row at {}:{}",
                APP_REGISTRY,
                line_number + 1
            ));
        };
        let Some((owner, after_owner)) = after_id.split_once("\", AppStatus::") else {
            return Err(format!(
                "cannot parse ownership row at {}:{}",
                APP_REGISTRY,
                line_number + 1
            ));
        };
        let Some((status_raw, tail)) = after_owner.trim().split_once(')') else {
            return Err(format!(
                "cannot parse ownership row at {}:{}",
                APP_REGISTRY,
                line_number + 1
            ));
        };
        if tail.trim() != "," {
            return Err(format!(
                "unexpected ownership row terminator `{}` at {}:{}",
                tail.trim(),
                APP_REGISTRY,
                line_number + 1
            ));
        }
        let status = match status_raw.trim() {
            "Supported" => "supported",
            "Preview" => "preview",
            "Hidden" => "hidden",
            "Deprecated" => "deprecated",
            other => {
                return Err(format!(
                    "unknown app status `{other}` at {}:{}",
                    APP_REGISTRY,
                    line_number + 1
                ))
            }
        };
        if id.trim().is_empty() || owner.trim().is_empty() {
            return Err(format!(
                "empty app id or owner at {}:{}",
                APP_REGISTRY,
                line_number + 1
            ));
        }
        if apps.contains_key(id) {
            return Err(format!("duplicate ownership row for app `{id}`"));
        }
        apps.insert(
            id.to_string(),
            AppOwnership {
                owner: owner.to_string(),
                status: status.to_string(),
            },
        );
    }
    if !found_table || apps.is_empty() {
        return Err(format!("{} has no non-empty OWNERSHIP table", APP_REGISTRY));
    }
    if !closed {
        return Err(format!(
            "{} OWNERSHIP table is not terminated with `];`",
            APP_REGISTRY
        ));
    }
    Ok(apps)
}

fn parse_registry_entry_ids(root: &Path) -> Result<BTreeSet<String>, String> {
    let directory = root.join(APP_ENTRY_DIR);
    let reader = fs::read_dir(&directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in reader {
        let entry = entry.map_err(|error| format!("cannot read registry entry: {error}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if name.starts_with("entries") && name.ends_with(".rs") {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("{APP_ENTRY_DIR} has no entries*.rs files"));
    }
    let mut ids = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        for (line_number, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let mut rest = line;
            while let Some(position) = rest.find("id: \"") {
                let boundary_ok = if position == 0 {
                    true
                } else {
                    match rest.as_bytes().get(position - 1) {
                        Some(byte) => !byte.is_ascii_alphanumeric() && *byte != b'_',
                        None => false,
                    }
                };
                let after_prefix = match rest.get(position + 5..) {
                    Some(tail) => tail,
                    None => break,
                };
                if !boundary_ok {
                    rest = after_prefix;
                    continue;
                }
                let Some((id, after_id)) = after_prefix.split_once('"') else {
                    return Err(format!(
                        "cannot parse registry app id at {}:{}",
                        file.display(),
                        line_number + 1
                    ));
                };
                if id.is_empty() || id.chars().any(|ch| ch.is_whitespace()) {
                    return Err(format!(
                        "invalid registry app id `{id}` at {}:{}",
                        file.display(),
                        line_number + 1
                    ));
                }
                if !ids.insert(id.to_string()) {
                    return Err(format!(
                        "duplicate registry app id `{id}` at {}:{}",
                        file.display(),
                        line_number + 1
                    ));
                }
                let consumed = after_prefix.len() - after_id.len();
                let advance = position + 5 + consumed;
                rest = match rest.get(advance..) {
                    Some(tail) => tail,
                    None => break,
                };
            }
        }
    }
    if ids.is_empty() {
        return Err(format!("{APP_ENTRY_DIR} entries*.rs has no id fields"));
    }
    Ok(ids)
}

pub fn derive_inventory(root: &Path) -> Result<Derived, String> {
    let packages = parse_workspace_members(root)?;
    let ownership_path = root.join(APP_REGISTRY);
    let ownership_text = fs::read_to_string(&ownership_path)
        .map_err(|error| format!("cannot read {}: {error}", ownership_path.display()))?;
    let apps = parse_ownership(&ownership_text)?;
    let entry_ids = parse_registry_entry_ids(root)?;
    let ownership_ids: BTreeSet<String> = apps.keys().cloned().collect();
    let missing: Vec<String> = ownership_ids.difference(&entry_ids).cloned().collect();
    let extra: Vec<String> = entry_ids.difference(&ownership_ids).cloned().collect();
    if !missing.is_empty() {
        return Err(format!(
            "OWNERSHIP names apps missing from registry entries: {}",
            missing.join(", ")
        ));
    }
    if !extra.is_empty() {
        return Err(format!(
            "app registry entries missing from OWNERSHIP: {}",
            extra.join(", ")
        ));
    }
    Ok(Derived { packages, apps })
}

pub fn load_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read inventory {}: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("inventory {} is not valid JSON: {error}", path.display()))
}

pub fn resolve_revision(root: &Path, explicit: Option<&str>) -> Result<String, String> {
    if let Some(value) = explicit {
        return validate_revision(value)
            .ok_or_else(|| format!("--revision `{value}` must be 40 hex characters"));
    }
    if let Ok(value) = env::var("GITHUB_SHA") {
        if !value.trim().is_empty() {
            return validate_revision(&value)
                .ok_or_else(|| "GITHUB_SHA must be a 40-character hex commit".to_string());
        }
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output();
    match output {
        Ok(result) if result.status.success() => {
            let text = String::from_utf8_lossy(&result.stdout);
            validate_revision(&text)
                .ok_or_else(|| "git rev-parse HEAD did not return a 40-character commit".to_string())
        }
        Ok(_) => Err(
            "cannot determine candidate revision with git; pass --revision or set GITHUB_SHA"
                .to_string(),
        ),
        Err(error) => Err(format!(
            "cannot determine candidate revision ({error}); pass --revision or set GITHUB_SHA"
        )),
    }
}

#[cfg(test)]
#[path = "derive_tests.rs"]
mod tests;
