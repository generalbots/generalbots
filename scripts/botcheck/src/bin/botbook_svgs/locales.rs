//! English catalog values (the only source of UI labels).

use crate::paths;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::OnceLock;

fn key_re() -> Result<Regex, String> {
    Regex::new(r"^([A-Za-z0-9-]+)\s*=\s*(.*)$").map_err(|error| error.to_string())
}

fn load_catalog() -> Result<BTreeMap<String, String>, String> {
    let mut files = Vec::new();
    let entries = match fs::read_dir(paths::locales()) {
        Ok(entries) => entries,
        Err(error) => {
            return Err(format!(
                "locales: cannot read {}: {error}",
                paths::to_posix(&paths::locales())
            ))
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) == Some("ftl") {
            files.push(path);
        }
    }
    files.sort();
    let re = key_re()?;
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for path in files {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => return Err(format!("locales: {}: {error}", path.display())),
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut key: Option<String> = None;
        let mut parts: Vec<String> = Vec::new();
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            if line.chars().next().is_some_and(|c| c.is_whitespace()) && key.is_some() {
                parts.push(line.trim().to_owned());
                continue;
            }
            if let Some(current) = key.take() {
                values
                    .entry(current)
                    .or_insert_with(|| parts.join(" ").trim().to_owned());
            }
            if let Some(caps) = re.captures(line) {
                key = caps.get(1).map(|m| m.as_str().to_owned());
                parts = vec![caps.get(2).map_or("", |m| m.as_str()).trim().to_owned()];
            } else {
                key = None;
                parts = Vec::new();
            }
        }
        if let Some(current) = key {
            values
                .entry(current)
                .or_insert_with(|| parts.join(" ").trim().to_owned());
        }
    }
    if values.is_empty() {
        return Err("locales: no catalog entries parsed from botlib/locales/en".to_owned());
    }
    Ok(values)
}

pub fn catalog() -> Result<&'static BTreeMap<String, String>, String> {
    static CATALOG: OnceLock<Result<BTreeMap<String, String>, String>> = OnceLock::new();
    match CATALOG.get_or_init(load_catalog) {
        Ok(values) => Ok(values),
        Err(error) => Err(error.clone()),
    }
}

fn values_set() -> Result<&'static BTreeSet<String>, String> {
    static VALUES: OnceLock<Result<BTreeSet<String>, String>> = OnceLock::new();
    match VALUES.get_or_init(|| {
        let mut set = BTreeSet::new();
        for value in catalog()?.values() {
            let normalized = paths::collapse(value);
            if !normalized.is_empty() {
                set.insert(normalized);
            }
        }
        Ok(set)
    }) {
        Ok(values) => Ok(values),
        Err(error) => Err(error.clone()),
    }
}

pub fn label_values() -> Result<&'static BTreeSet<String>, String> {
    values_set()
}

pub fn label(key: Option<&str>) -> Result<Option<String>, String> {
    let key = match key {
        Some(key) if !key.is_empty() => key,
        _ => return Ok(None),
    };
    let catalog = catalog()?;
    let value = match catalog.get(key) {
        Some(value) => value,
        None => return Ok(None),
    };
    let placeholder = Regex::new(r"\{[^}]*\}").map_err(|error| error.to_string())?;
    let stripped = placeholder.replace_all(value, "");
    let normalized = paths::collapse(&stripped);
    if normalized.is_empty() {
        Ok(None)
    } else {
        Ok(Some(normalized))
    }
}
