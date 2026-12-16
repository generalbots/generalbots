use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotQuery {
    pub bot_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolView {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerResponse {
    pub id: String,
    pub name: String,
    pub description: String,
    pub server_type: String,
    pub status: String,
    pub enabled: bool,
    #[serde(default)]
    pub tools_count: Option<usize>,
    pub source: String,
    pub tags: Vec<String>,
    pub requires_approval: bool,
    #[serde(default)]
    pub ui_resources: Vec<McpUiResourceView>,
    /// Verified discovery state (#4339): unchecked | connected | unavailable |
    /// stale | disabled. Saved configuration alone is never "connected".
    #[serde(default)]
    pub health: String,
    #[serde(default)]
    pub reachable: Option<bool>,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub tools: Vec<McpToolView>,
    #[serde(default)]
    pub tools_active: bool,
    #[serde(default)]
    pub last_checked: Option<String>,
    #[serde(default)]
    pub response_time_ms: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
}

/// A UI resource declared for an MCP server. `pin_changed` is set when the
/// resource hash differs from the hash the user approved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpUiResourceView {
    pub uri: String,
    pub name: String,
    pub mime_type: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub connect_domains: Vec<String>,
    #[serde(default)]
    pub resource_domains: Vec<String>,
    pub hash: String,
    pub pin_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolResponse {
    pub name: String,
    pub description: String,
    pub server_name: String,
    pub risk_level: String,
    pub requires_approval: bool,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddMcpServerRequest {
    pub name: String,
    pub description: Option<String>,
    pub server_type: String,
    pub connection: McpConnectionRequest,
    pub auth: Option<McpAuthRequest>,
    pub enabled: Option<bool>,
    pub tags: Option<Vec<String>>,
    pub requires_approval: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum McpConnectionRequest {
    #[serde(rename = "stdio")]
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
    },
    #[serde(rename = "http")]
    Http {
        url: String,
        #[serde(default = "default_timeout")]
        timeout: u32,
    },
    #[serde(rename = "websocket")]
    WebSocket { url: String },
}

fn default_timeout() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum McpAuthRequest {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "api_key")]
    ApiKey { header: String, key_env: String },
    #[serde(rename = "bearer")]
    Bearer { token_env: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn error(message: &str) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(message.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryInfo {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub url: String,
    pub language: Option<String>,
    pub stars: u32,
    pub forks: u32,
    pub status: String,
    pub last_sync: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub app_type: String,
    pub description: String,
    pub url: String,
    pub created_at: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerCatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    #[serde(rename = "type")]
    pub server_type: String,
    pub category: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServersCatalog {
    pub mcp_servers: Vec<McpServerCatalogEntry>,
    pub categories: Vec<String>,
    pub types: Vec<McpServerType>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerType {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct PromptData {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub icon: String,
}

#[derive(Debug, Clone)]
pub struct TemplateData {
    pub name: String,
    pub description: String,
    pub category: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub key_preview: String,
    pub created_at: String,
    pub last_used: Option<String>,
}

// --- Stub Integration Platform Types (moved to connector_types.rs) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorResponse {
    pub id: Uuid,
    pub name: String,
    #[serde(rename = "type")]
    pub connector_type: String,
    pub description: String,
    pub connected: bool,
    pub active: bool,
    pub last_sync: Option<String>,
    pub last_test: Option<String>,
    pub last_test_status: Option<String>,
    pub records_synced: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorListResponse {
    pub connectors: Vec<ConnectorResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectConnectorRequest {
    pub name: String,
    pub connector_type: String,
    pub description: Option<String>,
    pub auth_config: Option<serde_json::Value>,
    pub endpoints: Option<serde_json::Value>,
    pub schedule: Option<String>,
}

/// Body of `POST /api/integrations/connectors` (#3201): the create route has no
/// `:id` segment, so the id travels here (or is generated by the server).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateConnectorBody {
    pub id: Option<Uuid>,
    #[serde(flatten)]
    pub connector: ConnectConnectorRequest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EtlJobResponse {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    pub destination: String,
    pub schedule: String,
    pub last_run: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EtlJobListResponse {
    pub jobs: Vec<EtlJobResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateEtlJobRequest {
    pub name: String,
    pub source: Uuid,
    pub destination: Uuid,
    pub schedule: String,
    pub transform: Option<String>,
}
