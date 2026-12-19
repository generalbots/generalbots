//! Rust port of botui/ui/suite/tests/3457_vibe_projects_test.js.
//!
//! Reimplements vibeApi/vibeProjectsResult/loadVibeProjects against the same
//! HTTP fixtures (401, 403, 503 non-JSON, malformed JSON, network error, empty
//! 200 list and populated list) with in-memory local/session storage. Sources
//! are also checked so the shipped helpers keep the failure contract.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::common::translate;

#[derive(Clone, Debug)]
pub(super) struct FetchResponse {
    pub(super) status: u16,
    pub(super) body: Value,
    pub(super) json_fails: bool,
}

#[derive(Clone, Debug)]
pub(super) enum FetchResult {
    Response(FetchResponse),
    Network(String),
}

pub(super) fn response(status: u16, body: Value, json_fails: bool) -> FetchResult {
    FetchResult::Response(FetchResponse { status, body, json_fails })
}

pub(super) fn is_ok(status: u16) -> bool {
    (200..300).contains(&status)
}

pub(super) fn failure(status: u16, message: Option<String>, extra: Option<Map<String, Value>>) -> Value {
    let mut map = Map::new();
    map.insert("success".to_string(), Value::Bool(false));
    map.insert(
        "error".to_string(),
        Value::String(message.unwrap_or_else(|| format!("HTTP {status}"))),
    );
    map.insert(
        "http_status".to_string(),
        Value::Number(serde_json::Number::from(if status == 0 { 0 } else { status })),
    );
    map.insert("auth_required".to_string(), Value::Bool(status == 401));
    if let Some(extra) = extra {
        for (key, value) in extra {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

pub(super) fn error_message(body: &Value) -> Option<String> {
    for key in ["error", "message"] {
        if let Some(text) = body.get(key).and_then(Value::as_str) {
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

pub(super) fn vibe_api(result: FetchResult) -> Value {
    match result {
        FetchResult::Network(message) => {
            let mut extra = Map::new();
            extra.insert("network_error".to_string(), Value::Bool(true));
            failure(0, Some(message), Some(extra))
        }
        FetchResult::Response(response) => {
            let ok = is_ok(response.status);
            if response.json_fails {
                if !ok {
                    return failure(response.status, None, None);
                }
                let mut extra = Map::new();
                extra.insert("malformed".to_string(), Value::Bool(true));
                return failure(
                    response.status,
                    Some("invalid JSON response".to_string()),
                    Some(extra),
                );
            }
            let mut body = response.body;
            if !ok {
                let mut extra = None;
                if let Some(code) = body.get("code").cloned() {
                    if !code.is_null() {
                        let mut map = Map::new();
                        map.insert("code".to_string(), code);
                        extra = Some(map);
                    }
                }
                return failure(response.status, error_message(&body), extra);
            }
            if let Some(map) = body.as_object_mut() {
                if map.get("success") == Some(&Value::Bool(false)) {
                    map.insert(
                        "http_status".to_string(),
                        Value::Number(serde_json::Number::from(response.status)),
                    );
                    let auth = response.status == 401
                        || map.get("auth_required") == Some(&Value::Bool(true));
                    map.insert("auth_required".to_string(), Value::Bool(auth));
                    return body;
                }
            }
            body
        }
    }
}

pub(super) fn number_field(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub(super) fn vibe_projects_result(data: &Value) -> Value {
    if !data.is_object() {
        return json!({
            "state": "error",
            "projects": Value::Null,
            "error": "invalid response",
            "status": 0,
        });
    }
    let status = number_field(data.get("http_status")) as i64;
    let failed = data.get("success") == Some(&Value::Bool(false))
        || status >= 400
        || data.get("network_error") == Some(&Value::Bool(true))
        || data.get("malformed") == Some(&Value::Bool(true));
    if failed {
        let state = if status == 401 || data.get("auth_required") == Some(&Value::Bool(true)) {
            "auth"
        } else {
            "error"
        };
        let error = data
            .get("error")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return json!({
            "state": state,
            "projects": Value::Null,
            "error": error,
            "status": status,
        });
    }
    let projects = match data.get("projects").and_then(Value::as_array) {
        Some(value) => value.clone(),
        None => {
            return json!({
                "state": "error",
                "projects": Value::Null,
                "error": "malformed project list",
                "status": status,
            })
        }
    };
    let state = if projects.is_empty() { "empty" } else { "ok" };
    json!({
        "state": state,
        "projects": Value::Array(projects),
        "error": "",
        "status": status,
    })
}

pub(super) fn state_of(result: &Value) -> String {
    result.get("state").and_then(Value::as_str).unwrap_or("").to_string()
}

#[derive(Default)]
pub(super) struct Storage {
    pub(super) local: HashMap<String, String>,
    pub(super) session: HashMap<String, String>,
}

impl Storage {
    pub(super) fn get_session(&self, key: &str) -> Option<String> {
        self.session.get(key).cloned()
    }

    pub(super) fn set_session(&mut self, key: &str, value: &str) {
        self.session.insert(key.to_string(), value.to_string());
    }

    pub(super) fn remove_session(&mut self, key: &str) {
        self.session.remove(key);
    }

    pub(super) fn remove_local(&mut self, key: &str) {
        self.local.remove(key);
    }
}

pub(super) struct ProjectContext {
    pub(super) storage: Storage,
    pub(super) current_project_id: Option<String>,
    pub(super) current_project: String,
    pub(super) fetch: Option<FetchResult>,
}

#[derive(Clone, Debug)]
pub(super) struct ProjectList {
    pub(super) text: String,
    pub(super) actions: Vec<String>,
    pub(super) items: Vec<(String, String, String)>,
}

impl Default for ProjectList {
    fn default() -> Self {
        Self { text: String::new(), actions: Vec::new(), items: Vec::new() }
    }
}

impl ProjectList {
    pub(super) fn all_text(&self) -> String {
        let mut out = self.text.clone();
        for action in &self.actions {
            out.push(' ');
            out.push_str(action);
        }
        for (name, status, _) in &self.items {
            out.push(' ');
            out.push_str(name);
            if !status.is_empty() {
                out.push(' ');
                out.push_str(status);
            }
        }
        out
    }
}

impl ProjectContext {
    pub(super) fn new(status: u16, body: Value, json_fails: bool) -> Self {
        Self {
            storage: Storage::default(),
            current_project_id: Some("keep-me".to_string()),
            current_project: "Known project".to_string(),
            fetch: Some(response(status, body, json_fails)),
        }
    }

    pub(super) fn known_project_id(&self) -> String {
        if let Some(id) = &self.current_project_id {
            if !id.is_empty() {
                return id.clone();
            }
        }
        if let Some(id) = self.storage.get_session("gb-vibe-project-id") {
            if !id.is_empty() {
                return id;
            }
        }
        String::new()
    }

    pub(super) fn clear_known_project(&mut self) {
        for key in ["gb-vibe-project-id", "gb-vibe-project-name"] {
            self.storage.remove_session(key);
        }
        for key in [
            "gb-vibe-project-id",
            "gb-vibe-project-name",
            "gb-vibe-project-kind",
        ] {
            self.storage.remove_local(key);
        }
        self.current_project_id = None;
        self.current_project.clear();
    }

    pub(super) fn apply_selection(&mut self, project: &Value) {
        let id = project
            .get("project_id")
            .or_else(|| project.get("id"))
            .and_then(|value| match value {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .unwrap_or_default();
        let name = project
            .get("name")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| translate("vibe-projects-unnamed", Some("Unnamed project"), &[]));
        self.current_project_id = Some(id);
        self.current_project = name;
    }

    pub(super) fn load_vibe_projects(&mut self, list: &mut ProjectList) {
        list.text = translate("vibe-projects-loading", Some("Loading projects…"), &[]);
        let result = match self.fetch.take() {
            Some(fetch) => match fetch {
                FetchResult::Response(response) => {
                    let mut api = vibe_api(FetchResult::Response(response));
                    if api.is_null() {
                        api = json!({});
                    }
                    vibe_projects_result(&api)
                }
                other => vibe_projects_result(&vibe_api(other)),
            },
            None => vibe_projects_result(&json!({})),
        };
        let state = state_of(&result);
        if state == "auth" {
            list.text = translate(
                "vibe-projects-signin-hint",
                Some("Sign in to see your projects. Your selection was kept."),
                &[],
            );
            list.actions = vec![translate("vibe-projects-signin", Some("Sign in"), &[])];
            return;
        }
        if state == "error" {
            let error = result.get("error").and_then(Value::as_str).unwrap_or("");
            let mut message = translate(
                "vibe-projects-load-failed",
                Some("Could not load your projects. Nothing was changed."),
                &[],
            );
            if !error.is_empty() {
                message.push_str(&format!(" ({error})"));
            }
            list.text = message;
            list.actions = vec![translate("action-retry", Some("Retry"), &[])];
            return;
        }
        let projects = result
            .get("projects")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if state == "empty" {
            if !self.known_project_id().is_empty() {
                self.clear_known_project();
            }
            list.text = translate(
                "vibe-projects-empty",
                Some("No projects yet — create your first project."),
                &[],
            );
            list.actions = vec![translate("vibe-projects-create-first", Some("Create project"), &[])];
            return;
        }
        if self.known_project_id().is_empty() {
            let stored = self
                .storage
                .get_session("gb-vibe-project-id")
                .unwrap_or_default();
            let preferred = projects.iter().find(|project| {
                let id = project.get("id").and_then(|value| match value {
                    Value::String(text) => Some(text.clone()),
                    Value::Number(number) => Some(number.to_string()),
                    _ => None,
                });
                !stored.is_empty() && id.as_deref() == Some(stored.as_str())
            });
            let chosen = preferred.cloned().or_else(|| {
                projects
                    .iter()
                    .find(|project| {
                        project
                            .get("status")
                            .and_then(Value::as_str)
                            .map(|status| status.eq_ignore_ascii_case("active"))
                            .unwrap_or(false)
                    })
                    .cloned()
            });
            if let Some(chosen) = chosen.or_else(|| projects.first().cloned()) {
                self.apply_selection(&chosen);
            }
        } else {
            let known = self.known_project_id();
            let still_exists = projects.iter().any(|project| {
                project
                    .get("id")
                    .map(|value| match value {
                        Value::String(text) => text == &known,
                        Value::Number(number) => number.to_string() == known,
                        _ => false,
                    })
                    .unwrap_or(false)
            });
            if !still_exists {
                self.clear_known_project();
                if let Some(first) = projects.first() {
                    self.apply_selection(first);
                }
            }
        }
        list.items = projects
            .iter()
            .map(|project| {
                let id = project
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let name = project
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let status = project
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                (id, name, status)
            })
            .collect();
    }
}

