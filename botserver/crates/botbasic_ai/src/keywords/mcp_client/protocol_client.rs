//! MCP client lifecycle entry points (#4345).

use super::super::*;
use super::*;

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
    match &connection.connection_type {
        ConnectionType::Http => {
            let client = reqwest::Client::builder()
                .timeout(tokio::time::Duration::from_secs(timeout_seconds.max(1) as u64))
                .build()
                .map_err(|e| format!("MCP HTTP client: {e}"))?;
            match http_initialize(&client, &server).await? {
                HttpInit::JsonRpc(init) => {
                    if !init.capabilities.tools {
                        return Err("MCP server does not advertise the tools capability".to_string());
                    }
                    http_list_tools(&client, &server, &init).await
                }
                HttpInit::Legacy => http_legacy_list_tools(&client, &server).await,
            }
        }
        ConnectionType::Stdio => stdio_list_tools(&server).await,
        ConnectionType::WebSocket => Err("MCP WebSocket transport is not supported".to_string()),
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
    match &connection.connection_type {
        ConnectionType::Http => {
            let effective_timeout = request
                .timeout_seconds
                .unwrap_or(connection.timeout_seconds)
                .max(1) as u64;
            let client = reqwest::Client::builder()
                .timeout(tokio::time::Duration::from_secs(effective_timeout))
                .build()
                .map_err(|e| format!("MCP HTTP client: {e}"))?;
            match http_initialize(&client, &server).await? {
                HttpInit::JsonRpc(init) => {
                    if !init.capabilities.tools {
                        return Err("MCP server does not advertise the tools capability".to_string());
                    }
                    http_call_tool(&client, &server, &request, &init).await
                }
                HttpInit::Legacy => {
                    http_legacy_call_tool(&client, &server, &request, effective_timeout).await
                }
            }
        }
        ConnectionType::Stdio => stdio_call_tool(&server, &request).await,
        ConnectionType::WebSocket => Err("MCP WebSocket transport is not supported".to_string()),
        other => Err(format!("MCP connection type {other:?} is not supported")),
    }
}
