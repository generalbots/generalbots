use super::common::{read_abs, regex, root};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub fn attrs_of(tag: &str) -> Result<BTreeMap<String, String>, String> {
    let re = regex(r#"([a-z0-9-]+)="([^"]*)""#)?;
    let mut attrs = BTreeMap::new();
    for caps in re.captures_iter(tag) {
        if let (Some(name), Some(value)) = (caps.get(1), caps.get(2)) {
            attrs.insert(name.as_str().to_string(), value.as_str().to_string());
        }
    }
    Ok(attrs)
}

pub fn tags_in(text: &str) -> Result<Vec<BTreeMap<String, String>>, String> {
    let re = regex(r"<(?:button|a|div|span|input)\b[^>]*>")?;
    let mut out = Vec::new();
    for found in re.find_iter(text) {
        out.push(attrs_of(found.as_str())?);
    }
    Ok(out)
}

pub fn command_tags(text: &str) -> Result<Vec<BTreeMap<String, String>>, String> {
    Ok(tags_in(text)?
        .into_iter()
        .filter(|attrs| attrs.contains_key("data-gb-command"))
        .collect())
}

pub fn keys_in(text: &str) -> Result<BTreeSet<String>, String> {
    let re = regex(
        r#"data-i18n(?:-html|-placeholder|-title|-aria-label|-value|-label)?="([^"]+)""#,
    )?;
    let mut keys = BTreeSet::new();
    for caps in re.captures_iter(text) {
        if let Some(value) = caps.get(1) {
            keys.insert(value.as_str().to_string());
        }
    }
    Ok(keys)
}

pub fn locale_keys(locale: &str) -> Result<BTreeSet<String>, String> {
    let dir = root().join("botlib").join("locales").join(locale);
    let re = regex(r"(?m)^([a-z0-9-]+)\s*=")?;
    let mut keys = BTreeSet::new();
    for entry in fs::read_dir(&dir).map_err(|error| format!("cannot list {}: {error}", dir.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("ftl") {
            continue;
        }
        let text = read_abs(&path)?;
        for caps in re.captures_iter(&text) {
            if let Some(key) = caps.get(1) {
                keys.insert(key.as_str().to_string());
            }
        }
    }
    Ok(keys)
}

pub fn walk_js(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| format!("cannot list {}: {error}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|value| value.path()))
        .collect();
    entries.sort();
    for full in entries {
        let name = full
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if name == "vendor" || name == "node_modules" {
            continue;
        }
        if full.is_dir() {
            out.extend(walk_js(&full)?);
        } else if name.ends_with(".js") {
            out.push(full);
        }
    }
    Ok(out)
}
