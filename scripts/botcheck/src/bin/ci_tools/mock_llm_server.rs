use super::super::http_server::{empty_headers, header, json_headers, read_request, write_head, write_response, Request};
use super::super::util::{json_truthy, now_secs, sha256_hex};
use super::{normalize_path, reply_for, user_text, vm_pdf_decision, write_log, Config, State};
use serde_json::{json, Map, Value};
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::Arc;

fn parse_json_body(raw: &[u8], state: &State) -> Value {
    if raw.is_empty() {
        return Value::Object(Map::new());
    }
    let text = String::from_utf8_lossy(raw);
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => Value::Object(map),
        Ok(other) => {
            let mut map = Map::new();
            map.insert("input".to_string(), other);
            Value::Object(map)
        }
        Err(_) => {
            state.inc("errors", 1);
            Value::Object(Map::new())
        }
    }
}

fn send_bytes(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    data: &[u8],
    state: &State,
) -> std::io::Result<()> {
    let headers = vec![
        ("Content-Type".to_string(), content_type.to_string()),
        ("Cache-Control".to_string(), "no-store".to_string()),
        ("Content-Length".to_string(), data.len().to_string()),
    ];
    let result = write_response(stream, status, &headers, data);
    if result.is_err() {
        state.inc("errors", 1);
    }
    result
}

fn send_json(stream: &mut TcpStream, payload: &Value, state: &State) {
    let body = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let _ = send_bytes(stream, 200, "application/json", &body, state);
}

fn send_error_json(stream: &mut TcpStream, status: u16, payload: &Value, state: &State) {
    let body = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let _ = send_bytes(stream, status, "application/json", &body, state);
}

fn send_empty(stream: &mut TcpStream, status: u16, state: &State) {
    let result = write_response(stream, status, &empty_headers(0), &[]);
    if result.is_err() {
        state.inc("errors", 1);
    }
}

fn wants_stream(body: &Value, request: &Request) -> bool {
    if let Some(object) = body.as_object() {
        if let Some(value) = object.get("stream") {
            return json_truthy(value);
        }
    }
    header(request, "Accept")
        .to_ascii_lowercase()
        .contains("text/event-stream")
}

fn model_or_default<'a>(body: &'a Value, config: &'a Config) -> Value {
    match body.get("model") {
        Some(value) if json_truthy(value) => value.clone(),
        _ => Value::String(config.model.clone()),
    }
}

fn handle_get(stream: &mut TcpStream, path: &str, config: &Config, state: &State) {
    if matches!(
        path,
        "/" | "/health" | "/ready" | "/v1/health" | "/healthz" | "/readyz"
    ) {
        let snapshot = state.snapshot();
        let mut map = Map::new();
        map.insert("status".to_string(), Value::String("ok".to_string()));
        map.insert("ready".to_string(), Value::Bool(true));
        map.insert("mock".to_string(), Value::Bool(true));
        map.insert("model".to_string(), Value::String(config.model.clone()));
        map.insert("mode".to_string(), Value::String(config.mode.clone()));
        for (key, value) in snapshot {
            map.insert(key, value);
        }
        send_json(stream, &Value::Object(map), state);
        return;
    }
    if path == "/v1/models" || path == "/models" {
        let created = state
            .snapshot()
            .get("started_at")
            .cloned()
            .unwrap_or_else(|| Value::from(now_secs()));
        let payload = json!({
            "object": "list",
            "data": [
                {"id": config.model, "object": "model", "created": created, "owned_by": "mock"},
                {"id": "mock-deterministic", "object": "model", "created": created, "owned_by": "mock"},
            ],
        });
        send_json(stream, &payload, state);
        return;
    }
    let payload = json!({
        "error": {"message": format!("not found: {path}"), "type": "not_found", "param": null, "code": "not_found"},
    });
    send_error_json(stream, 404, &payload, state);
}

fn handle_embeddings(stream: &mut TcpStream, body: &Value, config: &Config, state: &State) {
    state.inc("embedding_requests", 1);
    let input = body.get("input").cloned().unwrap_or_else(|| json!(""));
    let count = match input {
        Value::Array(items) => items.len().max(1),
        _ => 1,
    };
    let data: Vec<Value> = (0..count)
        .map(|index| {
            json!({
                "object": "embedding",
                "index": index,
                "embedding": vec![0.0f64; 8],
            })
        })
        .collect();
    let payload = json!({
        "object": "list",
        "data": data,
        "model": model_or_default(body, config),
        "usage": {"prompt_tokens": count, "total_tokens": count},
    });
    send_json(stream, &payload, state);
}

fn stream_send(stream: &mut TcpStream, payload: &Value) -> std::io::Result<()> {
    let data = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    stream.write_all(format!("data: {data}\n\n").as_bytes())?;
    stream.flush()
}

fn sse_headers() -> Vec<(String, String)> {
    vec![
        (
            "Content-Type".to_string(),
            "text/event-stream; charset=utf-8".to_string(),
        ),
        ("Cache-Control".to_string(), "no-cache, no-store".to_string()),
        ("Connection".to_string(), "close".to_string()),
        ("X-Accel-Buffering".to_string(), "no".to_string()),
    ]
}

fn chunk_payload(
    digest: &str,
    created: i64,
    model: &Value,
    delta: Value,
    finish: Option<&str>,
) -> Value {
    json!({
        "id": format!("chatcmpl-mock-{digest}"),
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
    })
}

fn send_content_stream(
    stream: &mut TcpStream,
    config: &Config,
    state: &State,
    digest: &str,
    reply: &str,
    created: i64,
    model: &Value,
) {
    let result = (|| -> std::io::Result<()> {
        write_head(stream, 200, &sse_headers())?;
        stream_send(
            stream,
            &chunk_payload(
                digest,
                created,
                model,
                json!({"role": "assistant", "content": ""}),
                None,
            ),
        )?;
        let chars: Vec<char> = reply.chars().collect();
        let parts: Vec<String> = if chars.len() <= 64 {
            vec![reply.to_string()]
        } else {
            chars.chunks(48).map(|chunk| chunk.iter().collect()).collect()
        };
        for part in parts {
            if !part.is_empty() {
                stream_send(
                    stream,
                    &chunk_payload(digest, created, model, json!({"content": part}), None),
                )?;
            }
        }
        stream_send(
            stream,
            &chunk_payload(digest, created, model, json!({}), Some("stop")),
        )?;
        stream.write_all(b"data: [DONE]\n\n")?;
        stream.flush()
    })();
    if result.is_err() {
        state.inc("errors", 1);
    }
    let _ = config;
}

fn send_tool_stream(
    stream: &mut TcpStream,
    state: &State,
    digest: &str,
    tool_call: &Value,
    created: i64,
    model: &Value,
) {
    let result = (|| -> std::io::Result<()> {
        write_head(stream, 200, &sse_headers())?;
        stream_send(
            stream,
            &chunk_payload(
                digest,
                created,
                model,
                json!({"role": "assistant", "content": null, "tool_calls": [tool_call]}),
                None,
            ),
        )?;
        stream_send(
            stream,
            &chunk_payload(digest, created, model, json!({}), Some("tool_calls")),
        )?;
        stream.write_all(b"data: [DONE]\n\n")?;
        stream.flush()
    })();
    if result.is_err() {
        state.inc("errors", 1);
    }
}

fn handle_chat(stream: &mut TcpStream, body: &Value, request: &Request, config: &Config, state: &State) {
    state.inc("chat_requests", 1);
    let messages = body
        .get("messages")
        .filter(|value| value.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    let text = user_text(&messages);
    let digest: String = sha256_hex(text.as_bytes()).chars().take(12).collect();
    let stream_flag = wants_stream(body, request);
    let req_model = model_or_default(body, config);
    let created = now_secs() as i64;
    if stream_flag {
        state.inc("stream_requests", 1);
    } else {
        state.inc("non_stream_requests", 1);
    }
    let message_count = messages.as_array().map(|items| items.len()).unwrap_or(0);
    let model_text = match &req_model {
        Value::String(value) => value.clone(),
        other => other.to_string(),
    };
    write_log(
        config,
        &format!(
            "REQ path={} stream={} msgs={} digest={} mode={} model={}",
            normalize_path(&request.target),
            if stream_flag { "True" } else { "False" },
            message_count,
            digest,
            config.mode,
            model_text
        ),
    );
    if config.mode == "tool" {
        let arguments = json!({"path": "sanity/check.csv"}).to_string();
        let tool_call = json!({
            "index": 0,
            "id": format!("call_mock_{digest}"),
            "type": "function",
            "function": {"name": config.tool, "arguments": arguments},
        });
        if !stream_flag {
            let payload = json!({
                "id": format!("chatcmpl-mock-{digest}"),
                "object": "chat.completion",
                "created": created,
                "model": req_model,
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": null, "tool_calls": [tool_call]},
                    "finish_reason": "tool_calls",
                }],
                "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2},
            });
            send_json(stream, &payload, state);
        } else {
            send_tool_stream(stream, state, &digest, &tool_call, created, &req_model);
        }
        return;
    }
    let reply = if config.mode == "vm_pdf" {
        vm_pdf_decision(body, config).1
    } else {
        reply_for(&text, &digest, config)
    };
    if !stream_flag {
        let completion_tokens = reply.split_whitespace().count().max(1);
        let payload = json!({
            "id": format!("chatcmpl-mock-{digest}"),
            "object": "chat.completion",
            "created": created,
            "model": req_model,
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": reply},
                "finish_reason": "stop",
            }],
            "usage": {
                "prompt_tokens": 1,
                "completion_tokens": completion_tokens,
                "total_tokens": completion_tokens + 1
            },
        });
        send_json(stream, &payload, state);
        return;
    }
    send_content_stream(
        stream,
        config,
        state,
        &digest,
        &reply,
        created,
        &req_model,
    );
}

pub(super) fn handle_connection(stream: TcpStream, config: Arc<Config>, state: Arc<State>) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let request = match read_request(&mut reader) {
        Ok(Some(request)) => request,
        _ => return,
    };
    let mut stream = stream;
    if request.body_error {
        state.inc("errors", 1);
    }
    let path = normalize_path(&request.target);
    match request.method.as_str() {
        "OPTIONS" => {
            state.inc("requests", 1);
            send_empty(&mut stream, 204, &state);
        }
        "HEAD" => {
            state.inc("requests", 1);
            if matches!(
                path.as_str(),
                "/" | "/health" | "/ready" | "/v1/health" | "/v1/models" | "/models"
            ) {
                send_empty(&mut stream, 200, &state);
            } else {
                send_empty(&mut stream, 404, &state);
            }
        }
        "GET" => {
            state.inc("requests", 1);
            handle_get(&mut stream, &path, &config, &state);
        }
        "POST" => {
            state.inc("requests", 1);
            let body = parse_json_body(&request.body, &state);
            if path.ends_with("/embeddings") {
                handle_embeddings(&mut stream, &body, &config, &state);
            } else {
                handle_chat(&mut stream, &body, &request, &config, &state);
            }
        }
        _ => {
            state.inc("requests", 1);
            let body = b"{\"error\":\"method not implemented\"}";
            let _ = write_response(&mut stream, 501, &json_headers(body.len()), body);
        }
    }
}

