//! Authorities read as data: the app registry and the endpoint-prefix map.

use crate::paths;
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub title: String,
    pub category: String,
    pub color: String,
    pub url: String,
    pub description: String,
    pub kind: String,
}

fn balanced(text: &str, start: usize) -> String {
    let mut depth = 0usize;
    for (offset, ch) in text[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let end = start + offset;
                    return text[start + 1..end].to_owned();
                }
            }
            _ => {}
        }
    }
    String::new()
}

fn specs(text: &str) -> Result<Vec<(String, String)>, String> {
    let open = Regex::new(r"AppSpec\s*\{").map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for matched in open.find_iter(text) {
        let brace = match text[matched.start()..].find('{') {
            Some(offset) => matched.start() + offset,
            None => continue,
        };
        let prefix: String = text[..matched.start()]
            .chars()
            .rev()
            .take(40)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let kind = if prefix.contains("widget_app") {
            "widget"
        } else {
            "app"
        };
        out.push((kind.to_owned(), balanced(text, brace)));
    }
    Ok(out)
}

fn field_re(name: &str) -> Result<Regex, String> {
    let pattern = match name {
        "id" => r#"\bid:\s*"([^"]+)""#,
        "title" => r#"\btitle:\s*"([^"]+)""#,
        "category" => r#"\bcategory:\s*"([^"]+)""#,
        "color" => r#"\bcolor:\s*"([^"]+)""#,
        "url" => r#"\burl:\s*"([^"]+)""#,
        "description" => r#"\bdescription:\s*"([^"]+)""#,
        _ => return Err(format!("registry: unknown field {name}")),
    };
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn python_repr_prefix(text: &str) -> String {
    let clipped: String = text.chars().take(60).collect();
    let escaped = clipped.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

fn load_apps() -> Result<BTreeMap<String, App>, String> {
    let fields = [
        ("id", field_re("id")?),
        ("title", field_re("title")?),
        ("category", field_re("category")?),
        ("color", field_re("color")?),
        ("url", field_re("url")?),
        ("description", field_re("description")?),
    ];
    let mut found: BTreeMap<String, App> = BTreeMap::new();
    let mut parsed = 0usize;
    for source in ["entries.rs", "entries_extra.rs"] {
        let path = paths::registry().join(source);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("registry: {}: {error}", paths::to_posix(&path)))?;
        for (kind, body) in specs(&text)? {
            parsed += 1;
            let mut values: BTreeMap<String, String> = BTreeMap::new();
            for (name, re) in &fields {
                match re.captures(&body) {
                    Some(caps) => {
                        let value = caps.get(1).map_or("", |m| m.as_str()).to_owned();
                        values.insert((*name).to_owned(), value);
                    }
                    None => {
                        return Err(format!(
                            "{source}: an AppSpec block is missing a field: {}",
                            python_repr_prefix(&body)
                        ))
                    }
                }
            }
            let value = |key: &str| -> Result<String, String> {
                values
                    .get(key)
                    .cloned()
                    .ok_or_else(|| format!("registry: missing field {key}"))
            };
            let app = App {
                id: value("id")?,
                title: value("title")?,
                category: value("category")?,
                color: value("color")?,
                url: value("url")?,
                description: value("description")?,
                kind,
            };
            found.insert(app.id.clone(), app);
        }
    }
    if found.is_empty() {
        return Err("registry: no AppSpec entries parsed".to_owned());
    }
    if parsed != found.len() {
        return Err(format!(
            "registry: {parsed} AppSpec blocks but {} distinct ids",
            found.len()
        ));
    }
    Ok(found)
}

pub fn apps() -> Result<&'static BTreeMap<String, App>, String> {
    static APPS: OnceLock<Result<BTreeMap<String, App>, String>> = OnceLock::new();
    match APPS.get_or_init(load_apps) {
        Ok(apps) => Ok(apps),
        Err(error) => Err(error.clone()),
    }
}

fn load_categories() -> Result<BTreeMap<String, String>, String> {
    let path = paths::registry().join("mod.rs");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("registry: {}: {error}", paths::to_posix(&path)))?;
    let block_re = Regex::new(r"(?s)pub const CATEGORIES[^=]*=\s*&\[(.*?)\];")
        .map_err(|error| error.to_string())?;
    let caps = match block_re.captures(&text) {
        Some(caps) => caps,
        None => return Err("registry: CATEGORIES not found in mod.rs".to_owned()),
    };
    let body = caps.get(1).map_or("", |m| m.as_str());
    let pair_re = Regex::new(r#"\("([^"]+)",\s*"([^"]+)"\)"#).map_err(|error| error.to_string())?;
    let mut out = BTreeMap::new();
    for pair in pair_re.captures_iter(body) {
        let key = pair.get(1).map_or("", |m| m.as_str()).to_owned();
        let label = pair.get(2).map_or("", |m| m.as_str()).to_owned();
        out.insert(key, label);
    }
    Ok(out)
}

pub fn categories() -> Result<&'static BTreeMap<String, String>, String> {
    static CATEGORIES: OnceLock<Result<BTreeMap<String, String>, String>> = OnceLock::new();
    match CATEGORIES.get_or_init(load_categories) {
        Ok(categories) => Ok(categories),
        Err(error) => Err(error.clone()),
    }
}

fn load_endpoint_prefixes() -> Result<Vec<(String, String)>, String> {
    let path = paths::prefix_map();
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("registry: {}: {error}", paths::to_posix(&path)))?;
    let block_re = Regex::new(r"(?s)ENDPOINT_PREFIX_APPS[^=]*=\s*&\[(.*?)\n\];")
        .map_err(|error| error.to_string())?;
    let caps = match block_re.captures(&text) {
        Some(caps) => caps,
        None => return Err("endpoint_prefix_map.rs: ENDPOINT_PREFIX_APPS not found".to_owned()),
    };
    let body = caps.get(1).map_or("", |m| m.as_str());
    let pair_re = Regex::new(r#"\("([^"]+)",\s*"([^"]+)"\)"#).map_err(|error| error.to_string())?;
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in pair_re.captures_iter(body) {
        let prefix = pair.get(1).map_or("", |m| m.as_str()).to_owned();
        let app = pair.get(2).map_or("", |m| m.as_str()).to_owned();
        let mut updated = false;
        for item in out.iter_mut() {
            if item.0.as_str() == prefix.as_str() {
                item.1 = app.clone();
                updated = true;
                break;
            }
        }
        if !updated {
            out.push((prefix, app));
        }
    }
    Ok(out)
}

pub fn endpoint_prefixes() -> Result<Vec<(String, String)>, String> {
    static PREFIXES: OnceLock<Result<Vec<(String, String)>, String>> = OnceLock::new();
    match PREFIXES.get_or_init(load_endpoint_prefixes) {
        Ok(prefixes) => Ok(prefixes.clone()),
        Err(error) => Err(error.clone()),
    }
}

// Kept for parity with the Python authority module; callers can resolve a
// registry URL to a suite page path.
pub fn page_for(app_id: &str) -> Result<Option<String>, String> {
    let apps = apps()?;
    let app = match apps.get(app_id) {
        Some(app) => app,
        None => return Ok(None),
    };
    let path = app.url.split('?').next().unwrap_or("");
    if let Some(rest) = path.strip_prefix("/suite/") {
        Ok(Some(rest.to_owned()))
    } else {
        Ok(None)
    }
}
