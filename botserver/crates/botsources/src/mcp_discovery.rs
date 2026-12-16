//! Verified MCP discovery for configured external servers (#4339).
//!
//! Config rows in `mcp.csv` only establish enablement and connection details.
//! Health and tool availability are established exclusively by a bounded real
//! MCP exchange (`initialize` → `notifications/initialized` → paginated
//! `tools/list`). No command is invoked for the health check.

use super::mcp_discovery_http::{post_jsonrpc, post_notification};
use crate::state::McpServerInfo;
use crate::types::McpToolView;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

mod mcp_discovery_http;

pub(super) const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_PAGES: usize = 20;
const MAX_TOOLS: usize = 1000;

#[derive(Debug, Clone, Serialize)]
pub struct McpDiscoverySnapshot {
    pub health: String,
    pub reachable: Option<bool>,
    pub stale: bool,
    pub tools: Vec<McpToolView>,
    pub tools_count: Option<usize>,
    pub tools_active: bool,
    pub last_checked: Option<String>,
    pub response_time_ms: Option<u64>,
    pub error: Option<String>,
}

impl McpDiscoverySnapshot {
    pub fn disabled() -> Self {
        Self {
            health: "disabled".to_string(),
            reachable: None,
            stale: false,
            tools: Vec::new(),
            tools_count: None,
            tools_active: false,
            last_checked: None,
            response_time_ms: None,
            error: None,
        }
    }

    fn unchecked() -> Self {
        Self {
            health: "unchecked".to_string(),
            reachable: None,
            stale: false,
            tools: Vec::new(),
            tools_count: None,
            tools_active: false,
            last_checked: None,
            response_time_ms: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    fingerprint: String,
    checked_at: DateTime<Utc>,
    duration_ms: u64,
    reachable: bool,
    tools: Vec<McpToolView>,
    error: Option<String>,
}

struct ProbeSuccess {
    tools: Vec<McpToolView>,
}

struct ProbeFailure {
    message: String,
}

fn cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(bot_id: &str, server_name: &str) -> String {
    format!("{bot_id}\u{0}{server_name}")
}

fn server_fingerprint(server: &McpServerInfo) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        server.connection_type,
        server.url,
        server.timeout_seconds,
        server.auth_type,
        server.auth_header,
        server.auth_ref
    )
}

pub fn invalidate_server(bot_id: &str, server_name: &str) {
    let mut guard = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.remove(&cache_key(bot_id, server_name));
}

pub fn invalidate_bot(bot_id: &str) {
    let prefix = format!("{bot_id}\u{0}");
    let mut guard = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.retain(|key, _| !key.starts_with(&prefix));
}

pub fn snapshot(bot_id: &str, server: &McpServerInfo) -> McpDiscoverySnapshot {
    if !server.enabled {
        return McpDiscoverySnapshot::disabled();
    }
    let key = cache_key(bot_id, &server.name);
    let fingerprint = server_fingerprint(server);
    let entry = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&key)
        .cloned();
    let Some(entry) = entry else {
        return McpDiscoverySnapshot::unchecked();
    };
    if entry.fingerprint != fingerprint {
        return McpDiscoverySnapshot {
            health: "stale".to_string(),
            reachable: Some(false),
            stale: true,
            tools_count: None,
            tools_active: false,
            tools: entry.tools,
            last_checked: Some(entry.checked_at.to_rfc3339()),
            response_time_ms: Some(entry.duration_ms),
            error: Some("configuration changed since last check; re-check required".to_string()),
        };
    }
    let connected = entry.reachable;
    let stale = !connected && !entry.tools.is_empty();
    let health = if connected {
        "connected"
    } else if stale {
        "stale"
    } else {
        "unavailable"
    };
    McpDiscoverySnapshot {
        health: health.to_string(),
        reachable: Some(connected),
        stale,
        tools_count: connected.then_some(entry.tools.len()),
        tools_active: connected,
        tools: entry.tools,
        last_checked: Some(entry.checked_at.to_rfc3339()),
        response_time_ms: Some(entry.duration_ms),
        error: entry.error,
    }
}

pub async fn probe_and_record(bot_id: &str, server: &McpServerInfo) -> McpDiscoverySnapshot {
    if !server.enabled {
        return McpDiscoverySnapshot::disabled();
    }
    let key = cache_key(bot_id, &server.name);
    let fingerprint = server_fingerprint(server);
    let prior_tools = {
        let guard = cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .get(&key)
            .filter(|entry| entry.fingerprint == fingerprint)
            .map(|entry| entry.tools.clone())
            .unwrap_or_default()
    };
    let started = Instant::now();
    let per_request = server.timeout_seconds.clamp(1, 8);
    let total_budget = (per_request + 2).min(10);
    let outcome =
        tokio::time::timeout(Duration::from_secs(total_budget), probe_exchange(server, per_request))
            .await;
    let duration_ms = started.elapsed().as_millis() as u64;
    let (reachable, tools, error) = match outcome {
        Ok(Ok(success)) => (true, success.tools, None),
        Ok(Err(failure)) => (false, prior_tools, Some(failure.message)),
        Err(_) => (
            false,
            prior_tools,
            Some("request timed out".to_string()),
        ),
    };
    let entry = CacheEntry {
        fingerprint: fingerprint.clone(),
        checked_at: Utc::now(),
        duration_ms,
        reachable,
        tools: tools.clone(),
        error: error.clone(),
    };
    {
        let mut guard = cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(key, entry);
    }
    let stale = !reachable && !tools.is_empty();
    let health = if reachable {
        "connected"
    } else if stale {
        "stale"
    } else {
        "unavailable"
    };
    McpDiscoverySnapshot {
        health: health.to_string(),
        reachable: Some(reachable),
        stale,
        tools_count: reachable.then_some(tools.len()),
        tools_active: reachable,
        tools,
        last_checked: Some(Utc::now().to_rfc3339()),
        response_time_ms: Some(duration_ms),
        error,
    }
}

async fn probe_exchange(
    server: &McpServerInfo,
    per_request_secs: u64,
) -> Result<ProbeSuccess, ProbeFailure> {
    if server.connection_type != "http" {
        return Err(ProbeFailure {
            message: "this transport cannot be verified with the HTTP MCP probe".to_string(),
        });
    }
    let url = server.url.trim();
    if url.is_empty() || !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(ProbeFailure {
            message: "connection URL is not a valid HTTP endpoint".to_string(),
        });
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(per_request_secs))
        .build()
        .map_err(|_| ProbeFailure {
            message: "could not initialize HTTP client".to_string(),
        })?;

    let init_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": LATEST_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {
                "name": "general-bots-vibe",
                "version": env!("CARGO_PKG_VERSION"),
            }
        }
    });
    let (init_payload, session_id) =
        post_jsonrpc(&client, server, &init_body, None, None, "initialize").await?;
    let init_result = init_payload
        .get("result")
        .and_then(Value::as_object)
        .ok_or_else(|| ProbeFailure {
            message: "server returned a malformed initialize response".to_string(),
        })?;
    let has_tools = init_result
        .get("capabilities")
        .and_then(Value::as_object)
        .and_then(|capabilities| capabilities.get("tools"))
        .is_some_and(|tools| !tools.is_null() && tools != &Value::Bool(false));
    if !has_tools {
        return Err(ProbeFailure {
            message: "server does not advertise the tools capability".to_string(),
        });
    }
    let protocol_version = init_result
        .get("protocolVersion")
        .and_then(Value::as_str)
        .map(str::to_string);
    post_notification(
        &client,
        server,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        session_id.as_deref(),
        protocol_version.as_deref(),
    )
    .await?;

    let mut tools: Vec<McpToolView> = Vec::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: HashSet<String> = HashSet::new();
    for page in 0..MAX_PAGES {
        let params = match &cursor {
            Some(cursor) => json!({ "cursor": cursor }),
            None => json!({}),
        };
        let body = json!({
            "jsonrpc": "2.0",
            "id": 2 + page,
            "method": "tools/list",
            "params": params,
        });
        let (payload, _) = match post_jsonrpc(
            &client,
            server,
            &body,
            session_id.as_deref(),
            protocol_version.as_deref(),
            "tools/list",
        )
        .await
        {
            Ok(value) => value,
            Err(failure) if page == 0 => return Err(failure),
            Err(failure) => {
                return Err(ProbeFailure {
                    message: format!("tools/list page {} failed: {}", page + 1, failure.message),
                });
            }
        };
        let result = payload
            .get("result")
            .and_then(Value::as_object)
            .ok_or_else(|| ProbeFailure {
                message: "server returned a malformed tools/list response".to_string(),
            })?;
        let page_tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| ProbeFailure {
                message: "server returned a malformed tools/list response".to_string(),
            })?;
        for item in page_tools {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProbeFailure {
                    message: "server returned a malformed tool entry".to_string(),
                })?;
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !tools.iter().any(|existing| existing.name == name) {
                tools.push(McpToolView {
                    name: name.to_string(),
                    description,
                });
            }
            if tools.len() > MAX_TOOLS {
                return Err(ProbeFailure {
                    message: "tools/list exceeded the discovery bound".to_string(),
                });
            }
        }
        let next_cursor = result
            .get("nextCursor")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|next| !next.is_empty())
            .map(str::to_string);
        match next_cursor {
            Some(next) => {
                if !seen_cursors.insert(next.clone()) {
                    return Err(ProbeFailure {
                        message: "tools/list pagination cursor repeated".to_string(),
                    });
                }
                cursor = Some(next);
            }
            None => return Ok(ProbeSuccess { tools }),
        }
    }
    Err(ProbeFailure {
        message: "tools/list exceeded the page bound".to_string(),
    })
}

async fn apply_auth(
    mut request: reqwest::RequestBuilder,
    server: &McpServerInfo,
) -> Result<reqwest::RequestBuilder, ProbeFailure> {
    match server.auth_type.as_str() {
        "" | "none" => Ok(request),
        "bearer" => {
            let token = resolved_credential(server)?;
            request = request.bearer_auth(token);
            Ok(request)
        }
        "api_key" => {
            let key = resolved_credential(server)?;
            let header = if server.auth_header.trim().is_empty() {
                "X-API-Key"
            } else {
                server.auth_header.trim()
            };
            request = request.header(header, key);
            Ok(request)
        }
        _ => Err(ProbeFailure {
            message: "authentication method is not supported by the discovery probe".to_string(),
        }),
    }
}

fn resolved_credential(server: &McpServerInfo) -> Result<String, ProbeFailure> {
    let reference = server.auth_ref.trim();
    if reference.is_empty() {
        return Err(ProbeFailure {
            message: "authentication credential is not configured".to_string(),
        });
    }
    std::env::var(reference).map_err(|_| ProbeFailure {
        message: "authentication credential is unavailable".to_string(),
    })
}

fn map_reqwest_error(error: &reqwest::Error) -> ProbeFailure {
    let message = if error.is_timeout() {
        "request timed out"
    } else if error.is_connect() {
        "connection failed"
    } else {
        "request failed"
    };
    ProbeFailure {
        message: message.to_string(),
    }
}

async fn post_jsonrpc(
    client: &reqwest::Client,
    server: &McpServerInfo,
    body: &Value,
    session_id: Option<&str>,
    protocol_version: Option<&str>,
    method: &str,
) -> Result<(Value, Option<String>), ProbeFailure> {
    let mut request = client
        .post(server.url.trim())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header(
            "MCP-Protocol-Version",
            protocol_version.unwrap_or(LATEST_PROTOCOL_VERSION),
        )
        .json(body);
    if let Some(session) = session_id {
        request = request.header("Mcp-Session-Id", session);
    }
    request = apply_auth(request, server).await?;
    let response = request.send().await.map_err(|error| map_reqwest_error(&error))?;
    let status = response.status();
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    if !status.is_success() {
        return Err(ProbeFailure {
            message: if matches!(status.as_u16(), 401 | 403) {
                format!("authentication failed (HTTP {})", status.as_u16())
            } else {
                format!("server returned HTTP {}", status.as_u16())
            },
        });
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
        .map_err(|error| map_reqwest_error(&error))?;
    let payload = extract_jsonrpc_payload(&text, &content_type).ok_or_else(|| ProbeFailure {
        message: "server returned a malformed JSON-RPC response".to_string(),
    })?;
    if let Some(error) = payload.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_i64)
            .map(|code| format!(" (code {code})"))
            .unwrap_or_default();
        return Err(ProbeFailure {
            message: format!("server rejected {method}{code}"),
        });
    }
    Ok((payload, session))
}

async fn post_notification(
    client: &reqwest::Client,
    server: &McpServerInfo,
    body: &Value,
    session_id: Option<&str>,
    protocol_version: Option<&str>,
) -> Result<(), ProbeFailure> {
    let mut request = client
        .post(server.url.trim())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header(
            "MCP-Protocol-Version",
            protocol_version.unwrap_or(LATEST_PROTOCOL_VERSION),
        )
        .json(body);
    if let Some(session) = session_id {
        request = request.header("Mcp-Session-Id", session);
    }
    request = apply_auth(request, server).await?;
    let response = request.send().await.map_err(|error| map_reqwest_error(&error))?;
    let status = response.status();
    if !status.is_success() {
        return Err(ProbeFailure {
            message: if matches!(status.as_u16(), 401 | 403) {
                format!("authentication failed (HTTP {})", status.as_u16())
            } else {
                format!("initialization notification failed (HTTP {})", status.as_u16())
            },
        });
    }
    Ok(())
}

fn extract_jsonrpc_payload(text: &str, content_type: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return serde_json::from_str::<Value>(trimmed).ok();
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
                return Some(value);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::extract_jsonrpc_payload;
    use serde_json::json;

    #[test]
    fn parses_sse_and_plain_jsonrpc_payloads() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n";
        assert_eq!(
            extract_jsonrpc_payload(sse, "text/event-stream"),
            Some(json!({"jsonrpc": "2.0", "id": 1, "result": {}}))
        );
        let plain = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}";
        assert_eq!(
            extract_jsonrpc_payload(plain, "application/json"),
            Some(json!({"jsonrpc": "2.0", "id": 2, "result": {}}))
        );
        assert!(extract_jsonrpc_payload("not json", "application/json").is_none());
    }
}
