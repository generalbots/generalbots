//! Authenticated Vibe MCP surface (#4337).
//!
//! Exposes the live [`crate::tool_executor::ToolRegistry`] over the MCP
//! Streamable HTTP JSON-RPC transport at `/api/vibe/mcp`. This endpoint is
//! separate from the generated-app resource server (`/api/mcp/apps`) whose
//! `resources/*` contract stays unchanged.

use super::*;
use crate::agent_loop::sanitize_tool_name_for_llm;
use crate::permissions::is_mutating_tool;
use axum::body::Bytes;
use axum::http::StatusCode;
use serde_json::Value;

#[path = "mcp_support.rs"]
mod support;

use support::{
    authorize_project_mutation, direct_call_available, initialize_result, parse_use_case_param,
    resolve_project_for_mcp, resolve_query_project, tool_error_result, tool_success_result,
};

pub(crate) const SUPPORTED_MCP_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const LATEST_MCP_VERSION: &str = "2025-06-18";
const TOOLS_PAGE_SIZE: usize = 50;

#[derive(Debug, Deserialize, Default)]
pub(crate) struct VibeMcpQuery {
    pub(crate) project: Option<String>,
    pub(crate) project_id: Option<String>,
    pub(crate) use_case: Option<String>,
}

pub(crate) async fn vibe_mcp_info() -> impl IntoResponse {
    Json(serde_json::json!({
        "name": "gb-vibe",
        "transport": "streamable-http",
        "endpoint": "/api/vibe/mcp",
        "protocolVersions": SUPPORTED_MCP_VERSIONS,
        "authentication": "required",
        "capabilities": { "tools": { "listChanged": false } },
        "projects": "Pass project_id=<uuid> or project=<name> as a query parameter; workspaces stay scoped to the authorized project."
    }))
}

pub(crate) async fn vibe_mcp_rpc(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<VibeMcpQuery>,
    body: Bytes,
) -> Response {
    if !user.is_authenticated() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32001, "message": "authentication required" }
            })),
        )
            .into_response();
    }
    let request: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => return rpc_error(StatusCode::BAD_REQUEST, Value::Null, -32700, "parse error"),
    };
    if let Some(batch) = request.as_array() {
        if batch.is_empty() {
            return rpc_error(
                StatusCode::BAD_REQUEST,
                Value::Null,
                -32600,
                "invalid JSON-RPC request",
            );
        }
        let mut responses = Vec::new();
        for item in batch {
            if let Some(response) = handle_one(&api, &user, &query, item).await {
                responses.push(response);
            }
        }
        if responses.is_empty() {
            return StatusCode::ACCEPTED.into_response();
        }
        return Json(Value::Array(responses)).into_response();
    }
    match handle_one(&api, &user, &query, &request).await {
        Some(response) => Json(response).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn rpc_error(status: StatusCode, id: Value, code: i64, message: impl Into<String>) -> Response {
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

fn rpc_result(id: Value, result: Value) -> Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error_value(id: Value, code: i64, message: impl Into<String>) -> Value {
    let message: String = message.into();
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

async fn handle_one(
    api: &Arc<VibeApiInner>,
    user: &AuthenticatedUser,
    query: &VibeMcpQuery,
    request: &Value,
) -> Option<Value> {
    let Some(object) = request.as_object() else {
        return Some(rpc_error_value(
            Value::Null,
            -32600,
            "invalid JSON-RPC request",
        ));
    };
    let id_present = object.contains_key("id");
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let method = object.get("method").and_then(Value::as_str);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return id_present.then(|| rpc_error_value(id, -32600, "invalid JSON-RPC request"));
    }
    let Some(method) = method else {
        return id_present.then(|| rpc_error_value(id, -32600, "invalid JSON-RPC request"));
    };
    if !id_present {
        // Notifications (initialized, cancelled, …) never receive a reply.
        return None;
    }
    let params = object.get("params").cloned().unwrap_or_else(|| serde_json::json!({}));
    match method {
        "initialize" => Some(rpc_result(id, initialize_result(&params))),
        "ping" => Some(rpc_result(id, serde_json::json!({}))),
        "tools/list" => Some(match list_tools(api, user, query, &params).await {
            Ok(result) => rpc_result(id, result),
            Err(error) => rpc_error_value(id, error.0, error.1),
        }),
        "tools/call" => Some(call_tool(api, user, query, &id, &params).await),
        other => Some(rpc_error_value(
            id,
            -32601,
            format!("method not found: {other}"),
        )),
    }
}

async fn list_tools(
    api: &Arc<VibeApiInner>,
    user: &AuthenticatedUser,
    query: &VibeMcpQuery,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let use_case = parse_use_case_param(query, params);
    let cursor = params.get("cursor").and_then(Value::as_str);
    let offset = match cursor {
        None | Some("") => 0usize,
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| (-32602, "invalid tools/list cursor".to_string()))?,
    };
    let project = match resolve_query_project(api, user, query) {
        Ok(Some(project)) => Some(project),
        Ok(None) => {
            if query
                .project_id
                .as_deref()
                .or(query.project.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                return Err((-32602, "project not found or not accessible".to_string()));
            }
            None
        }
        Err(message) => return Err((-32602, message)),
    };
    let project_id = project.as_ref().map(|project| project.id.to_string());
    let mut tools = api
        .tool_executor
        .list_tools_for_use_case_scoped(api.state.db_pool(), project_id.as_deref(), use_case)
        .await;
    tools.retain(|descriptor| direct_call_available(&descriptor.schema.name));
    let mut entries: Vec<(String, Value)> = tools
        .into_iter()
        .map(|descriptor| {
            let wire_name = sanitize_tool_name_for_llm(&descriptor.schema.name);
            let input_schema = if descriptor.schema.parameters.is_null() {
                serde_json::json!({ "type": "object", "properties": {} })
            } else {
                descriptor.schema.parameters.clone()
            };
            let entry = serde_json::json!({
                "name": wire_name,
                "description": descriptor.schema.description,
                "inputSchema": input_schema,
                "_meta": {
                    "vibe/toolName": descriptor.schema.name,
                    "vibe/source": &descriptor.schema.source,
                    "vibe/requiresApproval": descriptor.schema.requires_approval,
                    "vibe/mutating": is_mutating_tool(&descriptor.schema.name),
                },
                "annotations": {
                    "readOnlyHint": !is_mutating_tool(&descriptor.schema.name),
                    "destructiveHint": descriptor.schema.requires_approval,
                }
            });
            (wire_name, entry)
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    if offset > entries.len() {
        return Err((-32602, "invalid tools/list cursor".to_string()));
    }
    let end = (offset + TOOLS_PAGE_SIZE).min(entries.len());
    let page: Vec<Value> = entries
        .get(offset..end)
        .map(|slice| slice.iter().map(|(_, entry)| entry.clone()).collect())
        .unwrap_or_default();
    let mut result = serde_json::json!({ "tools": page });
    if end < entries.len() {
        result["nextCursor"] = serde_json::Value::String(end.to_string());
    }
    Ok(result)
}

async fn call_tool(
    api: &Arc<VibeApiInner>,
    user: &AuthenticatedUser,
    query: &VibeMcpQuery,
    id: &Value,
    params: &Value,
) -> Value {
    let Some(wire_name) = params
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
    else {
        return rpc_error_value(id.clone(), -32602, "tools/call requires params.name");
    };
    let raw_arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let Some(arguments_object) = raw_arguments.as_object() else {
        return rpc_error_value(id.clone(), -32602, "tools/call arguments must be an object");
    };
    let mut arguments = Value::Object(arguments_object.clone());

    let query_project_ref = query
        .project_id
        .as_deref()
        .or(query.project.as_deref())
        .filter(|value| !value.trim().is_empty());
    let requested_project_ref = query_project_ref.or_else(|| {
        raw_arguments
            .get("project")
            .or_else(|| raw_arguments.get("project_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    });
    let scoped_project = if let Some(project_ref) = requested_project_ref {
        match resolve_project_for_mcp(api, user, project_ref) {
            Ok(Some(project)) => Some(project),
            Ok(None) => {
                return rpc_error_value(
                    id.clone(),
                    -32602,
                    "project not found or not accessible",
                );
            }
            Err(message) => return rpc_error_value(id.clone(), -32602, message),
        }
    } else {
        None
    };
    let project_id = scoped_project
        .as_ref()
        .map(|project| project.id.to_string());
    let scoped_tools = api
        .tool_executor
        .list_tools_scoped(api.state.db_pool(), project_id.as_deref())
        .await;
    let original_name = scoped_tools
        .iter()
        .find(|descriptor| {
            descriptor.schema.name.as_str() == wire_name
                || sanitize_tool_name_for_llm(&descriptor.schema.name).as_str() == wire_name
        })
        .map(|descriptor| descriptor.schema.name.clone())
        .unwrap_or_else(|| crate::agent_loop::restore_tool_name_from_llm(wire_name));
    let Some(descriptor) = scoped_tools
        .into_iter()
        .find(|descriptor| descriptor.schema.name == original_name)
    else {
        return rpc_error_value(
            id.clone(),
            -32602,
            format!("unknown tool: {wire_name}"),
        );
    };
    let use_case = parse_use_case_param(query, params);
    if !descriptor.schema.allowed_use_cases.is_empty()
        && !descriptor.schema.allowed_use_cases.contains(&use_case)
    {
        return rpc_error_value(
            id.clone(),
            -32602,
            format!(
                "tool '{original_name}' is not available for use case {}",
                use_case
            ),
        );
    }
    if !direct_call_available(&original_name) {
        return rpc_error_value(
            id.clone(),
            -32602,
            format!(
                "tool '{original_name}' requires an authorized project VM run and is not available through direct MCP dispatch"
            ),
        );
    }
    if let Some(project) = scoped_project.as_ref() {
        if let Err(message) = authorize_project_mutation(api, user, project, &original_name) {
            return rpc_error_value(id.clone(), -32602, message);
        }
        let properties = descriptor
            .schema
            .parameters
            .get("properties")
            .and_then(Value::as_object);
        if properties.is_some_and(|props| props.contains_key("project")) {
            if let Some(object) = arguments.as_object_mut() {
                object.insert(
                    "project".to_string(),
                    Value::String(crate::vm_lifecycle::VmLifecycle::alm_repo(&project.name)),
                );
            }
        }
        if properties.is_some_and(|props| props.contains_key("project_id")) {
            if let Some(object) = arguments.as_object_mut() {
                object.insert(
                    "project_id".to_string(),
                    Value::String(project.id.to_string()),
                );
            }
        }
    }
    if let Err(message) = api
        .tool_executor
        .validate_arguments_scoped(
            &original_name,
            &arguments,
            api.state.db_pool(),
            project_id.as_deref(),
        )
        .await
    {
        return rpc_error_value(id.clone(), -32602, message);
    }

    let mode = api.permissions.mode().await;
    let needs_approval = api.permissions.requires_approval(
        descriptor.schema.requires_approval,
        &original_name,
        mode,
    );
    if needs_approval {
        return tool_error_result(
            &original_name,
            "tool requires interactive approval; it is not available through this MCP surface",
            "refused",
            None,
            0,
        );
    }
    crate::tool_executor::stamp_acting_user(&original_name, &mut arguments, user.user_id);
    let mut call = crate::types::VibeToolCall::new(
        Uuid::nil(),
        original_name.clone(),
        arguments,
        descriptor.schema.requires_approval,
    );
    call.approved = true;
    let started = std::time::Instant::now();
    let dispatch = api
        .tool_executor
        .execute_scoped(
            &mut call,
            use_case,
            api.state.as_ref(),
            project_id.as_deref(),
        )
        .await;
    let elapsed = started.elapsed().as_millis() as u64;
    match dispatch {
        Err(error) => rpc_error_value(id.clone(), -32602, error),
        Ok(()) => {
            if let Some(recorded) = call.result.as_ref() {
                if recorded.success {
                    tool_success_result(&original_name, &recorded.data, recorded.latency_ms)
                } else {
                    let error = call
                        .recorded_failure()
                        .unwrap_or_else(|| format!("tool '{original_name}' failed"));
                    tool_error_result(
                        &original_name,
                        &error,
                        "handler_failed",
                        Some(recorded.data.clone()),
                        recorded.latency_ms,
                    )
                }
            } else {
                let error = call
                    .recorded_failure()
                    .unwrap_or_else(|| format!("tool '{original_name}' returned no result"));
                tool_error_result(
                    &original_name,
                    &error,
                    "missing_result",
                    None,
                    elapsed,
                )
            }
        }
    }
}

