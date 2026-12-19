//! Stdio MCP transport: JSON-RPC lines over stdin/stdout (#4345).

use super::super::*;
use super::*;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{timeout_at, Duration, Instant};

fn split_command_line(value: &str) -> (String, Vec<String>) {
    let normalized =
        if value.contains(':') && !value.starts_with("http") && !value.starts_with('/') {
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
    let command = crate::keywords::mcp_client::validate_stdio_command::validate_stdio_command(&command)
        .map_err(|e| e.to_string())?;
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
            .map_err(|e| format!("MCP stdio write failed: {e}"))?;
        self.stdin
            .flush()
            .await
            .map_err(|e| format!("MCP stdio flush failed: {e}"))?;
        Ok(())
    }

    async fn read_response(&mut self, id: &str, timeout_secs: u64) -> Result<Value, String> {
        let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
        for _ in 0..MAX_LINES_PER_RESPONSE {
            let mut line = String::new();
            let read = timeout_at(deadline, self.stdout.read_line(&mut line))
                .await
                .map_err(|_| "MCP stdio response timed out".to_string())?
                .map_err(|e| format!("MCP stdio read failed: {e}"))?;
            if read == 0 {
                return Err("MCP stdio process closed stdout".to_string());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let is_response = value.get("id").and_then(Value::as_str) == Some(id)
                && (value.get("result").is_some() || value.get("error").is_some());
            if is_response {
                return Ok(value);
            }
        }
        Err("MCP stdio produced no matching response".to_string())
    }

    async fn initialize(&mut self, timeout_secs: u64) -> Result<InitInfo, String> {
        let init = jsonrpc_request("gb-init", "initialize", initialize_params());
        self.send(&init).await?;
        let response = self.read_response("gb-init", timeout_secs).await?;
        let init_info = parse_initialize_info(&response, "gb-init")?;
        let initialized = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        self.send(&initialized).await?;
        Ok(init_info)
    }

    async fn close(mut self) {
        drop(self.stdin);
        let _ = timeout_at(
            Instant::now() + Duration::from_millis(500),
            self.child.wait(),
        )
        .await;
        let _ = self.child.start_kill();
    }
}

pub(in super::super) async fn stdio_list_tools(server: &McpServer) -> Result<Vec<McpTool>, String> {
    let timeout_secs = server.connection.timeout_seconds.max(1) as u64;
    let mut session = StdioSession::start(server).await?;
    let init = match session.initialize(timeout_secs).await {
        Ok(init) => init,
        Err(error) => {
            session.close().await;
            return Err(error);
        }
    };
    if !init.capabilities.tools {
        session.close().await;
        return Err("MCP server does not advertise the tools capability".to_string());
    }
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
        let expected = Value::String(id);
        let (page_tools, next_cursor) = match parse_tools_list(&response, &expected) {
            Ok(parsed) => parsed,
            Err(error) => {
                session.close().await;
                return Err(error);
            }
        };
        for tool in page_tools {
            if !tools.iter().any(|existing: &McpTool| existing.name == tool.name) {
                tools.push(tool);
            }
        }
        match next_cursor {
            Some(next) => {
                if !seen_cursors.insert(next.clone()) {
                    session.close().await;
                    return Err("MCP tools/list pagination cursor repeated".to_string());
                }
                cursor = Some(next);
            }
            None => {
                session.close().await;
                return Ok(tools);
            }
        }
    }
    session.close().await;
    Err("MCP tools/list exceeded the page bound".to_string())
}

pub(in super::super) async fn stdio_call_tool(
    server: &McpServer,
    request: &McpRequest,
) -> Result<McpResponse, String> {
    let timeout_secs = request
        .timeout_seconds
        .unwrap_or(server.connection.timeout_seconds)
        .max(1) as u64;
    let mut session = StdioSession::start(server).await?;
    let init = match session.initialize(timeout_secs).await {
        Ok(init) => init,
        Err(error) => {
            session.close().await;
            return Err(error);
        }
    };
    if !init.capabilities.tools {
        session.close().await;
        return Err("MCP server does not advertise the tools capability".to_string());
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
    let expected = Value::String(request.id.clone());
    if validate_rpc_envelope(&response, Some(&expected)).is_err() {
        return Err("MCP tools/call returned an invalid JSON-RPC response".to_string());
    }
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
    let result = parse_tool_result(&response, &expected)?;
    Ok(response_from_rpc_result(request.id.clone(), result))
}
