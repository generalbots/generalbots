//! Verified MCP discovery for configured external servers (#4339).
//!
//! Config rows in `mcp.csv` only establish enablement and connection details.
//! Health and tool availability are established exclusively by a bounded real
//! MCP exchange (`initialize` → `notifications/initialized` → paginated
//! `tools/list`). No command is invoked for the health check.

use mcp_discovery_http::{post_jsonrpc, post_notification};
use crate::state::McpServerInfo;
use crate::types::McpToolView;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[path = "mcp_discovery_http.rs"]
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
    /// True once at least one probe completed successfully. Keeps a previous
    /// zero-tool discovery stale after a later failure instead of pretending it
    /// was never discovered.
    has_discovery: bool,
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
        "{}|{}|{}|{}|{}|{}|{}|{}",
        server.enabled,
        server.description,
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

fn stale_from(entry: &CacheEntry, error: String) -> McpDiscoverySnapshot {
    McpDiscoverySnapshot {
        health: "stale".to_string(),
        reachable: Some(false),
        stale: true,
        tools: entry.tools.clone(),
        tools_count: None,
        tools_active: false,
        last_checked: Some(entry.checked_at.to_rfc3339()),
        response_time_ms: Some(entry.duration_ms),
        error: Some(error),
    }
}

pub fn snapshot(bot_id: &str, server: &McpServerInfo) -> McpDiscoverySnapshot {
    let key = cache_key(bot_id, &server.name);
    if !server.enabled {
        cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&key);
        return McpDiscoverySnapshot::disabled();
    }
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
        if !entry.has_discovery {
            return McpDiscoverySnapshot::unchecked();
        }
        return stale_from(
            &entry,
            "configuration changed since last check; re-check required".to_string(),
        );
    }
    if entry.reachable {
        return McpDiscoverySnapshot {
            health: "connected".to_string(),
            reachable: Some(true),
            stale: false,
            tools_count: Some(entry.tools.len()),
            tools_active: true,
            tools: entry.tools,
            last_checked: Some(entry.checked_at.to_rfc3339()),
            response_time_ms: Some(entry.duration_ms),
            error: None,
        };
    }
    if entry.has_discovery {
        let error = entry
            .error
            .clone()
            .unwrap_or_else(|| "discovery did not complete".to_string());
        return stale_from(&entry, error);
    }
    McpDiscoverySnapshot {
        health: "unavailable".to_string(),
        reachable: Some(false),
        stale: false,
        tools: Vec::new(),
        tools_count: None,
        tools_active: false,
        last_checked: Some(entry.checked_at.to_rfc3339()),
        response_time_ms: Some(entry.duration_ms),
        error: entry.error,
    }
}

pub async fn probe_and_record(bot_id: &str, server: &McpServerInfo) -> McpDiscoverySnapshot {
    if !server.enabled {
        invalidate_server(bot_id, &server.name);
        return McpDiscoverySnapshot::disabled();
    }
    let key = cache_key(bot_id, &server.name);
    let fingerprint = server_fingerprint(server);
    let (prior_tools, prior_discovery) = {
        let guard = cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard
            .get(&key)
            .filter(|entry| entry.fingerprint == fingerprint)
        {
            Some(entry) => (entry.tools.clone(), entry.has_discovery),
            None => (Vec::new(), false),
        }
    };
    let started = Instant::now();
    let per_request = server.timeout_seconds.clamp(1, 8);
    let total_budget = per_request.saturating_add(2).min(10);
    let outcome = tokio::time::timeout(
        Duration::from_secs(total_budget),
        probe_exchange(server, per_request),
    )
    .await;
    let duration_ms = started.elapsed().as_millis() as u64;
    let checked_at = Utc::now();
    let (reachable, tools, has_discovery, error) = match outcome {
        Ok(Ok(success)) => (true, success.tools, true, None),
        Ok(Err(failure)) => (
            false,
            prior_tools,
            prior_discovery,
            Some(failure.message),
        ),
        Err(_) => (
            false,
            prior_tools,
            prior_discovery,
            Some("request timed out".to_string()),
        ),
    };
    let entry = CacheEntry {
        fingerprint,
        checked_at,
        duration_ms,
        reachable,
        has_discovery,
        tools,
        error,
    };
    {
        let mut guard = cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(key, entry);
    }
    snapshot(bot_id, server)
}

async fn probe_exchange(
    server: &McpServerInfo,
    per_request_secs: u64,
) -> Result<ProbeSuccess, ProbeFailure> {
    if server.connection_type != "http" {
        return Err(ProbeFailure {
            message: "this transport cannot be verified without invoking a command".to_string(),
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
        .connect_timeout(Duration::from_secs(per_request_secs))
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
        .is_some_and(|tools| match tools {
            Value::Null | Value::Bool(false) => false,
            _ => true,
        });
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
        let next_cursor = match result.get("nextCursor") {
            None | Some(Value::Null) => None,
            Some(Value::String(next)) => {
                let trimmed = next.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            Some(_) => {
                return Err(ProbeFailure {
                    message: "server returned a malformed tools/list response".to_string(),
                });
            }
        };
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
