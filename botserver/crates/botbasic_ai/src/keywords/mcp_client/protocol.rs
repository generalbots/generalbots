//! Standard JSON-RPC MCP transport helpers (HTTP + stdio, #4345).

use super::*;
use serde_json::Value;

pub(super) const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
pub(super) const MAX_TOOL_PAGES: usize = 50;
pub(super) const MAX_LINES_PER_RESPONSE: usize = 200;

#[path = "protocol_http.rs"]
mod protocol_http;
#[path = "protocol_client.rs"]
mod protocol_client;
#[path = "protocol_stdio.rs"]
mod protocol_stdio;

pub(super) use protocol_http::{
    http_call_tool, http_initialize, http_legacy_call_tool, http_legacy_list_tools,
    http_list_tools, HttpInit,
};
pub use protocol_client::{discover_tools, invoke_tool_remote};
pub(super) use protocol_stdio::{stdio_call_tool, stdio_list_tools};

pub(super) fn jsonrpc_request(id: &str, method: &str, params: Value) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
}

pub(super) fn initialize_params() -> Value {
    serde_json::json!({
        "protocolVersion": MCP_PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": { "name": "general-bots", "version": "1.0" }
    })
}

pub(super) fn parse_risk(value: Option<&Value>) -> ToolRiskLevel {
    let text = value
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    match text.as_str() {
        "safe" => ToolRiskLevel::Safe,
        "low" => ToolRiskLevel::Low,
        "medium" => ToolRiskLevel::Medium,
        "high" => ToolRiskLevel::High,
        "critical" => ToolRiskLevel::Critical,
        _ => ToolRiskLevel::Low,
    }
}

fn string_vec(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn parse_tool(value: &Value) -> Option<McpTool> {
    let name = value.get("name")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let meta = value.get("_meta").or_else(|| value.get("meta"));
    let ui = meta.map(McpUiMeta::from_meta).filter(|meta| {
        meta.resource_uri.is_some()
            || meta.csp.is_some()
            || !meta.permissions.is_empty()
            || meta.domain.is_some()
    });
    let mut visibility = string_vec(value.get("visibility"));
    if visibility.is_empty() {
        if let Some(meta) = meta {
            visibility = McpUiMeta::from_meta(meta).visibility;
        }
    }
    Some(McpTool {
        name: name.to_string(),
        description: value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        input_schema: value
            .get("inputSchema")
            .or_else(|| value.get("input_schema"))
            .cloned()
            .unwrap_or_else(|| serde_json::json!({"type": "object", "properties": {}})),
        output_schema: value
            .get("outputSchema")
            .or_else(|| value.get("output_schema"))
            .cloned(),
        required_permissions: string_vec(
            value
                .get("requiredPermissions")
                .or_else(|| value.get("required_permissions")),
        ),
        risk_level: parse_risk(value.get("riskLevel").or_else(|| value.get("risk_level"))),
        is_destructive: value
            .get("isDestructive")
            .or_else(|| value.get("is_destructive"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        requires_approval: value
            .get("requiresApproval")
            .or_else(|| value.get("requires_approval"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        ui,
        visibility,
        rate_limit: value
            .get("rateLimit")
            .or_else(|| value.get("rate_limit"))
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok()),
        timeout_seconds: value
            .get("timeoutSeconds")
            .or_else(|| value.get("timeout_seconds"))
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok()),
    })
}

pub(super) fn rpc_error_message(response: &Value) -> Option<String> {
    let error = response.get("error")?;
    let code = error.get("code").and_then(Value::as_i64).unwrap_or(-1);
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("MCP JSON-RPC error");
    Some(format!("MCP error {code}: {message}"))
}

pub(super) fn result_content_text(result: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(items) = result.get("content").and_then(Value::as_array) {
        for item in items {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                parts.push(text.to_string());
            } else if let Some(_data) = item.get("data").and_then(Value::as_str) {
                let mime = item
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("binary");
                parts.push(format!("[{mime} data]"));
            }
        }
    }
    if parts.is_empty() {
        if let Some(text) = result.get("text").and_then(Value::as_str) {
            parts.push(text.to_string());
        }
    }
    if parts.is_empty() {
        result.to_string()
    } else {
        parts.join("\n")
    }
}

pub(super) fn response_from_rpc_result(id: String, result: Value) -> McpResponse {
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if is_error {
        McpResponse {
            id,
            success: false,
            result: Some(result.clone()),
            error: Some(McpError {
                code: "TOOL_ERROR".to_string(),
                message: result_content_text(&result),
                details: Some(result),
                retryable: false,
            }),
            metadata: McpResponseMetadata {
                duration_ms: 0,
                server_version: None,
                rate_limit_remaining: None,
                rate_limit_reset: None,
            },
        }
    } else {
        McpResponse {
            id,
            success: true,
            result: Some(result),
            error: None,
            metadata: McpResponseMetadata {
                duration_ms: 0,
                server_version: None,
                rate_limit_remaining: None,
                rate_limit_reset: None,
            },
        }
    }
}

pub(super) fn apply_http_auth(
    mut request: reqwest::RequestBuilder,
    auth: &McpAuth,
) -> Result<reqwest::RequestBuilder, String> {
    match &auth.credentials {
        McpCredentials::ApiKey {
            header_name,
            key_ref,
        } => {
            request = request.header(header_name.as_str(), credential_value(key_ref)?);
        }
        McpCredentials::Bearer { token_ref } => {
            request = request.bearer_auth(credential_value(token_ref)?);
        }
        McpCredentials::Basic {
            username_ref,
            password_ref,
        } => {
            request = request.basic_auth(
                credential_value(username_ref)?,
                Some(credential_value(password_ref)?),
            );
        }
        _ => {}
    }
    Ok(request)
}

fn credential_value(reference: &str) -> Result<String, String> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return Err("MCP authentication credential is not configured".to_string());
    }
    match std::env::var(trimmed) {
        Ok(value) if !value.is_empty() => Ok(value),
        _ => Ok(trimmed.to_string()),
    }
}

fn looks_like_jsonrpc(value: &Value) -> bool {
    value.get("jsonrpc").is_some()
        || value.get("result").is_some()
        || value.get("error").is_some()
}

pub(super) struct InitInfo {
    pub(super) session_id: Option<String>,
    pub(super) protocol_version: String,
    pub(super) capabilities: McpCapabilities,
}

fn capabilities_from_initialize(result: &serde_json::Map<String, Value>) -> Result<McpCapabilities, String> {
    let capabilities = result
        .get("capabilities")
        .and_then(Value::as_object)
        .ok_or_else(|| "MCP initialize response missing capabilities".to_string())?;
    let enabled = |key: &str| {
        capabilities
            .get(key)
            .is_some_and(|value| !value.is_null() && value != &Value::Bool(false))
    };
    Ok(McpCapabilities {
        tools: enabled("tools"),
        resources: enabled("resources"),
        prompts: enabled("prompts"),
        logging: enabled("logging"),
        streaming: false,
        cancellation: false,
        custom: HashMap::new(),
    })
}

fn validate_rpc_envelope(response: &Value, expected_id: Option<&Value>) -> Result<(), String> {
    let object = response
        .as_object()
        .ok_or_else(|| "MCP server returned a malformed JSON-RPC response".to_string())?;
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err("MCP server returned a malformed JSON-RPC response".to_string());
    }
    if let Some(expected) = expected_id {
        if object.get("id") != Some(expected) {
            return Err("MCP server returned a response with a mismatched id".to_string());
        }
    }
    let has_result = object.get("result").is_some();
    let has_error = object.get("error").is_some_and(|error| !error.is_null());
    if has_result == has_error {
        return Err("MCP server returned a malformed JSON-RPC response".to_string());
    }
    Ok(())
}

fn parse_initialize_info(
    response: &Value,
    expected_id: &str,
) -> Result<InitInfo, String> {
    validate_rpc_envelope(response, Some(&Value::String(expected_id.to_string())))?;
    if let Some(error) = rpc_error_message(response) {
        return Err(error);
    }
    let result = response
        .get("result")
        .and_then(Value::as_object)
        .ok_or_else(|| "MCP initialize response missing result".to_string())?;
    let protocol_version = result
        .get("protocolVersion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "MCP initialize response missing protocolVersion".to_string())?;
    let capabilities = capabilities_from_initialize(result)?;
    Ok(InitInfo {
        session_id: None,
        protocol_version,
        capabilities,
    })
}

fn parse_tool_result(
    response: &Value,
    expected_id: &Value,
) -> Result<Value, String> {
    validate_rpc_envelope(response, Some(expected_id))?;
    if let Some(error) = rpc_error_message(response) {
        return Err(error);
    }
    let result = response
        .get("result")
        .and_then(Value::as_object)
        .ok_or_else(|| "MCP tools/call response missing result object".to_string())?;
    if let Some(content) = result.get("content") {
        if !content.is_array() {
            return Err("MCP tools/call result content must be an array".to_string());
        }
    }
    Ok(Value::Object(result.clone()))
}

fn parse_tools_list(
    response: &Value,
    expected_id: &Value,
) -> Result<(Vec<McpTool>, Option<String>), String> {
    validate_rpc_envelope(response, Some(expected_id))?;
    if let Some(error) = rpc_error_message(response) {
        return Err(error);
    }
    let result = response
        .get("result")
        .and_then(Value::as_object)
        .ok_or_else(|| "MCP tools/list response missing result object".to_string())?;
    let items = result
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| "MCP tools/list response missing tools array".to_string())?;
    let mut tools = Vec::new();
    for item in items {
        if let Some(tool) = parse_tool(item) {
            if !tools.iter().any(|existing: &McpTool| existing.name == tool.name) {
                tools.push(tool);
            }
        }
    }
    let cursor = result
        .get("nextCursor")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok((tools, cursor))
}

