//! Project scoping and result helpers for the Vibe MCP surface (#4337).

use super::{LATEST_MCP_VERSION, SUPPORTED_MCP_VERSIONS, VibeMcpQuery};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use crate::api::{parse_use_case, VibeApiInner};
use crate::permissions::is_mutating_tool;
use crate::types::VibeUseCase;
use diesel::prelude::*;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc as StdArc, Mutex, OnceLock};
use uuid::Uuid;

pub(super) fn rpc_error(
    status: axum::http::StatusCode,
    id: Value,
    code: i64,
    message: impl Into<String>,
) -> Response {
    let message: String = message.into();
    (
        status,
        Json(serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        })),
    )
        .into_response()
}

pub(super) fn rpc_result(id: Value, result: Value) -> Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub(super) fn rpc_error_value(id: Value, code: i64, message: impl Into<String>) -> Value {
    let message: String = message.into();
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

pub(super) fn initialize_result(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let negotiated = requested
        .filter(|version| SUPPORTED_MCP_VERSIONS.contains(version))
        .unwrap_or(LATEST_MCP_VERSION);
    serde_json::json!({
        "protocolVersion": negotiated,
        "serverInfo": {
            "name": "gb-vibe",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "capabilities": { "tools": { "listChanged": false } },
        "instructions": "Vibe Code command registry. Tool names are wire-safe (__ for /); original names remain available in _meta and are accepted for dispatch."
    })
}

pub(super) fn parse_use_case_param(
    query: &VibeMcpQuery,
    params: &Value,
) -> Result<VibeUseCase, (i64, String)> {
    if params
        .get("useCase")
        .is_some_and(|value| !value.is_null() && !value.is_string())
    {
        return Err((-32602, "useCase must be a string".to_string()));
    }
    let requested = query
        .use_case
        .as_deref()
        .or_else(|| params.get("useCase").and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match requested {
        None => Ok(VibeUseCase::SoftwareDevelopment),
        Some(value) => parse_use_case(value)
            .ok_or_else(|| (-32602, format!("unsupported use case: {value}"))),
    }
}

pub(super) fn direct_call_available(tool_name: &str) -> bool {
    !matches!(tool_name, "shell/run" | "test/run")
}

pub(super) struct PendingRequest {
    pub(super) cancelled: AtomicBool,
    pub(super) notify: tokio::sync::Notify,
}

fn pending_requests() -> &'static Mutex<HashMap<String, StdArc<PendingRequest>>> {
    static PENDING: OnceLock<Mutex<HashMap<String, StdArc<PendingRequest>>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn request_cancel_key(user: &AuthenticatedUser, id: &Value) -> String {
    format!("{}\u{0}{}", user.user_id, id)
}

pub(super) fn begin_pending_request(
    user: &AuthenticatedUser,
    id: &Value,
) -> (String, StdArc<PendingRequest>) {
    let key = request_cancel_key(user, id);
    let pending = StdArc::new(PendingRequest {
        cancelled: AtomicBool::new(false),
        notify: tokio::sync::Notify::new(),
    });
    if let Ok(mut pending_map) = pending_requests().lock() {
        pending_map.insert(key.clone(), pending.clone());
    }
    (key, pending)
}

pub(super) fn finish_pending_request(key: &str) {
    if let Ok(mut pending_map) = pending_requests().lock() {
        pending_map.remove(key);
    }
}

pub(super) fn cancel_pending_request(user: &AuthenticatedUser, request_id: &Value) {
    let key = request_cancel_key(user, request_id);
    if let Ok(pending_map) = pending_requests().lock() {
        if let Some(pending) = pending_map.get(&key) {
            pending.cancelled.store(true, Ordering::SeqCst);
            pending.notify.notify_one();
        }
    }
}

#[cfg(test)]
fn test_projects() -> &'static Mutex<HashMap<Uuid, crate::projects::Project>> {
    static PROJECTS: OnceLock<Mutex<HashMap<Uuid, crate::projects::Project>>> = OnceLock::new();
    PROJECTS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(test)]
fn test_project_roles() -> &'static Mutex<HashMap<(Uuid, Uuid), crate::rbac::ProjectRole>> {
    static ROLES: OnceLock<Mutex<HashMap<(Uuid, Uuid), crate::rbac::ProjectRole>>> =
        OnceLock::new();
    ROLES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Seeds an authorized in-memory project for offline MCP handler tests.
#[cfg(test)]
pub(crate) fn register_test_project(name: &str) -> crate::projects::Project {
    register_test_project_in_branch(name, Uuid::nil())
}

/// Seeds an authorized in-memory project bound to a specific tenant branch.
#[cfg(test)]
pub(crate) fn register_test_project_in_branch(
    name: &str,
    branch_id: Uuid,
) -> crate::projects::Project {
    let now = chrono::Utc::now();
    let project = crate::projects::Project {
        id: Uuid::new_v4(),
        org_id: Uuid::nil(),
        branch_id,
        name: name.to_string(),
        project_type: "website".to_string(),
        repository: name.to_string(),
        framework: None,
        custom_domain: None,
        source_control: "git".to_string(),
        status: "active".to_string(),
        environment: "development".to_string(),
        payload: serde_json::json!({}),
        limits: serde_json::json!({}),
        created_at: now,
        updated_at: now,
    };
    if let Ok(mut projects) = test_projects().lock() {
        projects.insert(project.id, project.clone());
    }
    project
}

/// Assigns an explicit role for a seeded test project/user pair.
#[cfg(test)]
pub(crate) fn register_test_project_role(
    project_id: Uuid,
    user_id: Uuid,
    role: crate::rbac::ProjectRole,
) {
    if let Ok(mut roles) = test_project_roles().lock() {
        roles.insert((project_id, user_id), role);
    }
}

#[cfg(test)]
fn test_project_for_ref(project_ref: &str) -> Option<crate::projects::Project> {
    let projects = test_projects().lock().ok()?;
    if let Ok(id) = Uuid::parse_str(project_ref) {
        if let Some(project) = projects.get(&id) {
            return Some(project.clone());
        }
    }
    projects
        .values()
        .find(|project| project.name == project_ref)
        .cloned()
}

#[cfg(test)]
fn test_project_role(
    user: &AuthenticatedUser,
    project: &crate::projects::Project,
) -> Option<crate::rbac::ProjectRole> {
    let registered = test_projects()
        .lock()
        .map(|projects| projects.contains_key(&project.id))
        .unwrap_or(false);
    if !registered {
        return None;
    }
    let explicit = test_project_roles()
        .lock()
        .ok()
        .and_then(|roles| roles.get(&(project.id, user.user_id)).copied());
    Some(explicit.unwrap_or(crate::rbac::ProjectRole::Developer))
}

fn role_allows(
    role: crate::rbac::ProjectRole,
    required: crate::rbac::ProjectRole,
) -> bool {
    role >= required
}

pub(super) fn resolve_project_for_mcp(
    api: &StdArc<VibeApiInner>,
    user: &AuthenticatedUser,
    project_ref: &str,
) -> Result<Option<crate::projects::Project>, String> {
    let trimmed = project_ref.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    #[cfg(test)]
    if let Some(project) = test_project_for_ref(trimmed) {
        let role = test_project_role(user, &project)
            .unwrap_or(crate::rbac::ProjectRole::Developer);
        if !role_allows(role, crate::rbac::ProjectRole::Viewer) {
            return Err("project not found or not accessible".to_string());
        }
        return Ok(Some(project));
    }
    let project_id = if let Ok(id) = Uuid::parse_str(trimmed) {
        Some(id)
    } else {
        #[derive(diesel::QueryableByName)]
        struct IdRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let mut conn = api
            .state
            .db_pool()
            .get()
            .map_err(|e| format!("db pool: {e}"))?;
        diesel::sql_query(
            "SELECT id FROM vibe_projects WHERE name = $1 ORDER BY created_at LIMIT 1",
        )
        .bind::<diesel::sql_types::Text, _>(trimmed)
        .get_result::<IdRow>(&mut conn)
        .optional()
        .map_err(|e| format!("project lookup failed: {e}"))?
        .map(|row| row.id)
    };
    let Some(project_id) = project_id else {
        return Ok(None);
    };
    let project = api
        .project_registry
        .get(project_id)
        .map_err(|e| format!("project lookup failed: {e}"))?
        .ok_or_else(|| "project not found or not accessible".to_string())?;
    // Recheck effective permissions at call time. Read calls need Viewer;
    // mutating calls need Developer (handlers still enforce deploy-role RBAC).
    let role = api
        .project_rbac
        .resolve_role(user.user_id, project.id)
        .map_err(|_| "project not found or not accessible".to_string())?;
    if !role_allows(role, crate::rbac::ProjectRole::Viewer) {
        return Err("project not found or not accessible".to_string());
    }
    Ok(Some(project))
}

pub(super) fn resolve_query_project(
    api: &StdArc<VibeApiInner>,
    user: &AuthenticatedUser,
    query: &VibeMcpQuery,
) -> Result<Option<crate::projects::Project>, String> {
    let requested = query
        .project_id
        .as_deref()
        .or(query.project.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match requested {
        Some(project_ref) => resolve_project_for_mcp(api, user, project_ref),
        None => Ok(None),
    }
}

pub(super) fn authorize_project_mutation(
    api: &StdArc<VibeApiInner>,
    user: &AuthenticatedUser,
    project: &crate::projects::Project,
    tool_name: &str,
) -> Result<(), String> {
    if is_mutating_tool(tool_name) {
        #[cfg(test)]
        if let Some(role) = test_project_role(user, project) {
            if !role_allows(role, crate::rbac::ProjectRole::Developer) {
                return Err("forbidden: this tool requires project developer access".to_string());
            }
            return Ok(());
        }
        let role = api
            .project_rbac
            .resolve_role(user.user_id, project.id)
            .map_err(|_| "forbidden: this tool requires project developer access".to_string())?;
        if !role_allows(role, crate::rbac::ProjectRole::Developer) {
            return Err("forbidden: this tool requires project developer access".to_string());
        }
    }
    Ok(())
}

pub(super) fn tool_success_result(tool_name: &str, data: &Value, latency_ms: u64) -> Value {
    let text = if data.is_null() {
        "null".to_string()
    } else {
        data.to_string()
    };
    let structured = if data.is_object() {
        data.clone()
    } else {
        serde_json::json!({ "value": data.clone() })
    };
    serde_json::json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false,
        "structuredContent": structured,
        "_meta": {
            "tool": tool_name,
            "vibe/toolName": tool_name,
            "latency_ms": latency_ms
        }
    })
}

pub(super) fn tool_error_result(
    tool_name: &str,
    error: &str,
    failure_kind: &str,
    data: Option<Value>,
    latency_ms: u64,
) -> Value {
    let mut structured = serde_json::json!({
        "error": error,
        "failure_kind": failure_kind,
    });
    if let Some(data) = data {
        structured["result"] = data;
    }
    serde_json::json!({
        "content": [{ "type": "text", "text": error }],
        "isError": true,
        "structuredContent": structured,
        "_meta": {
            "tool": tool_name,
            "vibe/toolName": tool_name,
            "latency_ms": latency_ms,
            "failure_kind": failure_kind,
        }
    })
}
