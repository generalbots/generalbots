//! Flow diagrams derived from the real request path of an app.

use crate::diagrams::Step;
use crate::inventory::{self, Asset};
use crate::paths::{self, to_posix};
use crate::registry;
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub app_id: String,
    pub title: String,
    pub steps: Vec<Step>,
}

const SPECIAL_CHAT: &[(&str, &str)] = &[
    ("Chat modules", "botui/ui/suite/chat/modules/"),
    ("WebSocket handler", "botserver/src/core/bot/ws/handler.rs"),
    ("Response stream", "botserver/src/core/bot/ws/stream.rs"),
    ("Turn pipeline", "botserver/src/core/bot/pipeline/"),
    ("LLM provider", "botserver/crates/botbasic_ai/src/"),
];

const SPECIAL_SOURCES: &[(&str, &str)] = &[
    ("Research page", "botui/ui/suite/research/research.html"),
    ("Drive monitor", "botserver/src/main_module/drive_monitors/"),
    ("Research crate", "botserver/crates/botresearch/src/"),
    ("Search crate", "botserver/crates/botsearch/src/"),
];

fn special_for(app_id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match app_id {
        "chat" => Some(SPECIAL_CHAT),
        "sources" => Some(SPECIAL_SOURCES),
        _ => None,
    }
}

fn rust_files() -> Result<&'static Vec<PathBuf>, String> {
    static FILES: OnceLock<Result<Vec<PathBuf>, String>> = OnceLock::new();
    match FILES.get_or_init(|| {
        let mut out = Vec::new();
        for root in [paths::root().join("botserver").join("src"), paths::crates()] {
            if root.exists() {
                out.extend(paths::walk_ext(&root, "rs"));
            }
        }
        Ok(out)
    }) {
        Ok(files) => Ok(files),
        Err(error) => Err(error.clone()),
    }
}

fn read_lossy(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

fn app_crate(app_id: &str) -> Option<PathBuf> {
    let crates = paths::crates();
    let suffix = app_id.replace('-', "");
    let direct = crates.join(format!("bot{suffix}"));
    if direct.join("src").is_dir() {
        return Some(direct);
    }
    let mut candidates = Vec::new();
    if let Ok(entries) = fs::read_dir(&crates) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .map_or(String::new(), |value| value.to_string_lossy().into_owned());
            if name.starts_with("bot") {
                candidates.push((path, name));
            }
        }
    }
    candidates.sort_by(|left, right| left.0.cmp(&right.0));
    for (candidate, name) in candidates {
        if candidate.join("src").is_dir() {
            let stripped = match name.strip_prefix("bot") {
                Some(rest) => rest.to_owned(),
                None => name.replacen("bot", "", 1),
            };
            if !suffix.is_empty() && stripped.contains(&suffix) {
                return Some(candidate);
            }
        }
    }
    None
}

fn route_score(path: &Path, app_id: &str) -> i32 {
    let text = to_posix(path);
    let name = path
        .file_name()
        .map_or(String::new(), |value| value.to_string_lossy().into_owned());
    if name.contains("_tests.rs") || text.contains("/tests/") {
        return 9;
    }
    if text.contains(&format!("/bot{}/", app_id.replace('-', ""))) {
        return 0;
    }
    if text.contains("main_module/routes/") {
        return 1;
    }
    if name.contains("routes") || name.contains("router") {
        return 2;
    }
    if name == "lib.rs" {
        return 3;
    }
    if text.contains("endpoint_inventory")
        || text.contains("api_catalog")
        || text.contains("commands")
    {
        return 6;
    }
    4
}

fn best_route_file(prefix: &str, app_id: &str) -> Result<Option<PathBuf>, String> {
    static CACHE: OnceLock<Mutex<HashMap<(String, String), Option<PathBuf>>>> = OnceLock::new();
    let key = (prefix.to_owned(), app_id.to_owned());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = match cache.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        if let Some(found) = guard.get(&key) {
            return Ok(found.clone());
        }
    }
    let needle = format!("\"{prefix}");
    let mut hits: Vec<PathBuf> = Vec::new();
    for path in rust_files()? {
        if read_lossy(path).contains(&needle) {
            hits.push(path.clone());
        }
    }
    hits.sort_by(|left, right| {
        let left_key = (route_score(left, app_id), to_posix(left));
        let right_key = (route_score(right, app_id), to_posix(right));
        left_key.cmp(&right_key)
    });
    let found = hits.first().cloned();
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    };
    guard.insert(key, found.clone());
    Ok(found)
}

fn crate_of(path: &Path) -> Option<PathBuf> {
    let crates = paths::crates();
    for parent in path.ancestors().skip(1) {
        if parent.parent() == Some(crates.as_path()) {
            return Some(parent.to_path_buf());
        }
    }
    None
}

fn client_module(app_id: &str) -> Option<String> {
    let directory = paths::suite_ui().join(app_id);
    if !directory.is_dir() {
        return None;
    }
    let candidates = [
        directory.join(format!("{app_id}.js")),
        directory.join(format!("{app_id}-inline.js")),
    ];
    for candidate in candidates {
        if candidate.exists() {
            return Some(paths::rel(&candidate));
        }
    }
    let modules = directory.join("modules");
    let mut module_files: Vec<PathBuf> = match fs::read_dir(&modules) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file() && path.extension().and_then(|value| value.to_str()) == Some("js")
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    module_files.sort();
    if let Some(first) = module_files.first() {
        return Some(paths::rel(first));
    }
    let mut direct: Vec<PathBuf> = match fs::read_dir(&directory) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file() && path.extension().and_then(|value| value.to_str()) == Some("js")
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    direct.sort();
    direct.first().map(|path| paths::rel(path))
}

fn schema_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| Regex::new(r"botschema::([a-z_]+)").map_err(|error| error.to_string())) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn storage(crate_path: Option<&PathBuf>) -> Result<Option<String>, String> {
    let crate_path = match crate_path {
        Some(path) => path,
        None => return Ok(None),
    };
    let schema = schema_re()?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for path in paths::walk_ext(&crate_path.join("src"), "rs") {
        let text = read_lossy(&path);
        for caps in schema.captures_iter(&text) {
            let table = caps.get(1).map_or("", |m| m.as_str()).to_owned();
            *counts.entry(table).or_insert(0) += 1;
        }
    }
    let crate_name = crate_path
        .file_name()
        .map_or(String::new(), |value| value.to_string_lossy().into_owned());
    if !counts.is_empty() {
        let stem = crate_name.strip_prefix("bot").unwrap_or(&crate_name);
        let mut named: Vec<&String> = counts
            .keys()
            .filter(|table| !stem.is_empty() && table.contains(stem))
            .collect();
        if named.is_empty() {
            named = counts.keys().collect();
        }
        named.sort();
        let mut best: Option<&String> = None;
        let mut best_count = 0usize;
        for table in named {
            let count = counts.get(table).copied().unwrap_or(0);
            if best.is_none() || count > best_count {
                best = Some(table);
                best_count = count;
            }
        }
        if let Some(table) = best {
            return Ok(Some(format!("botschema::{table}")));
        }
    }
    for path in paths::walk_ext(&crate_path.join("src"), "rs") {
        if read_lossy(&path).contains("secret/gbo") {
            return Ok(Some("Vault secret/gbo".to_owned()));
        }
    }
    Ok(Some(crate_name))
}

fn relative(path: &Path) -> String {
    match path.strip_prefix(paths::root()) {
        Ok(rest) => to_posix(rest),
        Err(_) => to_posix(path),
    }
}

pub fn flow_for(app_id: &str) -> Result<Flow, String> {
    let assets = inventory::assets()?;
    let asset: &Asset = match assets
        .iter()
        .find(|item| item.app_id.as_str() == app_id && item.kind == "flow")
    {
        Some(asset) => asset,
        None => return Err(format!("flow {app_id}: no flow asset found")),
    };
    let apps = registry::apps()?;
    let app = apps.get(app_id);
    let mut steps: Vec<Step> = Vec::new();
    if let Some(special) = special_for(app_id) {
        for (index, (label, relative_path)) in special.iter().enumerate() {
            if !paths::root().join(*relative_path).exists() {
                return Err(format!(
                    "flow {app_id}: stage {} points at a missing path: {relative_path}",
                    index + 1
                ));
            }
            steps.push(Step {
                label: (*label).to_owned(),
                detail: (*relative_path).to_owned(),
            });
        }
    } else {
        let page = match asset.sources.first() {
            Some(page) => page.clone(),
            None => String::new(),
        };
        if page.is_empty() {
            return Err(format!("flow {app_id}: no app page found"));
        }
        steps.push(Step {
            label: "App page".to_owned(),
            detail: page,
        });
        if let Some(module) = client_module(app_id) {
            steps.push(Step {
                label: "Client module".to_owned(),
                detail: module,
            });
        }
        let prefixes = registry::endpoint_prefixes()?;
        let prefix = prefixes
            .iter()
            .find(|item| item.1.as_str() == app_id)
            .map(|item| item.0.clone());
        let handler = match &prefix {
            Some(prefix) => best_route_file(prefix, app_id)?,
            None => None,
        };
        let mut crate_path = app_crate(app_id);
        if let Some(handler_path) = &handler {
            let prefix_text = prefix.as_deref().unwrap_or("");
            steps.push(Step {
                label: format!("{prefix_text}  *"),
                detail: relative(handler_path),
            });
            if let Some(found) = crate_of(handler_path) {
                crate_path = Some(found);
            }
        } else if let Some(crate_found) = &crate_path {
            let name = crate_found
                .file_name()
                .map_or(String::new(), |value| value.to_string_lossy().into_owned());
            steps.push(Step {
                label: name,
                detail: relative(crate_found),
            });
        } else {
            return Err(format!("flow {app_id}: no REST prefix and no owning crate"));
        }
        let stored = storage(crate_path.as_ref())?;
        let crate_name = crate_path.as_ref().map_or(String::new(), |path| {
            path.file_name()
                .map_or(String::new(), |value| value.to_string_lossy().into_owned())
        });
        if let Some(stored) = stored {
            if stored != crate_name {
                steps.push(Step {
                    label: stored,
                    detail: crate_path.as_ref().map_or(String::new(), |path| relative(path)),
                });
            }
        }
    }
    let title = app.map_or(asset.title.clone(), |app| app.title.clone());
    Ok(Flow {
        app_id: app_id.to_owned(),
        title: format!("{title} flow"),
        steps,
    })
}

pub fn flows() -> Result<Vec<Flow>, String> {
    let assets = inventory::assets()?;
    let mut out = Vec::new();
    for asset in assets {
        if asset.kind == "flow" {
            out.push(flow_for(&asset.app_id)?);
        }
    }
    Ok(out)
}
