//! Loopback model stand-ins for Claude and Codex bridge self-checks.

use crate::http_server::{serve_http, write_head, write_json, Request};
use crate::util::truthy;
use regex::Regex;
use serde_json::{json, Value};
use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

fn claude_ran(messages: &Value) -> bool {
    let Some(items) = messages.as_array() else {
        return false;
    };
    for message in items {
        if let Some(content) = message.get("content").and_then(Value::as_array) {
            for block in content {
                if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                    return true;
                }
            }
        }
    }
    false
}

fn claude_json(stream: &mut TcpStream, status: u16, payload: &Value) -> std::io::Result<()> {
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    write_head(
        stream,
        status,
        &[
            ("content-type", "application/json".to_string()),
            ("content-length", body.len().to_string()),
            ("connection", "close".to_string()),
        ],
    )?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn claude_event(stream: &mut TcpStream, name: &str, data: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());
    stream.write_all(format!("event: {name}\ndata: {text}\n\n").as_bytes())?;
    stream.flush()
}

fn claude_handler(request: Request, stream: &mut TcpStream) {
    if request.method == "GET" {
        let _ = claude_json(stream, 200, &json!({"data": [], "has_more": false}));
        return;
    }
    if request.method != "POST" {
        let _ = claude_json(stream, 404, &json!({"error": "not found"}));
        return;
    }
    let body: Value = if request.body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&request.body) {
            Ok(value) => value,
            Err(_) => {
                let _ = claude_json(stream, 400, &json!({"error": "invalid JSON request"}));
                return;
            }
        }
    };
    if request.path.contains("count_tokens") {
        let _ = claude_json(stream, 200, &json!({"input_tokens": 1}));
        return;
    }
    let tools = body.get("tools").cloned().unwrap_or(Value::Null);
    let messages = body.get("messages").cloned().unwrap_or_else(|| json!([]));
    let ask = truthy(&tools) && !claude_ran(&messages);
    let block = if ask {
        json!({
            "type": "tool_use",
            "id": "toolu_gb_check",
            "name": "Bash",
            "input": {"command": "true", "description": "permission self-check"},
        })
    } else {
        json!({"type": "text", "text": "ok"})
    };
    let stop = if ask { "tool_use" } else { "end_turn" };
    let model = body.get("model").cloned().unwrap_or_else(|| json!("check"));
    let msg = json!({
        "id": "msg_gb_check",
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": [],
        "stop_reason": null,
        "stop_sequence": null,
        "usage": {"input_tokens": 1, "output_tokens": 1},
    });
    if !truthy(body.get("stream").unwrap_or(&Value::Null)) {
        let mut response = msg;
        if let Some(object) = response.as_object_mut() {
            object.insert("content".to_string(), json!([block]));
            object.insert("stop_reason".to_string(), json!(stop));
        }
        let _ = claude_json(stream, 200, &response);
        return;
    }
    let headers = [
        ("content-type", "text/event-stream".to_string()),
        ("connection", "close".to_string()),
    ];
    if write_head(stream, 200, &headers).is_err() {
        return;
    }
    let _ = claude_event(
        stream,
        "message_start",
        &json!({"type": "message_start", "message": msg}),
    );
    let start = if ask {
        let mut value = block.clone();
        if let Some(object) = value.as_object_mut() {
            object.insert("input".to_string(), json!({}));
        }
        value
    } else {
        let mut value = block.clone();
        if let Some(object) = value.as_object_mut() {
            object.insert("text".to_string(), json!(""));
        }
        value
    };
    let _ = claude_event(
        stream,
        "content_block_start",
        &json!({"type": "content_block_start", "index": 0, "content_block": start}),
    );
    let delta = if ask {
        let input_json = serde_json::to_string(block.get("input").unwrap_or(&Value::Null))
            .unwrap_or_else(|_| "{}".to_string());
        json!({"type": "input_json_delta", "partial_json": input_json})
    } else {
        json!({"type": "text_delta", "text": "ok"})
    };
    let _ = claude_event(
        stream,
        "content_block_delta",
        &json!({"type": "content_block_delta", "index": 0, "delta": delta}),
    );
    let _ = claude_event(
        stream,
        "content_block_stop",
        &json!({"type": "content_block_stop", "index": 0}),
    );
    let _ = claude_event(
        stream,
        "message_delta",
        &json!({
            "type": "message_delta",
            "delta": {"stop_reason": stop, "stop_sequence": null},
            "usage": {"output_tokens": 1},
        }),
    );
    let _ = claude_event(stream, "message_stop", &json!({"type": "message_stop"}));
}

pub fn run_claude(port_text: &str) -> i32 {
    let port: u16 = match port_text.trim().parse::<u16>() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid port: {error}");
            return 1;
        }
    };
    let timer = std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(120));
        std::process::exit(0);
    });
    let result = serve_http("127.0.0.1", port, claude_handler);
    drop(timer);
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn items_text_of(item: &Value) -> String {
    let parts = item.get("content").cloned().unwrap_or_else(|| json!([]));
    if !truthy(&parts) {
        return String::new();
    }
    if let Some(text) = parts.as_str() {
        return text.to_string();
    }
    if let Some(array) = parts.as_array() {
        let pieces: Vec<String> = array
            .iter()
            .filter_map(|entry| {
                entry
                    .as_object()
                    .map(|object| {
                        object
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    })
            })
            .collect();
        return pieces.join(" ");
    }
    String::new()
}

fn tool_name(tool: &Value) -> Value {
    if let Some(name) = tool.get("name") {
        if truthy(name) {
            return name.clone();
        }
    }
    if let Some(function) = tool.get("function") {
        if let Some(name) = function.get("name") {
            if truthy(name) {
                return name.clone();
            }
        }
    }
    tool.get("type").cloned().unwrap_or(Value::Null)
}

fn tools_list(body: &Value) -> Vec<Value> {
    body.get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn has_tool(tools: &[Value], name: &str) -> bool {
    tools.iter().any(|tool| tool_name(tool) == Value::String(name.to_string()))
}

fn reply_for(body: &Value, counter: u64) -> Value {
    let tools = tools_list(body);
    let tool_names: Vec<Value> = tools.iter().map(tool_name).collect();
    let items = body
        .get("input")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let last = items.last().cloned().unwrap_or_else(|| json!({}));
    let last_type = last.get("type").and_then(Value::as_str).unwrap_or("");
    let mut cmd: Option<String> = None;
    let mut patch: Option<String> = None;
    if last_type != "function_call_output" && last_type != "custom_tool_call_output" {
        for item in items.iter().rev() {
            let text = items_text_of(item);
            if item.get("role").and_then(Value::as_str) == Some("user")
                && (text.contains("CMD:") || text.contains("PATCH:"))
            {
                if let Ok(regex) = Regex::new(r"CMD: (.+)") {
                    if let Some(captures) = regex.captures(&text) {
                        if let Some(group) = captures.get(1) {
                            cmd = Some(group.as_str().trim().to_string());
                        }
                    }
                }
                if let Ok(regex) = Regex::new(r"PATCH: (\S+)") {
                    if let Some(captures) = regex.captures(&text) {
                        if let Some(group) = captures.get(1) {
                            patch = Some(group.as_str().to_string());
                        }
                    }
                }
                break;
            }
        }
    }
    if let Some(path) = patch {
        let body_text = format!("*** Begin Patch\n*** Add File: {path}\n+patched\n*** End Patch\n");
        let kind = tools
            .iter()
            .find(|tool| tool.get("name").and_then(Value::as_str) == Some("apply_patch"))
            .and_then(|tool| tool.get("type"))
            .cloned();
        if kind == Some(json!("custom")) {
            return json!({
                "type": "custom_tool_call",
                "id": format!("ct_{counter}"),
                "call_id": format!("call_{counter}"),
                "name": "apply_patch",
                "input": body_text,
            });
        }
        if let Some(kind_value) = kind {
            if truthy(&kind_value) {
                let arguments = serde_json::to_string(&json!({"input": body_text}))
                    .unwrap_or_else(|_| "{}".to_string());
                return json!({
                    "type": "function_call",
                    "id": format!("fc_{counter}"),
                    "call_id": format!("call_{counter}"),
                    "name": "apply_patch",
                    "arguments": arguments,
                });
            }
        }
        cmd = Some(format!("apply_patch <<'EOF'\n{body_text}EOF\n"));
    }
    let cmd = match cmd {
        Some(value) if !value.is_empty() => value,
        _ => {
            return json!({
                "type": "message",
                "role": "assistant",
                "id": format!("msg_{counter}"),
                "content": [{"type": "output_text", "text": "self-check done"}],
            });
        }
    };
    let (name, args) = if tool_names.contains(&json!("shell_command")) {
        ("shell_command", json!({"command": cmd}))
    } else if tool_names.contains(&json!("exec_command")) {
        ("exec_command", json!({"cmd": cmd}))
    } else {
        ("shell", json!({"command": ["bash", "-lc", cmd]}))
    };
    let arguments =
        serde_json::to_string(&args).unwrap_or_else(|_| "{}".to_string());
    json!({
        "type": "function_call",
        "id": format!("fc_{counter}"),
        "call_id": format!("call_{counter}"),
        "name": name,
        "arguments": arguments,
    })
}

fn codex_handler(counter: Arc<AtomicU64>) -> impl Fn(Request, &mut TcpStream) + Send + Sync + 'static {
    move |request, stream| {
        if request.method == "GET" {
            let headers = [
                ("content-length", "0".to_string()),
                ("connection", "close".to_string()),
            ];
            let _ = write_head(stream, 404, &headers);
            return;
        }
        if request.method != "POST" {
            let _ = write_json(stream, 404, &json!({"error": "not found"}));
            return;
        }
        let body: Value = if request.body.is_empty() {
            json!({})
        } else {
            match serde_json::from_slice(&request.body) {
                Ok(value) => value,
                Err(_) => {
                    let _ = write_json(stream, 400, &json!({"error": "invalid JSON request"}));
                    return;
                }
            }
        };
        let count = counter.fetch_add(1, Ordering::SeqCst) + 1;
        let rid = format!("resp_{count}");
        let events = vec![
            json!({"type": "response.created", "response": {"id": rid}}),
            json!({"type": "response.output_item.done", "item": reply_for(&body, count)}),
            json!({
                "type": "response.completed",
                "response": {
                    "id": rid,
                    "usage": {
                        "input_tokens": 1,
                        "input_tokens_details": null,
                        "output_tokens": 1,
                        "output_tokens_details": null,
                        "total_tokens": 2,
                    },
                },
            }),
        ];
        let headers = [
            ("Content-Type", "text/event-stream".to_string()),
            ("Cache-Control", "no-cache".to_string()),
            ("Connection", "close".to_string()),
        ];
        if write_head(stream, 200, &headers).is_err() {
            return;
        }
        for event in &events {
            let event_name = event.get("type").and_then(Value::as_str).unwrap_or("event");
            let text = serde_json::to_string(event).unwrap_or_else(|_| "{}".to_string());
            let frame = format!("event: {event_name}\ndata: {text}\n\n");
            if stream.write_all(frame.as_bytes()).is_err() {
                return;
            }
            let _ = stream.flush();
        }
    }
}

pub fn run_codex() -> i32 {
    let counter = Arc::new(AtomicU64::new(0));
    let handler = codex_handler(counter);
    match serve_http("127.0.0.1", 18766, handler) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}
