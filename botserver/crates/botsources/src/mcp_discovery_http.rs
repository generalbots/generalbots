use super::{McpServerInfo, ProbeFailure, LATEST_PROTOCOL_VERSION};
use serde_json::Value;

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

pub(super) async fn post_jsonrpc(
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

pub(super) async fn post_notification(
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
