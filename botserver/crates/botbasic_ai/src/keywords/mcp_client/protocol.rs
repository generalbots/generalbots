//! Standard JSON-RPC MCP transport helpers (HTTP + stdio).

use super::*;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{timeout, Duration};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const MAX_TOOL_PAGES: usize = 50;
const MAX_LINES_PER_RESPONSE: usize = 200;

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
        meta.resource_uri.is_some() || meta.csp.is_some() || !meta.permissions.is_empty() || meta.domain.is_some()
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
            } else if let Some(data) = item.get("data").and_then(Value::as_str) {
                parts.push(format!(
                    "[{} data]",
                    item.get("mimeType").and_then(Value::as_str).unwrap_or("binary")
                ));
                let _ = data;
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
) -> reqwest::RequestBuilder {
    match &auth.credentials {
        McpCredentials::ApiKey {
            header_name,
            key_ref,
        } => {
            request = request.header(header_name.as_str(), key_ref.as_str());
        }
        McpCredentials::Bearer { token_ref } => {
            request = request.bearer_auth(token_ref);
        }
        McpCredentials::Basic {
            username_ref,
            password_ref,
        } => {
            request = request.basic_auth(username_ref, Some(password_ref));
        }
        _ => {}
    }
    request
}

fn endpoint_base(server: &McpServer) -> String {
    server.connection.url.trim_end_matches('/').to_string()
}

async fn parse_response_body(resp: reqwest::Response) -> Result<Value, String> {
    let text = resp.text().await.map_err(|e| format!("MCP response read: {e}"))?;
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    if text.trim_start().starts_with("event:") || text.contains("\ndata:") || text.starts_with("data:") {
        let mut last = Value::Null;
        for line in text.lines() {
            if let Some(payload) = line.strip_prefix("data:") {
                let payload = payload.trim();
                if payload.is_empty() || payload == "[DONE]" {
                    continue;
                }
                if let Ok(value) = serde_json::from_str::<Value>(payload) {
                    last = value;
                }
            }
        }
        return Ok(last);
    }
    serde_json::from_str::<Value>(&text).map_err(|e| format!("MCP response JSON: {e}"))
}

async fn post_jsonrpc(
    client: &reqwest::Client,
    server: &McpServer,
    session_id: Option<&str>,
    body: &Value,
    timeout_secs: u64,
) -> Result<(reqwest::StatusCode, Value), String> {
    let url = endpoint_base(server);
    let mut request = client
        .post(&url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .header("MCP-Protocol-Version", MCP_PROTOCOL_VERSION)
        .timeout(Duration::from_secs(timeout_secs.max(1)))
        .json(body);
    if let Some(session) = session_id.filter(|value| !value.is_empty()) {
        request = request.header("Mcp-Session-Id", session);
    }
    request = apply_http_auth(request, &server.auth);
    let response = request.send().await.map_err(|e| format!("MCP HTTP request: {e}"))?;
    let status = response.status();
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let value = parse_response_body(response).await.unwrap_or(Value::Null);
    if let Some(session) = session {
        if let Some(object) = value.as_object() {
            let mut object = object.clone();
            object.insert("__gb_session_id".to_string(), Value::String(session));
            return Ok((status, Value::Object(object)));
        }
        return Ok((status, serde_json::json!({ "__gb_session_id": session })));
    }
    Ok((status, value))
}

fn extract_session(value: &Value) -> Option<String> {
    value
        .get("__gb_session_id")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn looks_like_jsonrpc(value: &Value) -> bool {
    value.get("jsonrpc").is_some() || value.get("result").is_some() || value.get("error").is_some()
}

pub(super) enum HttpInit {
    JsonRpc { session_id: Option<String> },
    Legacy,
}

pub(super) async fn http_initialize(
    client: &reqwest::Client,
    server: &McpServer,
) -> Result<HttpInit, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let body = jsonrpc_request("gb-init", "initialize", initialize_params());
    let (status, value) = post_jsonrpc(client, server, None, &body, timeout_secs).await?;
    if !status.is_success() {
        if matches!(status.as_u16(), 404 | 405 | 501) {
            return Ok(HttpInit::Legacy);
        }
        return Err(format!("MCP initialize HTTP {}", status.as_u16()));
    }
    if value.is_null() {
        return Ok(HttpInit::Legacy);
    }
    if !looks_like_jsonrpc(&value) {
        return Ok(HttpInit::Legacy);
    }
    if let Some(error) = rpc_error_message(&value) {
        return Err(error);
    }
    let session_id = extract_session(&value);
    let initialized = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let _ = post_jsonrpc(client, server, session_id.as_deref(), &initialized, timeout_secs).await;
    Ok(HttpInit::JsonRpc { session_id })
}

pub(super) async fn http_list_tools(
    client: &reqwest::Client,
    server: &McpServer,
    session_id: Option<&str>,
) -> Result<Vec<McpTool>, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    for page in 0..MAX_TOOL_PAGES {
        let mut params = serde_json::Map::new();
        if let Some(cursor) = cursor.as_ref() {
            params.insert("cursor".to_string(), Value::String(cursor.clone()));
        }
        let body = jsonrpc_request(
            &format!("gb-tools-{page}"),
            "tools/list",
            Value::Object(params),
        );
        let (status, value) =
            post_jsonrpc(client, server, session_id, &body, timeout_secs).await?;
        if !status.is_success() {
            return Err(format!("MCP tools/list HTTP {}", status.as_u16()));
        }
        if let Some(error) = rpc_error_message(&value) {
            return Err(error);
        }
        let result = value.get("result").unwrap_or(&Value::Null);
        if let Some(items) = result.get("tools").and_then(Value::as_array) {
            for item in items {
                if let Some(tool) = parse_tool(item) {
                    if !tools.iter().any(|existing: &McpTool| existing.name == tool.name) {
                        tools.push(tool);
                    }
                }
            }
        }
        cursor = result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    Ok(tools)
}

pub(super) async fn http_legacy_list_tools(
    client: &reqwest::Client,
    server: &McpServer,
) -> Result<Vec<McpTool>, String> {
    let url = format!("{}/tools/list", endpoint_base(server));
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let request = apply_http_auth(
        client
            .get(&url)
            .timeout(Duration::from_secs(timeout_secs)),
        &server.auth,
    );
    let response = request.send().await.map_err(|e| format!("MCP legacy list: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("MCP legacy tools/list HTTP {}", response.status().as_u16()));
    }
    let value = parse_response_body(response).await?;
    let items = value
        .as_array()
        .cloned()
        .or_else(|| value.get("tools").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    Ok(items.iter().filter_map(parse_tool).collect())
}

pub(super) async fn http_call_tool(
    client: &reqwest::Client,
    server: &McpServer,
    request: &McpRequest,
    session_id: Option<&str>,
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
    let (status, value) = post_jsonrpc(client, server, session_id, &body, timeout_secs).await?;
    if !status.is_success() {
        if matches!(status.as_u16(), 404 | 405 | 501) {
            return http_legacy_call_tool(client, server, request, timeout_secs).await;
        }
        return Ok(McpResponse {
            id: request.id.clone(),
            success: false,
            result: None,
            error: Some(McpError {
                code: format!("HTTP_{}", status.as_u16()),
                message: format!("MCP tools/call returned HTTP {}", status.as_u16()),
                details: None,
                retryable: status.as_u16() >= 500,
            }),
            metadata: McpResponseMetadata {
                duration_ms: 0,
                server_version: None,
                rate_limit_remaining: None,
                rate_limit_reset: None,
            },
        });
    }
    if !looks_like_jsonrpc(&value) {
        return Ok(McpResponse {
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
        });
    }
    if let Some(error) = rpc_error_message(&value) {
        return Ok(McpResponse {
            id: request.id.clone(),
            success: false,
            result: None,
            error: Some(McpError {
                code: "JSON_RPC_ERROR".to_string(),
                message: error,
                details: value.get("error").cloned(),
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
    let result = value.get("result").cloned().unwrap_or(Value::Null);
    Ok(response_from_rpc_result(request.id.clone(), result))
}

async fn http_legacy_call_tool(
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
            .timeout(Duration::from_secs(timeout_secs))
            .json(&body),
        &server.auth,
    );
    let response = req.send().await.map_err(|e| format!("MCP legacy call: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Ok(McpResponse {
            id: request.id.clone(),
            success: false,
            result: None,
            error: Some(McpError {
                code: format!("HTTP_{}", status.as_u16()),
                message: format!("MCP legacy tools/call returned HTTP {}", status.as_u16()),
                details: None,
                retryable: status.as_u16() >= 500,
            }),
            metadata: McpResponseMetadata {
                duration_ms: 0,
                server_version: None,
                rate_limit_remaining: None,
                rate_limit_reset: None,
            },
        });
    }
    let value = parse_response_body(response).await?;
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

fn split_command_line(value: &str) -> (String, Vec<String>) {
    let normalized = if value.contains(':') && !value.starts_with("http") && !value.starts_with('/') {
        if let Some((command, rest)) = value.split_once(':') {
            if !command.contains(' ') {
                format!("{command} {rest}")
            } else {
                value.to_string()
            }
        } else {
            value.to_string()
        }
    } else {
        value.to_string()
    };
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in normalized.chars() {
        match ch {
            '"' | '\'' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                } else {
                    current.push(ch);
                }
            }
            c if c.is_whitespace() && quote.is_none() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    let command = tokens.first().cloned().unwrap_or_default();
    (command, tokens.into_iter().skip(1).collect())
}

async fn spawn_stdio(server: &McpServer) -> Result<tokio::process::Child, String> {
    let (command, args) = split_command_line(&server.connection.url);
    let command = validate_stdio_command(&command).map_err(|e| e.to_string())?;
    let mut safe = SafeCommand::new(command).map_err(|e| e.to_string())?;
    for arg in args {
        safe = safe
            .arg(&arg)
            .map_err(|e| format!("MCP stdio argument rejected: {e}"))?;
    }
    let std_command = safe.into_std_command();
    let mut cmd = tokio::process::Command::from(std_command);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd.spawn().map_err(|e| format!("MCP stdio spawn: {e}"))
}

struct StdioSession {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    stdout: BufReader<tokio::process::ChildStdout>,
}

impl StdioSession {
    async fn start(server: &McpServer) -> Result<Self, String> {
        let mut child = spawn_stdio(server).await?;
        let stdin = child.stdin.take().ok_or("MCP stdio stdin unavailable")?;
        let stdout = child
            .stdout
            .take()
            .map(BufReader::new)
            .ok_or("MCP stdio stdout unavailable")?;
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    async fn send(&mut self, value: &Value) -> Result<(), String> {
        let mut line = serde_json::to_string(value).map_err(|e| e.to_string())?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("MCP stdio write: {e}"))?;
        self.stdin
            .flush()
            .await
            .map_err(|e| format!("MCP stdio flush: {e}"))?;
        Ok(())
    }

    async fn read_response(&mut self, id: &str, timeout_secs: u64) -> Result<Value, String> {
        for _ in 0..MAX_LINES_PER_RESPONSE {
            let mut line = String::new();
            let read = timeout(
                Duration::from_secs(timeout_secs.max(1)),
                self.stdout.read_line(&mut line),
            )
            .await
            .map_err(|_| "MCP stdio response timed out".to_string())?
            .map_err(|e| format!("MCP stdio read: {e}"))?;
            if read == 0 {
                return Err("MCP stdio process closed stdout".to_string());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: Value = match serde_json::from_str(trimmed) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if value.get("jsonrpc").is_some() && value.get("id").and_then(Value::as_str) == Some(id) {
                return Ok(value);
            }
            if value.get("id").and_then(Value::as_str) == Some(id) {
                return Ok(value);
            }
        }
        Err("MCP stdio produced no matching response".to_string())
    }

    async fn initialize(&mut self, timeout_secs: u64) -> Result<(), String> {
        let init = jsonrpc_request("gb-init", "initialize", initialize_params());
        self.send(&init).await?;
        let response = self.read_response("gb-init", timeout_secs).await?;
        if let Some(error) = rpc_error_message(&response) {
            return Err(error);
        }
        let initialized = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        self.send(&initialized).await?;
        Ok(())
    }

    async fn close(mut self) {
        drop(self.stdin);
        let _ = timeout(Duration::from_millis(500), self.child.wait()).await;
        let _ = self.child.start_kill();
    }
}

pub(super) async fn stdio_list_tools(server: &McpServer) -> Result<Vec<McpTool>, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let mut session = StdioSession::start(server).await?;
    if let Err(error) = session.initialize(timeout_secs).await {
        session.close().await;
        return Err(error);
    }
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    for page in 0..MAX_TOOL_PAGES {
        let mut params = serde_json::Map::new();
        if let Some(cursor) = cursor.as_ref() {
            params.insert("cursor".to_string(), Value::String(cursor.clone()));
        }
        let id = format!("gb-tools-{page}");
        let body = jsonrpc_request(&id, "tools/list", Value::Object(params));
        if let Err(error) = session.send(&body).await {
            session.close().await;
            return Err(error);
        }
        let response = match session.read_response(&id, timeout_secs).await {
            Ok(response) => response,
            Err(error) => {
                session.close().await;
                return Err(error);
            }
        };
        if let Some(error) = rpc_error_message(&response) {
            session.close().await;
            return Err(error);
        }
        let result = response.get("result").unwrap_or(&Value::Null);
        if let Some(items) = result.get("tools").and_then(Value::as_array) {
            for item in items {
                if let Some(tool) = parse_tool(item) {
                    if !tools.iter().any(|existing: &McpTool| existing.name == tool.name) {
                        tools.push(tool);
                    }
                }
            }
        }
        cursor = result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    session.close().await;
    Ok(tools)
}

pub(super) async fn stdio_call_tool(
    server: &McpServer,
    request: &McpRequest,
) -> Result<McpResponse, String> {
    let timeout_secs = request
        .timeout_seconds
        .unwrap_or(server.connection.timeout_seconds)
        .max(1) as u64;
    let mut session = StdioSession::start(server).await?;
    if let Err(error) = session.initialize(timeout_secs).await {
        session.close().await;
        return Err(error);
    }
    let body = jsonrpc_request(
        &request.id,
        "tools/call",
        serde_json::json!({
            "name": request.tool,
            "arguments": request.arguments,
        }),
    );
    if let Err(error) = session.send(&body).await {
        session.close().await;
        return Err(error);
    }
    let response = match session.read_response(&request.id, timeout_secs).await {
        Ok(response) => response,
        Err(error) => {
            session.close().await;
            return Err(error);
        }
    };
    session.close().await;
    if let Some(error) = rpc_error_message(&response) {
        return Ok(McpResponse {
            id: request.id.clone(),
            success: false,
            result: None,
            error: Some(McpError {
                code: "JSON_RPC_ERROR".to_string(),
                message: error,
                details: response.get("error").cloned(),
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
    let result = response.get("result").cloned().unwrap_or(Value::Null);
    Ok(response_from_rpc_result(request.id.clone(), result))
}

fn synthetic_server(
    connection: McpConnection,
    auth: McpAuth,
    timeout_seconds: i32,
) -> McpServer {
    let mut connection = connection;
    if connection.timeout_seconds <= 0 {
        connection.timeout_seconds = timeout_seconds.max(1);
    }
    McpServer {
        id: "vibe-mcp".to_string(),
        name: "vibe-mcp".to_string(),
        description: String::new(),
        server_type: McpServerType::Custom("vibe".to_string()),
        connection,
        auth,
        tools: Vec::new(),
        resources: Vec::new(),
        capabilities: McpCapabilities {
            tools: true,
            resources: false,
            prompts: false,
            logging: false,
            streaming: false,
            cancellation: false,
            custom: HashMap::new(),
        },
        status: McpServerStatus::Active,
        bot_id: "vibe".to_string(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        last_health_check: None,
        health_status: HealthStatus::default(),
        risk_level: ToolRiskLevel::Low,
        requires_approval: false,
    }
}

/// Discovers tools through the standard MCP lifecycle. Kept public for the
/// Vibe project bridge, which owns per-project enablement/caching rules.
pub async fn discover_tools(
    connection: &McpConnection,
    auth: &McpAuth,
    timeout_seconds: i32,
) -> Result<Vec<McpTool>, String> {
    let server = synthetic_server(connection.clone(), auth.clone(), timeout_seconds);
    match connection.connection_type {
        ConnectionType::Http => {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(timeout_seconds.max(1) as u64))
                .build()
                .map_err(|e| format!("MCP HTTP client: {e}"))?;
            match http_initialize(&client, &server).await? {
                HttpInit::JsonRpc { session_id } => {
                    http_list_tools(&client, &server, session_id.as_deref()).await
                }
                HttpInit::Legacy => http_legacy_list_tools(&client, &server).await,
            }
        }
        ConnectionType::Stdio => stdio_list_tools(&server).await,
        ConnectionType::WebSocket => {
            Err("MCP WebSocket transport is not supported".to_string())
        }
        other => Err(format!("MCP connection type {other:?} is not supported")),
    }
}

/// Invokes one remote MCP tool through the same lifecycle (initialize →
/// tools/call), returning structured JSON-RPC / `isError` failures honestly.
pub async fn invoke_tool_remote(
    connection: &McpConnection,
    auth: &McpAuth,
    server_name: &str,
    tool_name: &str,
    arguments: Value,
    timeout_seconds: Option<i32>,
    context: McpRequestContext,
) -> Result<McpResponse, String> {
    let server = synthetic_server(
        connection.clone(),
        auth.clone(),
        timeout_seconds.unwrap_or(connection.timeout_seconds),
    );
    let request = McpRequest {
        id: format!("vibe-{}", uuid::Uuid::new_v4()),
        server: server_name.to_string(),
        tool: tool_name.to_string(),
        arguments,
        context,
        timeout_seconds,
    };
    match connection.connection_type {
        ConnectionType::Http => {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(
                    request
                        .timeout_seconds
                        .unwrap_or(connection.timeout_seconds)
                        .max(1) as u64,
                ))
                .build()
                .map_err(|e| format!("MCP HTTP client: {e}"))?;
            match http_initialize(&client, &server).await? {
                HttpInit::JsonRpc { session_id } => {
                    http_call_tool(&client, &server, &request, session_id.as_deref()).await
                }
                HttpInit::Legacy => {
                    http_call_tool(&client, &server, &request, None).await
                }
            }
        }
        ConnectionType::Stdio => stdio_call_tool(&server, &request).await,
        ConnectionType::WebSocket => {
            Err("MCP WebSocket transport is not supported".to_string())
        }
        other => Err(format!("MCP connection type {other:?} is not supported")),
    }
}
