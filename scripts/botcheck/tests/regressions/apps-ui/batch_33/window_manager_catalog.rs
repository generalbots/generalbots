//! Port of the catalog/compatibility half of
//! `botui/ui/suite/tests/issue_3555_offline.js`.

use crate::batch_33::common::read_suite;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const REGISTRY: &str = "js/window-manager/01_registry.js";
const COMPAT: &str = "js/window-manager/01b_compat.js";

fn ids_in(text: &str) -> Vec<String> {
    let re = Regex::new(r#"id:\s*"([^"]+)""#).ok();
    let mut ids = Vec::new();
    if let Some(re) = re {
        for caps in re.captures_iter(text) {
            if let Some(id) = caps.get(1) {
                ids.push(id.as_str().to_string());
            }
        }
    }
    ids
}

fn registry_block() -> String {
    let text = read_suite(REGISTRY);
    let start = text.find("const APPS_REGISTRY = [").unwrap_or(0);
    assert!(
        text.contains("const APPS_REGISTRY = ["),
        "APPS_REGISTRY not found in {REGISTRY}"
    );
    let end = text[start..]
        .find("\n];")
        .map(|offset| start + offset)
        .unwrap_or(text.len());
    assert!(end > start, "APPS_REGISTRY array not closed in {REGISTRY}");
    text[start..end].to_string()
}

fn product_list(text: &str, key: &str) -> Vec<String> {
    let pattern = format!(r"(?m)^{key}=(.*)$");
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    match re.captures(text) {
        Some(caps) => caps
            .get(1)
            .map(|m| {
                m.as_str()
                    .split(',')
                    .map(|part| part.trim().to_string())
                    .filter(|part| !part.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

fn block_between(text: &str, start: &str, end: &str) -> String {
    let from = match text.find(start) {
        Some(index) => index + start.len(),
        None => return String::new(),
    };
    let rest = &text[from..];
    let to = rest.find(end).unwrap_or(rest.len());
    rest[..to].to_string()
}

#[derive(Clone)]
struct HostRoute {
    app: Option<String>,
    url: Option<String>,
    params: BTreeMap<String, String>,
}

#[derive(Clone)]
struct RegistryApp {
    id: String,
    title: String,
    hx_get: Option<String>,
    has_icon: bool,
    admin: bool,
    internal: bool,
}

fn parse_registry_apps() -> Vec<RegistryApp> {
    let block = registry_block();
    let field = |line: &str, name: &str| -> Option<String> {
        let pattern = format!(r#"{name}:\s*"([^"]*)""#);
        Regex::new(&pattern)
            .ok()
            .and_then(|re| re.captures(line))
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
    };
    let mut apps = Vec::new();
    for line in block.lines() {
        if !line.contains("id:") || !line.contains("{ id:") {
            continue;
        }
        let id = match field(line, "id") {
            Some(id) => id,
            None => continue,
        };
        apps.push(RegistryApp {
            id,
            title: field(line, "title").unwrap_or_default(),
            hx_get: field(line, "hxGet"),
            has_icon: line.contains("icon:"),
            admin: line.contains("admin: true"),
            internal: line.contains("internal: true"),
        });
    }
    apps
}

fn parse_host_routes() -> BTreeMap<String, HostRoute> {
    let text = read_suite(COMPAT);
    let block = block_between(&text, "var HOST_ONLY_ROUTES = {", "};");
    let line_re = Regex::new(r#"(?m)^\s*([A-Za-z_]\w*)\s*:\s*\{(.*)\},?\s*$"#).ok();
    let app_re = Regex::new(r#"app\s*:\s*"([^"]+)""#).ok();
    let url_re = Regex::new(r#"url\s*:\s*"([^"]+)""#).ok();
    let params_re = Regex::new(r#"params\s*:\s*\{([^}]*)\}"#).ok();
    let pair_re = Regex::new(r#"(\w+)\s*:\s*"([^"]+)""#).ok();
    let mut routes = BTreeMap::new();
    if let Some(line_re) = line_re {
        for caps in line_re.captures_iter(&block) {
            let name = caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
            let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let app = app_re
                .as_ref()
                .and_then(|re| re.captures(inner))
                .and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
            let url = url_re
                .as_ref()
                .and_then(|re| re.captures(inner))
                .and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
            let mut params = BTreeMap::new();
            if let (Some(params_re), Some(pair_re)) = (&params_re, &pair_re) {
                if let Some(pcaps) = params_re.captures(inner) {
                    let ptext = pcaps.get(1).map(|m| m.as_str()).unwrap_or("");
                    for pair in pair_re.captures_iter(ptext) {
                        if let (Some(k), Some(v)) = (pair.get(1), pair.get(2)) {
                            params.insert(k.as_str().to_string(), v.as_str().to_string());
                        }
                    }
                }
            }
            routes.insert(name, HostRoute { app, url, params });
        }
    }
    routes
}

struct Compat {
    registry_ids: BTreeSet<String>,
    apps: Vec<RegistryApp>,
    host_only: BTreeMap<String, HostRoute>,
    core: BTreeSet<String>,
    unmatched: Vec<String>,
}

impl Compat {
    fn load() -> Self {
        let registry_text = read_suite(REGISTRY);
        let apps = parse_registry_apps();
        let registry_ids: BTreeSet<String> = ids_in(&registry_block()).into_iter().collect();
        assert!(!registry_text.contains(concat!("APP_", "ALIASES")));
        assert!(!registry_text.contains(concat!("APP_", "ALIAS_PARAMS")));
        assert!(!registry_text.contains(concat!("PIN_", "ALIASES")));
        assert!(!registry_text.contains(concat!("REMOVED_", "APPS")));
        let host_only = parse_host_routes();
        let mut core = BTreeSet::new();
        for id in ["about", "auth", "settings"] {
            core.insert(id.to_string());
        }
        Self {
            registry_ids,
            apps,
            host_only,
            core,
            unmatched: Vec::new(),
        }
    }

    fn report_unmatched(&mut self, app_id: &str, surface: &str) {
        let key = if surface.is_empty() {
            app_id.to_string()
        } else {
            format!("{surface}:{app_id}")
        };
        if !self.unmatched.contains(&key) {
            self.unmatched.push(key);
        }
    }

    fn unmatched_app_ids(&self) -> Vec<String> {
        self.unmatched.clone()
    }

    fn resolve_app_id(
        &mut self,
        app_id: &str,
        params: &BTreeMap<String, String>,
        surface: &str,
    ) -> Resolved {
        let raw = app_id.trim().to_string();
        if raw.is_empty() {
            self.report_unmatched("", surface);
            return Resolved::unknown(String::new(), String::new(), params.clone());
        }
        if let Some(route) = self.host_only.get(&raw).cloned() {
            let mut merged = route.params.clone();
            for (key, value) in params {
                merged.insert(key.clone(), value.clone());
            }
            if let Some(app) = route.app {
                return Resolved {
                    id: app,
                    params: merged,
                    status: "host-only".to_string(),
                    from: raw,
                    url: None,
                };
            }
            return Resolved {
                id: raw.clone(),
                params: merged,
                status: "host-only".to_string(),
                from: raw,
                url: route.url,
            };
        }
        if self.registry_ids.contains(&raw) || self.core.contains(&raw) {
            return Resolved::unknown(raw.clone(), "registered".to_string(), params.clone());
        }
        self.report_unmatched(&raw, surface);
        Resolved::unknown(raw, "unknown".to_string(), params.clone())
    }

    fn find_app(&self, id: &str) -> Option<&RegistryApp> {
        self.apps.iter().find(|app| app.id == id)
    }

    fn migrate_pinned_item(&mut self, item: Value) -> Option<Value> {
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "app" {
            let id = item.get("appId").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() || id == "vibe" || id.starts_with("vibe-") {
                return None;
            }
            if id == "preview" {
                return None;
            }
            let resolved = self.resolve_app_id(id, &BTreeMap::new(), "pin");
            if resolved.status == "unknown" || resolved.url.is_some() {
                return None;
            }
            return Some(item);
        }
        Some(item)
    }

    fn is_discoverable_app(&self, entry: &RegistryApp, admin: bool) -> bool {
        if entry.id.is_empty() || entry.internal {
            return false;
        }
        if entry.admin {
            return admin;
        }
        true
    }
}

struct Resolved {
    id: String,
    params: BTreeMap<String, String>,
    status: String,
    from: String,
    url: Option<String>,
}

impl Resolved {
    fn unknown(id: String, status: String, params: BTreeMap<String, String>) -> Self {
        Self {
            from: id.clone(),
            id,
            params,
            status,
            url: None,
        }
    }
}

#[cfg(test)]
#[path = "window_manager_catalog/compat_tests.rs"]
mod compat_tests;
#[cfg(test)]
#[path = "window_manager_catalog/nav.rs"]
mod nav;
