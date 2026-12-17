//! Streamable HTTP MCP transport (#4345).

use super::super::*;
use super::*;

struct RpcReply {
    status: reqwest::StatusCode,
    payload: Option<Value>,
    session_id: Option<String>,
}

pub(in super::super) enum HttpInit {
    JsonRpc(InitInfo),
    Legacy,
}

fn endpoint_base(server: &McpServer) -> String {
    server.connection.url.trim_end_matches('/').to_string()
}

async fn post_rpc(
    client: &reqwest::Client,
    server: &McpServer,
    session_id: Option<&str>,
    protocol_version: Option<&str>,
    body: &Value,
    timeout_secs: u64,
) -> Result<RpcReply, String> {
    let url = endpoint_base(server);
    let mut request = client
        .post(&url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .header(
            "MCP-Protocol-Version",
            protocol_version.unwrap_or(MCP_PROTOCOL_VERSION),
        )
        .timeout(tokio::time::Duration::from_secs(timeout_secs.max(1)))
        .json(body);
    if let Some(session) = session_id.filter(|value| !value.is_empty()) {
        request = request.header("Mcp-Session-Id", session);
    }
    request = apply_http_auth(request, &server.auth)?;
    let response = request
        .send()
        .await
        .map_err(|e| format!("MCP HTTP request failed: {e}"))?;
    let status = response.status();
    let session_id = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let text = response
        .text()
        .await
        .map_err(|e| format!("MCP response read failed: {e}"))?;
    let payload = select_payload(&text, &content_type, body.get("id"));
    Ok(RpcReply {
        status,
        payload,
        session_id,
    })
}

async fn post_notification(
    client: &reqwest::Client,
    server: &McpServer,
    session_id: Option<&str>,
    protocol_version: &str,
    body: &Value,
    timeout_secs: u64,
) -> Result<(), String> {
    let url = endpoint_base(server);
    let mut request = client
        .post(&url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .header("MCP-Protocol-Version", protocol_version)
        .timeout(tokio::time::Duration::from_secs(timeout_secs.max(1)))
        .json(body);
    if let Some(session) = session_id.filter(|value| !value.is_empty()) {
        request = request.header("Mcp-Session-Id", session);
    }
    request = apply_http_auth(request, &server.auth)?;
    let response = request
        .send()
        .await
        .map_err(|e| format!("MCP initialized notification failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "MCP initialized notification returned HTTP {}",
            response.status().as_u16()
        ));
    }
    Ok(())
}

fn collect_payloads(text: &str, content_type: &str, out: &mut Vec<Value>) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            push_payload(value, out);
        }
        return;
    }
    if content_type.contains("text/event-stream") || trimmed.contains("data:") {
        for line in trimmed.lines() {
            let Some(data) = line.trim().strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                continue;
            }
            if let Ok(value) = serde_json::from_str::<Value>(data) {
                push_payload(value, out);
            }
        }
    }
}

fn push_payload(value: Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => out.extend(items),
        other => out.push(other),
    }
}

fn select_payload(text: &str, content_type: &str, expected_id: Option<&Value>) -> Option<Value> {
    let mut candidates = Vec::new();
    collect_payloads(text, content_type, &mut candidates);
    if let Some(expected) = expected_id {
        if let Some(found) = candidates
            .iter()
            .find(|value| value.get("id") == Some(expected))
        {
            return Some(found.clone());
        }
    }
    candidates.into_iter().next()
}

fn is_legacy_signal(status: reqwest::StatusCode, payload: Option<&Value>) -> bool {
    if matches!(status.as_u16(), 404 | 405 | 501) {
        return true;
    }
    match payload {
        None => true,
        Some(value) => !looks_like_jsonrpc(value),
    }
}

pub(in super::super) async fn http_initialize(
    client: &reqwest::Client,
    server: &McpServer,
) -> Result<HttpInit, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let body = jsonrpc_request("gb-init", "initialize", initialize_params());
    let reply = post_rpc(client, server, None, None, &body, timeout_secs).await?;
    if !reply.status.is_success() {
        if matches!(reply.status.as_u16(), 404 | 405 | 501) {
            return Ok(HttpInit::Legacy);
        }
        return Err(format!(
            "MCP initialize returned HTTP {}",
            reply.status.as_u16()
        ));
    }
    if is_legacy_signal(reply.status, reply.payload.as_ref()) {
        return Ok(HttpInit::Legacy);
    }
    let payload = reply
        .payload
        .as_ref()
        .ok_or_else(|| "MCP initialize returned an empty response".to_string())?;
    let mut init = parse_initialize_info(payload, "gb-init")?;
    init.session_id = reply.session_id;
    let initialized = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    post_notification(
        client,
        server,
        init.session_id.as_deref(),
        &init.protocol_version,
        &initialized,
        timeout_secs,
    )
    .await?;
    Ok(HttpInit::JsonRpc(init))
}

pub(in super::super) async fn http_list_tools(
    client: &reqwest::Client,
    server: &McpServer,
    init: &InitInfo,
) -> Result<Vec<McpTool>, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: std::collections::HashSet<String> = std::collections::HashSet::new();
    for page in 0..MAX_TOOL_PAGES {
        let mut params = serde_json::Map::new();
        if let Some(cursor) = cursor.as_ref() {
            params.insert("cursor".to_string(), Value::String(cursor.clone()));
        }
        let id = format!("gb-tools-{page}");
        let body = jsonrpc_request(&id, "tools/list", Value::Object(params));
        let reply = post_rpc(
            client,
            server,
            init.session_id.as_deref(),
            Some(&init.protocol_version),
            &body,
            timeout_secs,
        )
        .await?;
        if !reply.status.is_success() {
            return Err(format!(
                "MCP tools/list returned HTTP {}",
                reply.status.as_u16()
            ));
        }
        let payload = reply
            .payload
            .as_ref()
            .ok_or_else(|| "MCP tools/list returned an invalid response".to_string())?;
        let expected = Value::String(id);
        let (page_tools, next_cursor) = parse_tools_list(payload, &expected)?;
        for tool in page_tools {
            if !tools.iter().any(|existing: &McpTool| existing.name == tool.name) {
                tools.push(tool);
            }
        }
        match next_cursor {
            Some(next) => {
                if !seen_cursors.insert(next.clone()) {
                    return Err("MCP tools/list pagination cursor repeated".to_string());
                }
                cursor = Some(next);
            }
            None => return Ok(tools),
        }
    }
    Err("MCP tools/list exceeded the page bound".to_string())
}

pub(in super::super) async fn http_legacy_list_tools(
    client: &reqwest::Client,
    server: &McpServer,
) -> Result<Vec<McpTool>, String> {
    let url = format!("{}/tools/list", endpoint_base(server));
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let request = apply_http_auth(
        client
            .get(&url)
            .timeout(tokio::time::Duration::from_secs(timeout_secs)),
        &server.auth,
    )?;
    let response = request
        .send()
        .await
        .map_err(|e| format!("MCP legacy list request failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "MCP legacy tools/list returned HTTP {}",
            response.status().as_u16()
        ));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let text = response
        .text()
        .await
        .map_err(|e| format!("MCP legacy list read failed: {e}"))?;
    let value = parse_json_text(&text, &content_type)?;
    let items = value
        .as_array()
        .cloned()
        .or_else(|| value.get("tools").and_then(Value::as_array).cloned())
        .ok_or_else(|| "MCP legacy tools/list returned an invalid response".to_string())?;
    Ok(items.iter().filter_map(parse_tool).collect())
}

fn parse_json_text(text: &str, content_type: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("MCP server returned an empty JSON response".to_string());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return serde_json::from_str::<Value>(trimmed)
            .map_err(|_| "MCP server returned an invalid JSON response".to_string());
    }
    select_payload(text, content_type, None)
        .ok_or_else(|| "MCP server returned an invalid JSON response".to_string())
}

pub(in super::super) async fn http_call_tool(
    client: &reqwest::Client,
    server: &McpServer,
    request: &McpRequest,
    init: &InitInfo,
) -> Result<McpResponse, String> {
    let timeout_secs = request
        .timeout_seconds
        .unwrap_or(server.connection.timeout_seconds)
        .max(1) as u64;
    let body = jsonrpc_request(
        &request.id,
        "tools/call",
        serde_json::json!({
            "name": request.tool,
            "arguments": request.arguments,
        }),
    );
    let reply = post_rpc(
        client,
        server,
        init.session_id.as_deref(),
        Some(&init.protocol_version),
        &body,
        timeout_secs,
    )
    .await?;
    if !reply.status.is_success() {
        return Ok(http_error_response(
            request.id.clone(),
            reply.status.as_u16(),
            "MCP tools/call",
        ));
    }
    let payload = reply
        .payload
        .as_ref()
        .ok_or_else(|| "MCP tools/call returned an invalid response".to_string())?;
    let expected = Value::String(request.id.clone());
    if validate_rpc_envelope(payload, Some(&expected)).is_err() {
        return Err("MCP tools/call returned an invalid JSON-RPC response".to_string());
    }
    if let Some(error) = rpc_error_message(payload) {
        return Ok(McpResponse {
            id: request.id.clone(),
            success: false,
            result: None,
            error: Some(McpError {
                code: "JSON_RPC_ERROR".to_string(),
                message: error,
                details: payload.get("error").cloned(),
                retryable: false,
            }),
            metadata: McpResponseMetadata {
                duration_ms: 0,
                server_version: None,
                rate_limit_remaining: None,
                rate_limit_reset: None,
            },
        });
    }
    let result = parse_tool_result(payload, &expected)?;
    Ok(response_from_rpc_result(request.id.clone(), result))
}

pub(in super::super) async fn http_legacy_call_tool(
    client: &reqwest::Client,
    server: &McpServer,
    request: &McpRequest,
    timeout_secs: u64,
) -> Result<McpResponse, String> {
    let url = format!("{}/tools/call", endpoint_base(server));
    let body = serde_json::json!({
        "name": request.tool,
        "arguments": request.arguments
    });
    let req = apply_http_auth(
        client
            .post(&url)
            .timeout(tokio::time::Duration::from_secs(timeout_secs.max(1)))
            .json(&body),
        &server.auth,
    )?;
    let response = req
        .send()
        .await
        .map_err(|e| format!("MCP legacy call request failed: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Ok(http_error_response(
            request.id.clone(),
            status.as_u16(),
            "MCP legacy tools/call",
        ));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let text = response
        .text()
        .await
        .map_err(|e| format!("MCP legacy call read failed: {e}"))?;
    let value = parse_json_text(&text, &content_type)?;
    Ok(McpResponse {
        id: request.id.clone(),
        success: true,
        result: Some(value),
        error: None,
        metadata: McpResponseMetadata {
            duration_ms: 0,
            server_version: None,
            rate_limit_remaining: None,
            rate_limit_reset: None,
        },
    })
}

fn http_error_response(id: String, status: u16, label: &str) -> McpResponse {
    McpResponse {
        id,
        success: false,
        result: None,
        error: Some(McpError {
            code: format!("HTTP_{status}"),
            message: format!("{label} returned HTTP {status}"),
            details: None,
            retryable: status >= 500,
        }),
        metadata: McpResponseMetadata {
            duration_ms: 0,
            server_version: None,
            rate_limit_remaining: None,
            rate_limit_reset: None,
        },
    }
}
