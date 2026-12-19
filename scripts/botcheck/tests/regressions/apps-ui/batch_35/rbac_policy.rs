use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) const ALIASES: &[(&str, &str)] = &[];
pub(crate) const VERSION: i64 = 1;
pub(crate) const OPERATIONS: &[&str] = &["read", "add", "edit", "delete", "share", "bulk", "export", "ai"];
pub(crate) const DISPOSITIONS: &[&str] = &["public", "authenticated", "role", "inherited", "context_required", "inapplicable"];

const WRITE_ROLE_APPS: &[&str] = &["billing", "products", "people", "tax", "hr", "banking", "kyc", "store"];
const READ_ROLE_APPS: &[&str] = &["analytics"];
const SHARE_APPS: &[&str] = &["canvas", "docs", "notes", "plan", "project", "sheet", "slides", "tasks"];
const BULK_APPS: &[&str] = &["xrm"];
const EXPORT_APPS: &[&str] = &["analytics", "docs", "drive", "monitoring", "sheet", "slides"];
const AI_APPS: &[&str] = &["chat", "docs", "jukebox", "learn", "memory", "research", "sheet", "slides", "vibe", "video", "vision"];
const SIGNED_OUT_GATE: &[&str] = &["drive", "terminal", "editor", "browser", "integrations", "migration"];
const APP_RULES: &[(&str, &str, &str, &str, Option<&str>)] = &[
    ("about", "public", "static-informational-surface", "", None),
    ("events", "role", "admin-event-stream", "admin", None),
    ("plugins", "role", "admin-plugin-console", "admin", None),
    ("monitoring", "role", "admin-monitoring-api", "admin", None),
    ("preview", "inherited", "contextual-file-viewer", "", Some("caller")),
    ("minutes", "inherited", "meeting-detail-viewer", "", Some("meet")),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rule {
    pub(crate) disposition: String,
    pub(crate) roles: Vec<String>,
    pub(crate) reason: String,
    pub(crate) parent: Option<String>,
    pub(crate) source: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AppPolicy {
    pub(crate) id: String,
    pub(crate) disposition: String,
    pub(crate) roles: Vec<String>,
    pub(crate) reason: String,
    pub(crate) parent: Option<String>,
    pub(crate) operations: BTreeMap<String, Rule>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Mapping {
    pub(crate) version: i64,
    pub(crate) apps: BTreeMap<String, AppPolicy>,
    pub(crate) commands: BTreeMap<String, Rule>,
    pub(crate) unknown: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Session {
    pub(crate) is_authenticated: bool,
    pub(crate) role: String,
}

pub(crate) fn user_session(role: &str) -> Session {
    Session { is_authenticated: true, role: role.to_string() }
}

pub(crate) fn signed_out() -> Session {
    Session::default()
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GrantOptions {
    pub(crate) session: Option<Session>,
    pub(crate) caller_id: Option<String>,
    pub(crate) catalog: Option<Vec<CatalogApp>>,
    pub(crate) local_owner: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RouteRule {
    pub(crate) public: bool,
    pub(crate) roles: Vec<String>,
    pub(crate) permission: String,
    pub(crate) pattern: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AccessPolicy {
    pub(crate) binding: Option<String>,
    pub(crate) default_route_rule: Option<RouteRule>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogCommand {
    pub(crate) name: String,
    pub(crate) admin_only: bool,
    pub(crate) access_policy: AccessPolicy,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogApp {
    pub(crate) id: String,
    pub(crate) commands: Vec<CatalogCommand>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Grant {
    pub(crate) name: String,
    pub(crate) app: String,
    pub(crate) operation: Option<String>,
    pub(crate) applicable: bool,
    pub(crate) allowed: bool,
    pub(crate) disposition: String,
    pub(crate) roles: Vec<String>,
    pub(crate) reason: String,
    pub(crate) source: String,
    pub(crate) inherited_from: Option<String>,
}

struct Capability {
    ops: Vec<String>,
    api: Vec<String>,
}

pub(crate) struct Policy {
    pub(crate) registry_ids: Vec<String>,
    capabilities: BTreeMap<String, Capability>,
}

fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            loop {}
        }
    }
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let Some(at) = source.find(start) else { return ""; };
    let from = at + start.len();
    match source[from..].find(end) {
        Some(offset) => &source[at..from + offset],
        None => &source[at..],
    }
}

fn quoted_values(text: &str) -> Vec<String> {
    let re = regex(r#""([^"]*)""#);
    re.captures_iter(text)
        .filter_map(|capture| capture.get(1).map(|found| found.as_str().to_string()))
        .collect()
}

pub(crate) fn registry_ids_from_source() -> Vec<String> {
    let source = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/window-manager/01_registry.js");
    let re = regex(r#"\{ id: "([a-z0-9-]+)""#);
    re.captures_iter(&source)
        .filter_map(|capture| capture.get(1).map(|found| found.as_str().to_string()))
        .collect()
}

fn parse_policy_registry_ids(source: &str) -> Vec<String> {
    let block = between(source, "var REGISTRY_IDS = [", "];");
    quoted_values(&block)
}

fn parse_capabilities() -> BTreeMap<String, Capability> {
    let source = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/app-capabilities.js");
    let block = between(&source, "window.APP_CAPABILITIES = {", "\n};");
    let entry_re = regex(r#"(?m)^\s*([a-z0-9_]+)\s*:\s*\{([^\n]*)\}"#);
    let ops_re = regex(r#"ops\s*:\s*\[([^\]]*)\]"#);
    let api_re = regex(r#"api\s*:\s*\[([^\]]*)\]"#);
    let mut capabilities = BTreeMap::new();
    for capture in entry_re.captures_iter(&block) {
        let Some(name) = capture.get(1).map(|found| found.as_str().to_string()) else { continue; };
        let Some(body) = capture.get(2).map(|found| found.as_str()) else { continue; };
        if !body.contains("ops") {
            continue;
        }
        let ops = ops_re
            .captures(body)
            .and_then(|found| found.get(1))
            .map(|value| quoted_values(value.as_str()))
            .unwrap_or_default();
        let api = api_re
            .captures(body)
            .and_then(|found| found.get(1))
            .map(|value| quoted_values(value.as_str()))
            .unwrap_or_default();
        capabilities.insert(name, Capability { ops, api });
    }
    capabilities
}

#[path = "rbac_impl.rs"]
mod rbac_impl;

#[derive(Clone, Debug, Default)]
pub(crate) struct WindowRecord {
    pub(crate) id: String,
    pub(crate) app_id: Option<String>,
    pub(crate) access_placeholder: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Manager {
    pub(crate) open_windows: Vec<WindowRecord>,
    pub(crate) closed: Vec<String>,
}

impl Manager {
    fn close_now(&mut self, id: &str) {
        self.closed.push(id.to_string());
        self.open_windows.retain(|record| record.id != id);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toast {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) kind: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Storage {
    data: BTreeMap<String, String>,
}

impl Storage {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.data.get(key).map(String::as_str)
    }

    pub(crate) fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RevalidateState {
    pub(crate) prior_role: Option<String>,
    pub(crate) toasts: Vec<Toast>,
}

fn prune_pins(policy: &Policy, opts: &GrantOptions, storage: &mut Storage) -> Vec<String> {
    let Some(raw) = storage.get("gb-pinned-launcher").map(str::to_string) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    for item in items {
        let app_id = item.get("appId").and_then(Value::as_str);
        let kind = item.get("kind").and_then(Value::as_str);
        if kind == Some("app") && app_id.is_some_and(|value| !value.is_empty()) {
            let id = app_id.unwrap_or("");
            let allowed = match policy.reason(id, opts) {
                Some(reason) => reason.is_empty(),
                None => true,
            };
            if allowed {
                kept.push(item);
            } else {
                dropped.push(id.to_string());
            }
        } else {
            kept.push(item);
        }
    }
    if !dropped.is_empty() {
        if let Ok(encoded) = serde_json::to_string(&Value::Array(kept)) {
            storage.set("gb-pinned-launcher", &encoded);
        }
    }
    dropped
}

pub(crate) fn revalidate_registry_access(
    policy: &Policy,
    manager: &mut Manager,
    session: Option<Session>,
    state: &mut RevalidateState,
    storage: &mut Storage,
) -> String {
    let role = session.as_ref().map_or_else(String::new, |value| value.role.clone());
    let prior_role = state.prior_role.clone();
    let role_changed = prior_role.as_ref().is_some_and(|value| *value != role);
    let opts = GrantOptions { session: session.clone(), ..GrantOptions::default() };
    let snapshot = manager.open_windows.clone();
    let mut revoked = Vec::new();
    for record in snapshot {
        let id = record.app_id.clone().unwrap_or_else(|| record.id.clone());
        let denied = policy.reason(&id, &opts).is_some_and(|reason| !reason.is_empty());
        if denied == record.access_placeholder {
            continue;
        }
        if denied {
            revoked.push(id);
        }
        manager.close_now(&record.id);
    }
    if !revoked.is_empty() || role_changed {
        let dropped = prune_pins(policy, &opts, storage);
        if !revoked.is_empty() || !dropped.is_empty() {
            let signed_in = opts.session.as_ref().is_some_and(|value| value.is_authenticated);
            let demoted = prior_role.as_deref() == Some("admin") && role != "admin" && signed_in;
            let toast = if demoted {
                Toast {
                    title: "Administrator only".to_string(),
                    message: "This console is available to administrator accounts only.".to_string(),
                    kind: "info".to_string(),
                }
            } else {
                Toast {
                    title: "Permission denied".to_string(),
                    message: "You don't have permission to perform this action.".to_string(),
                    kind: "error".to_string(),
                }
            };
            state.toasts.push(toast);
        }
    }
    state.prior_role = Some(role.clone());
    role
}
