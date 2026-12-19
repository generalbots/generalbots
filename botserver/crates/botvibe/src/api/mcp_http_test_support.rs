//! Shared loopback HTTP harness for #4337 MCP tests.

use super::test_support::*;
use super::{router, VibeApiDeps, VibeSecurityDeps};
use crate::tool_executor::{
    ToolCategory, ToolDescriptor, ToolFuture, ToolHandler, ToolSchema,
};
use crate::types::VibeToolResult;
use axum::extract::Extension;
use axum::http::StatusCode;
use axum::Router;
use botbasic_ai::keywords::mcp_client::{
    ConnectionType, McpAuth, McpAuthType, McpConnection, McpCredentials, McpRequestContext,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) struct TestServer {
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

pub(super) fn test_router(harness: &TestHarness, user: AuthenticatedUser) -> Router {
    let api = harness.api.clone();
    router(VibeApiDeps {
        state: api.state.clone(),
        prompt_manager: api.prompt_manager.clone(),
        tool_executor: api.tool_executor.clone(),
        telemetry: api.telemetry.clone(),
        security: VibeSecurityDeps {
            permissions: api.permissions.clone(),
            skills: api.skills.clone(),
        },
        pool: api.state.db_pool().clone(),
        project_registry: api.project_registry.clone(),
        project_rbac: api.project_rbac.clone(),
    })
    .layer(Extension(user))
}

pub(super) async fn spawn_server(
    harness: &TestHarness,
    user: AuthenticatedUser,
) -> (String, TestServer) {
    let app = test_router(harness, user);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback listener");
    let address = listener.local_addr().expect("listener address");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), TestServer { handle })
}

pub(super) fn http_connection(url: &str) -> McpConnection {
    McpConnection {
        connection_type: ConnectionType::Http,
        url: url.to_string(),
        port: None,
        timeout_seconds: 5,
        max_retries: 0,
        retry_backoff_ms: 0,
        keep_alive: false,
        tls_config: None,
    }
}

pub(super) fn no_auth() -> McpAuth {
    McpAuth {
        auth_type: McpAuthType::None,
        credentials: McpCredentials::None,
    }
}

pub(super) fn request_context() -> McpRequestContext {
    McpRequestContext {
        session_id: String::new(),
        bot_id: String::new(),
        user_id: String::new(),
        task_id: None,
        step_id: None,
        correlation_id: None,
        role: String::new(),
        granted_permissions: Vec::new(),
        approval_granted: true,
        destructive_consent_granted: true,
    }
}

pub(super) fn ok_handler() -> ToolHandler {
    Arc::new(
        |_args: Value, _state: &dyn crate::types::VibeState| -> ToolFuture {
            Box::pin(async {
                VibeToolResult {
                    success: true,
                    data: json!({"ok": true}),
                    error: None,
                    latency_ms: 0,
                }
            })
        },
    )
}

pub(super) async fn register_pagination_tools(harness: &TestHarness) {
    for index in 0..55 {
        let name = format!("fixture/http-{index:02}");
        let descriptor = ToolDescriptor {
            schema: ToolSchema::new(name, format!("HTTP fixture tool {index}"))
                .with_parameters(json!({"type": "object", "properties": {}})),
            category: ToolCategory::Deployment,
        };
        harness.registry.register(descriptor, ok_handler()).await;
    }
}

pub(super) async fn post_json(
    client: &reqwest::Client,
    url: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = client
        .post(url)
        .json(&body)
        .send()
        .await
        .expect("HTTP JSON-RPC request");
    let status = response.status();
    let bytes = response.bytes().await.expect("HTTP response bytes");
    let value: Value = serde_json::from_slice(&bytes).expect("JSON-RPC response JSON");
    (status, value)
}
