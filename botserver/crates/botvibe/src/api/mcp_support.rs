//! Project scoping and result helpers for the Vibe MCP surface (#4337).

use super::*;
use diesel::prelude::*;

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

pub(super) fn parse_use_case_param(query: &VibeMcpQuery, params: &Value) -> VibeUseCase {
    query
        .use_case
        .as_deref()
        .or_else(|| params.get("useCase").and_then(Value::as_str))
        .and_then(parse_use_case)
        .unwrap_or(VibeUseCase::SoftwareDevelopment)
}

pub(super) fn direct_call_available(tool_name: &str) -> bool {
    !matches!(tool_name, "shell/run" | "test/run")
}

pub(super) fn resolve_project_for_mcp(
    api: &Arc<VibeApiInner>,
    user: &AuthenticatedUser,
    project_ref: &str,
) -> Result<Option<crate::projects::Project>, String> {
    let trimmed = project_ref.trim();
    if trimmed.is_empty() {
        return Ok(None);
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
    api.project_rbac
        .require_role(user.user_id, project.id, crate::rbac::ProjectRole::Viewer)
        .map_err(|_| "project not found or not accessible".to_string())?;
    Ok(Some(project))
}

pub(super) async fn resolve_query_project(
    api: &Arc<VibeApiInner>,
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
        Some(project_ref) => resolve_project_for_mcp(api, user, project_ref).await,
        None => Ok(None),
    }
}

pub(super) fn authorize_project_mutation(
    api: &Arc<VibeApiInner>,
    user: &AuthenticatedUser,
    project: &crate::projects::Project,
    tool_name: &str,
) -> Result<(), String> {
    if is_mutating_tool(tool_name) {
        api.project_rbac
            .require_role(user.user_id, project.id, crate::rbac::ProjectRole::Developer)
            .map_err(|_| "forbidden: this tool requires project developer access".to_string())?;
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
        "_meta": { "tool": tool_name, "latency_ms": latency_ms }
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
            "latency_ms": latency_ms,
            "failure_kind": failure_kind,
        }
    })
}
