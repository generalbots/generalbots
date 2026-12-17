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
    let expected_id = body.get("id");
    let payload = select_jsonrpc_payload(&text, &content_type, expected_id).ok_or_else(|| {
        ProbeFailure {
            message: "server returned a malformed JSON-RPC response".to_string(),
        }
    })?;
    validate_jsonrpc_envelope(&payload, expected_id)?;
    if let Some(error) = payload.get("error").filter(|error| !error.is_null()) {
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

fn validate_jsonrpc_envelope(payload: &Value, expected_id: Option<&Value>) -> Result<(), ProbeFailure> {
    let malformed = || ProbeFailure {
        message: "server returned a malformed JSON-RPC response".to_string(),
    };
    let object = payload.as_object().ok_or_else(malformed)?;
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(malformed());
    }
    if let Some(expected) = expected_id {
        if object.get("id") != Some(expected) {
            return Err(malformed());
        }
    }
    let has_result = object.get("result").is_some();
    let has_error = object.get("error").is_some_and(|error| !error.is_null());
    if has_result == has_error {
        return Err(malformed());
    }
    Ok(())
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
                format!(
                    "initialization notification failed (HTTP {})",
                    status.as_u16()
                )
            },
        });
    }
    Ok(())
}

fn collect_jsonrpc_payloads(text: &str, content_type: &str, out: &mut Vec<Value>) {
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

fn select_jsonrpc_payload(
    text: &str,
    content_type: &str,
    expected_id: Option<&Value>,
) -> Option<Value> {
    let mut candidates = Vec::new();
    collect_jsonrpc_payloads(text, content_type, &mut candidates);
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

#[cfg(test)]
mod tests {
    use super::{select_jsonrpc_payload, validate_jsonrpc_envelope};
    use serde_json::json;

    #[test]
    fn selects_plain_and_sse_jsonrpc_payloads_by_id() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n";
        assert_eq!(
            select_jsonrpc_payload(sse, "text/event-stream", Some(&json!(1))),
            Some(json!({"jsonrpc": "2.0", "id": 1, "result": {}}))
        );
        let interleaved = concat!(
            "event: message\n",
            "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n",
            "event: message\n",
            "data: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}\n\n"
        );
        assert_eq!(
            select_jsonrpc_payload(interleaved, "text/event-stream", Some(&json!(2))),
            Some(json!({"jsonrpc": "2.0", "id": 2, "result": {"tools": []}}))
        );
        let plain = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}";
        assert_eq!(
            select_jsonrpc_payload(plain, "application/json", Some(&json!(2))),
            Some(json!({"jsonrpc": "2.0", "id": 2, "result": {}}))
        );
        assert!(select_jsonrpc_payload("not json", "application/json", Some(&json!(1))).is_none());
    }

    #[test]
    fn rejects_malformed_jsonrpc_envelopes() {
        assert!(validate_jsonrpc_envelope(
            &json!({"jsonrpc":"2.0","id":1,"result":{}}),
            Some(&json!(1))
        )
        .is_ok());
        assert!(validate_jsonrpc_envelope(
            &json!({"jsonrpc":"2.0","id":2,"result":{}}),
            Some(&json!(1))
        )
        .is_err());
        assert!(validate_jsonrpc_envelope(&json!({"id":1,"result":{}}), Some(&json!(1))).is_err());
        assert!(validate_jsonrpc_envelope(
            &json!({"jsonrpc":"2.0","id":1}),
            Some(&json!(1))
        )
        .is_err());
        assert!(validate_jsonrpc_envelope(
            &json!({"jsonrpc":"2.0","id":1,"result":{},"error":{"code":-1}}),
            Some(&json!(1))
        )
        .is_err());
    }
}
