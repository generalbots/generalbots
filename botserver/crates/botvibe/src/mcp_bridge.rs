//! Project-scoped external MCP tool bridge (#4345).
//!
//! The Vibe project links to a bot through `vibe_projects.payload.bot_id`.
//! Enabled rows in that bot's `mcp.csv` are verified through the shared
//! discovery cache (#4339), expanded with their real JSON schemas through the
//! standard MCP lifecycle, and exposed to the agent loop under collision-safe
//! names. Remote tools never mutate the global built-in registry, so switching
//! projects or disabling a server immediately removes them from discovery and
//! makes stale calls fail closed.


use crate::tool_executor::{ToolCategory, ToolDescriptor, ToolSchema, ToolSchemaExt, ToolSource};
use botbasic_ai::keywords::mcp_client::{
    discover_tools, invoke_tool_remote, ConnectionType, McpAuth, McpAuthType, McpConnection,
    McpCredentials, McpRequestContext, McpServer, McpTool,
};
use botbasic_ai::keywords::mcp_directory::McpCsvLoader;
use botlib::db_pool::DbPool;
use botsources::mcp_discovery;
use botsources::state::McpServerInfo;
use diesel::prelude::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

use crate::mcp_bridge_support::{
    encode_segment, safe_tool_name, validate_schema_arguments,
};
use crate::types::{VibeToolResult, VibeUseCase};
pub(crate) use crate::mcp_bridge_support::is_remote_tool_name;

#[derive(Debug, Clone)]
pub struct RemoteTool {
    pub descriptor: ToolDescriptor,
    pub server: String,
    pub remote_name: String,
    pub connection: McpConnection,
    pub auth: McpAuth,
    pub timeout_seconds: Option<i32>,
    pub requires_approval: bool,
    pub is_destructive: bool,
}

impl RemoteTool {
    pub fn validate_arguments(&self, arguments: &Value) -> Result<(), String> {
        validate_schema_arguments(&self.descriptor.schema.parameters, arguments)
    }
}

struct CachedSchemas {
    fingerprint: String,
    tools: Vec<McpTool>,
}

fn schema_cache() -> &'static Mutex<HashMap<String, CachedSchemas>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedSchemas>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(bot_id: &str, server_name: &str) -> String {
    format!("{bot_id}\u{0}{server_name}")
}

fn project_bot_id(pool: &DbPool, project_id: Option<&str>) -> Option<String> {
    let project_id = Uuid::parse_str(project_id?.trim()).ok()?;
    let mut conn = pool.get().ok()?;
    #[derive(QueryableByName)]
    struct PayloadRow {
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        payload: Value,
    }
    let row = diesel::sql_query("SELECT payload FROM vibe_projects WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .get_result::<PayloadRow>(&mut conn)
        .optional()
        .ok()??;
    let bot_id = row
        .payload
        .get("bot_id")
        .or_else(|| row.payload.get("botId"))
        .and_then(Value::as_str)?
        .trim();
    (!bot_id.is_empty()).then(|| bot_id.to_string())
}

fn connection_type_label(connection: &McpConnection) -> &'static str {
    match connection.connection_type {
        ConnectionType::Http => "http",
        ConnectionType::Stdio => "stdio",
        ConnectionType::WebSocket => "websocket",
        ConnectionType::Grpc => "grpc",
        ConnectionType::UnixSocket => "unix_socket",
        ConnectionType::Tcp => "tcp",
    }
}

fn server_info(server: &McpServer) -> McpServerInfo {
    let (auth_type, auth_header, auth_ref) = match (&server.auth.credentials, &server.auth.auth_type)
    {
        (McpCredentials::ApiKey { header_name, key_ref }, _) => {
            ("api_key".to_string(), header_name.clone(), key_ref.clone())
        }
        (McpCredentials::Bearer { token_ref }, _) => {
            ("bearer".to_string(), "Authorization".to_string(), token_ref.clone())
        }
        (McpCredentials::Basic { username_ref, .. }, _) => {
            ("basic".to_string(), "Authorization".to_string(), username_ref.clone())
        }
        (_, McpAuthType::ApiKey) => {
            ("api_key".to_string(), "X-API-Key".to_string(), String::new())
        }
        (_, McpAuthType::Bearer) => (
            "bearer".to_string(),
            "Authorization".to_string(),
            String::new(),
        ),
        _ => ("none".to_string(), String::new(), String::new()),
    };
    McpServerInfo {
        id: server.id.clone(),
        name: server.name.clone(),
        description: server.description.clone(),
        server_type: "custom".to_string(),
        status: "active".to_string(),
        enabled: true,
        tools: Vec::new(),
        connection_type: connection_type_label(&server.connection).to_string(),
        url: server.connection.url.clone(),
        timeout_seconds: server.connection.timeout_seconds.clamp(1, 60) as u64,
        auth_type,
        auth_header,
        auth_ref,
    }
}

fn server_snapshot_fingerprint(server: &McpServer, info: &McpServerInfo) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        info.connection_type,
        info.url,
        info.timeout_seconds,
        info.auth_type,
        info.auth_header,
        info.auth_ref,
        server.description,
        server.status == botbasic_ai::keywords::mcp_client::McpServerStatus::Active
    )
}

async fn discovered_servers(bot_id: &str) -> Vec<(McpServer, Vec<McpTool>)> {
    let work_path = botlib::work_path::get_work_path();
    let loader = McpCsvLoader::new(&work_path, bot_id);
    let loaded = loader.load();
    let mut servers: Vec<McpServer> = loaded
        .servers
        .into_iter()
        .filter(|server| {
            server.status == botbasic_ai::keywords::mcp_client::McpServerStatus::Active
        })
        .collect();
    servers.sort_by(|left, right| left.name.cmp(&right.name));
    servers.dedup_by(|left, right| left.name == right.name);
    let mut results = Vec::new();
    for server in servers {
        let info = server_info(&server);
        let mut snapshot = mcp_discovery::snapshot(bot_id, &info);
        let needs_probe = snapshot.health == "unchecked"
            || (snapshot.health == "stale"
                && snapshot
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("configuration changed")));
        if needs_probe {
            snapshot = mcp_discovery::probe_and_record(bot_id, &info).await;
        }
        if snapshot.health != "connected" || !snapshot.tools_active {
            log::debug!(
                "Vibe MCP: skipping server '{}' for bot {bot_id}: {}",
                server.name,
                snapshot
                    .error
                    .as_deref()
                    .unwrap_or(snapshot.health.as_str())
            );
            continue;
        }
        let allowed: HashSet<String> = snapshot.tools.into_iter().map(|tool| tool.name).collect();
        if allowed.is_empty() {
            continue;
        }
        let key = cache_key(bot_id, &server.name);
        let fingerprint = format!(
            "{}|{}",
            server_snapshot_fingerprint(&server, &info),
            snapshot.last_checked.as_deref().unwrap_or("")
        );
        let cached = schema_cache()
            .lock()
            .ok()
            .and_then(|guard| {
                guard.get(&key).filter(|entry| entry.fingerprint == fingerprint).map(
                    |entry| entry.tools.clone(),
                )
            });
        let tools = match cached {
            Some(tools) => tools,
            None => {
                let timeout = server.connection.timeout_seconds.clamp(1, 60);
                match discover_tools(&server.connection, &server.auth, timeout).await {
                    Ok(tools) => {
                        if let Ok(mut guard) = schema_cache().lock() {
                            guard.insert(
                                key,
                                CachedSchemas {
                                    fingerprint,
                                    tools: tools.clone(),
                                },
                            );
                        }
                        tools
                    }
                    Err(error) => {
                        log::warn!(
                            "Vibe MCP: tool schema discovery failed for '{}' (bot {bot_id}): {error}",
                            server.name
                        );
                        continue;
                    }
                }
            }
        };
        let tools: Vec<McpTool> = tools
            .into_iter()
            .filter(|tool| allowed.contains(&tool.name))
            .collect();
        if !tools.is_empty() {
            results.push((server, tools));
        }
    }
    results
}

pub async fn remote_tools_for_project(
    pool: &DbPool,
    project_id: Option<&str>,
    local: &[ToolDescriptor],
) -> Vec<RemoteTool> {
    let Some(bot_id) = project_bot_id(pool, project_id) else {
        return Vec::new();
    };
    let mut used_canonical: HashSet<String> = local
        .iter()
        .map(|descriptor| descriptor.schema.name.clone())
        .collect();
    let mut used_wire: HashSet<String> = local
        .iter()
        .map(|descriptor| crate::agent_loop::sanitize_tool_name_for_llm(&descriptor.schema.name))
        .collect();
    let mut remote = Vec::new();
    for (server, tools) in discovered_servers(&bot_id).await {
        let mut tools = tools;
        tools.sort_by(|left, right| left.name.cmp(&right.name));
        for tool in tools {
            let tool_name = safe_tool_name(
                &server.name,
                &tool.name,
                &mut used_canonical,
                &mut used_wire,
            );
            let parameters = match tool.input_schema.clone() {
                Value::Object(map) => Value::Object(map),
                _ => serde_json::json!({"type": "object", "properties": {}}),
            };
            let requires_approval = tool.requires_approval
                || server.requires_approval
                || tool.is_destructive
                || tool.risk_level >= botbasic_ai::keywords::mcp_client::ToolRiskLevel::High;
            let description = if tool.description.trim().is_empty() {
                format!("Tool {} from external MCP server {}", tool.name, server.name)
            } else {
                format!("{} (MCP server: {})", tool.description.trim(), server.name)
            };
            let schema = ToolSchema::new(tool_name.clone(), description)
                .with_parameters(parameters)
                .with_approval_if(requires_approval)
                .with_use_cases(Vec::new())
                .with_source(ToolSource::Mcp {
                    server: server.name.clone(),
                    tool: tool.name.clone(),
                });
            remote.push(RemoteTool {
                descriptor: ToolDescriptor {
                    schema,
                    category: ToolCategory::Mcp,
                },
                server: server.name.clone(),
                remote_name: tool.name.clone(),
                connection: server.connection.clone(),
                auth: server.auth.clone(),
                timeout_seconds: tool.timeout_seconds,
                requires_approval,
                is_destructive: tool.is_destructive,
            });
        }
    }
    remote
}

pub async fn find_remote_tool(
    pool: &DbPool,
    project_id: Option<&str>,
    tool_name: &str,
    local: &[ToolDescriptor],
) -> Option<RemoteTool> {
    if !is_remote_tool_name(tool_name) {
        return None;
    }
    remote_tools_for_project(pool, project_id, local)
        .await
        .into_iter()
        .find(|tool| tool.descriptor.schema.name == tool_name)
}

pub async fn execute_remote_tool(
    pool: &DbPool,
    project_id: Option<&str>,
    tool_name: &str,
    arguments: Value,
    local: &[ToolDescriptor],
    approved: bool,
) -> VibeToolResult {
    let Some(tool) = find_remote_tool(pool, project_id, tool_name, local).await else {
        return VibeToolResult {
            success: false,
            data: Value::Null,
            error: Some(format!(
                "External MCP tool '{tool_name}' is no longer available for the selected project (disabled, removed, or discovery failed)"
            )),
            latency_ms: 0,
        };
    };
    if let Err(error) = tool.validate_arguments(&arguments) {
        return VibeToolResult {
            success: false,
            data: Value::Null,
            error: Some(error),
            latency_ms: 0,
        };
    }
    let context = McpRequestContext {
        session_id: String::new(),
        bot_id: String::new(),
        user_id: String::new(),
        task_id: None,
        step_id: None,
        correlation_id: None,
        role: String::new(),
        granted_permissions: Vec::new(),
        approval_granted: approved || !tool.requires_approval,
        destructive_consent_granted: approved || !tool.is_destructive,
    };
    match invoke_tool_remote(
        &tool.connection,
        &tool.auth,
        &tool.server,
        &tool.remote_name,
        arguments,
        tool.timeout_seconds,
        context,
    )
    .await
    {
        Ok(response) if response.success => VibeToolResult {
            success: true,
            data: response.result.unwrap_or(Value::Null),
            error: None,
            latency_ms: response.metadata.duration_ms.max(0) as u64,
        },
        Ok(response) => {
            let error = response
                .error
                .map(|error| error.message)
                .unwrap_or_else(|| "external MCP tool reported failure".to_string());
            VibeToolResult {
                success: false,
                data: response.result.unwrap_or(Value::Null),
                error: Some(error),
                latency_ms: response.metadata.duration_ms.max(0) as u64,
            }
        }
        Err(error) => VibeToolResult {
            success: false,
            data: Value::Null,
            error: Some(error),
            latency_ms: 0,
        },
    }
}

