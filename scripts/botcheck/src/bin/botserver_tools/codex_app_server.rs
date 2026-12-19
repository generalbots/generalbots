//! Scripted Codex app server (`test_app_server.py`).

use crate::util::{py_display, read_json_line, send_line, value_string};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

struct App {
    mode: String,
    stray: Option<Value>,
}

fn read_or_exit<R: BufRead>(reader: &mut R) -> Result<Value, String> {
    match read_json_line(reader)? {
        Some(value) => Ok(value),
        None => std::process::exit(0),
    }
}

fn note(method: &str, params: Value) -> Result<(), String> {
    send_line(&json!({"method": method, "params": params}))
}

fn completed(status: &str, error: Value) -> Result<(), String> {
    note(
        "turn/completed",
        json!({"threadId": "t", "turn": {"id": "turn-1", "status": status, "error": error}}),
    )
}

fn message(text: &str, delta: bool) -> Result<(), String> {
    if delta {
        let chars: Vec<char> = text.chars().collect();
        let first: String = chars.iter().take(3).collect();
        let rest: String = chars.iter().skip(3).collect();
        note(
            "item/agentMessage/delta",
            json!({"itemId": "msg-1", "delta": first}),
        )?;
        note(
            "item/agentMessage/delta",
            json!({"itemId": "msg-1", "delta": rest}),
        )?;
    }
    note(
        "item/completed",
        json!({"item": {"type": "agentMessage", "id": "msg-1", "text": text}}),
    )
}

fn cmd_item() -> Value {
    json!({
        "type": "commandExecution",
        "id": "call_1",
        "command": "/bin/bash -lc 'echo olá'",
        "cwd": "/home/codex",
        "status": "inProgress",
    })
}

fn changes() -> Value {
    json!([
        {"path": "/home/codex/a.txt", "kind": "add", "diff": "+a"},
        {"path": "/home/codex/b.txt", "kind": {"type": "delete"}, "diff": ""},
    ])
}

fn answer<R: BufRead>(app: &mut App, reader: &mut R, message_value: &Value) -> Result<(), String> {
    let method = message_value.get("method").and_then(Value::as_str).unwrap_or("");
    let rid = message_value.get("id").cloned().unwrap_or(Value::Null);
    match method {
        "initialize" => send_line(&json!({
            "id": rid,
            "result": {"userAgent": "gb_bridge/0.171.0 (Test; x86_64) (gb_bridge; 1)"},
        })),
        "account/read" => {
            let account = if app.mode == "noauth" {
                Value::Null
            } else {
                json!({"type": "chatgpt"})
            };
            send_line(&json!({
                "id": rid,
                "result": {"account": account, "requiresOpenaiAuth": true},
            }))
        }
        "thread/start" => send_line(&json!({"id": rid, "result": {"thread": {"id": "01a2-new"}}})),
        "thread/resume" => {
            let thread_id = message_value
                .get("params")
                .and_then(|params| params.get("threadId"))
                .and_then(Value::as_str);
            if thread_id == Some("01a2-stored") {
                send_line(&json!({"id": rid, "result": {"thread": {"id": "01a2-stored"}}}))
            } else {
                send_line(&json!({
                    "id": rid,
                    "error": {"code": -32600, "message": "no such thread"},
                }))
            }
        }
        "turn/start" => {
            send_line(&json!({"id": rid, "result": {"turn": {"id": "turn-1", "status": "inProgress"}}}))?;
            let params = message_value.get("params").cloned().unwrap_or_else(|| json!({}));
            turn(app, reader, &params)
        }
        "turn/interrupt" => {
            send_line(&json!({"id": rid, "result": {}}))?;
            completed("interrupted", Value::Null)
        }
        _ => send_line(&json!({
            "id": rid,
            "error": {"code": -32601, "message": "unknown"},
        })),
    }
}

fn wait_reply<R: BufRead>(app: &mut App, reader: &mut R, rid: i64) -> Result<Value, String> {
    loop {
        let incoming = read_or_exit(reader)?;
        let object = incoming.as_object();
        let has_method = object.map(|map| map.contains_key("method")).unwrap_or(false);
        let has_id = object.map(|map| map.contains_key("id")).unwrap_or(false);
        if incoming.get("id") == Some(&json!(rid)) && !has_method {
            return Ok(incoming);
        }
        if has_method && has_id {
            answer(app, reader, &incoming)?;
        }
    }
}

fn ask<R: BufRead>(
    app: &mut App,
    reader: &mut R,
    rid: i64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    send_line(&json!({"id": rid, "method": method, "params": params}))?;
    if app.mode == "vanish" {
        std::process::exit(0);
    }
    let reply = wait_reply(app, reader, rid)?;
    Ok(reply
        .get("result")
        .and_then(|result| result.get("decision"))
        .cloned()
        .unwrap_or(Value::Null))
}

fn decision_text(decision: &Value) -> String {
    match decision {
        Value::Null => "None".to_string(),
        Value::String(text) => text.clone(),
        other => value_string(other),
    }
}

fn turn<R: BufRead>(app: &mut App, reader: &mut R, params: &Value) -> Result<(), String> {
    let text = params
        .pointer("/input/0/text")
        .map(value_string)
        .unwrap_or_default();
    let mode = app.mode.clone();
    match mode.as_str() {
        "allow" | "vanish" => {
            let cmd = cmd_item();
            note("item/started", json!({"item": cmd}))?;
            let decision = ask(
                app,
                reader,
                100,
                "item/commandExecution/requestApproval",
                json!({
                    "itemId": "call_1",
                    "threadId": "t",
                    "turnId": "turn-1",
                    "command": "/bin/bash -lc 'echo olá'",
                    "cwd": "/home/codex",
                    "startedAtMs": 1,
                }),
            )?;
            let mut done = cmd.clone();
            if let Some(object) = done.as_object_mut() {
                if decision.as_str() == Some("accept") {
                    object.insert("status".to_string(), json!("completed"));
                    object.insert("exitCode".to_string(), json!(0));
                    object.insert("aggregatedOutput".to_string(), json!("olá\n"));
                } else {
                    object.insert("status".to_string(), json!("declined"));
                }
            }
            note("item/completed", json!({"item": done}))?;
            message(&format!("decision={}", decision_text(&decision)), true)?;
            let status = if decision.as_str() == Some("cancel") {
                "interrupted"
            } else {
                "completed"
            };
            completed(status, Value::Null)?;
        }
        "file" => {
            let item = json!({
                "type": "fileChange",
                "id": "patch_1",
                "changes": changes(),
                "status": "inProgress",
            });
            note("item/started", json!({"item": item}))?;
            let decision = ask(
                app,
                reader,
                101,
                "item/fileChange/requestApproval",
                json!({
                    "itemId": "patch_1",
                    "threadId": "t",
                    "turnId": "turn-1",
                    "startedAtMs": 1,
                }),
            )?;
            let mut done = item.clone();
            if let Some(object) = done.as_object_mut() {
                let status = if decision.as_str() == Some("accept") {
                    "completed"
                } else {
                    "declined"
                };
                object.insert("status".to_string(), json!(status));
            }
            note("item/completed", json!({"item": done}))?;
            message(&format!("decision={}", decision_text(&decision)), false)?;
            completed("completed", Value::Null)?;
        }
        "unknown" => {
            send_line(&json!({
                "id": 200,
                "method": "item/tool/requestUserInput",
                "params": {"itemId": "q1", "questions": []},
            }))?;
            let reply = wait_reply(app, reader, 200)?;
            let code = reply
                .get("error")
                .and_then(|error| error.get("code"))
                .map(value_string)
                .unwrap_or_else(|| "None".to_string());
            message(&format!("reply={code}"), false)?;
            completed("completed", Value::Null)?;
        }
        "limit" => {
            note(
                "error",
                json!({"error": {"message": "Reconnecting... 1/5"}, "willRetry": true}),
            )?;
            completed(
                "failed",
                json!({
                    "message": "You've hit your usage limit. Try again at Nov 22nd.",
                    "codexErrorInfo": "usageLimitExceeded",
                }),
            )?;
        }
        "unasked" => {
            let cmd = cmd_item();
            note("item/started", json!({"item": cmd}))?;
            let mut done = cmd.clone();
            if let Some(object) = done.as_object_mut() {
                object.insert("status".to_string(), json!("completed"));
                object.insert("exitCode".to_string(), json!(0));
                object.insert("aggregatedOutput".to_string(), json!(""));
            }
            note("item/completed", json!({"item": done}))?;
        }
        "stray" => {
            let stray = match &app.stray {
                Some(value) if !value.is_null() => py_display(value),
                _ => "None".to_string(),
            };
            message(&format!("got={text} stray={stray}"), false)?;
            completed("completed", Value::Null)?;
            send_line(&json!({
                "id": 300,
                "method": "item/commandExecution/requestApproval",
                "params": {
                    "itemId": "call_9",
                    "threadId": "t",
                    "turnId": "turn-1",
                    "command": "/bin/bash -lc 'rm -rf x'",
                    "cwd": "/home/codex",
                    "startedAtMs": 1,
                },
            }))?;
        }
        _ => {
            message(&format!("got={text}"), false)?;
            completed("completed", Value::Null)?;
        }
    }
    Ok(())
}

pub fn run(mode: &str) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut app = App {
        mode: mode.to_string(),
        stray: None,
    };
    if mode == "resume" {
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        if lock.write_all(b"GB-THREAD 01a2-stored\n").is_err() || lock.flush().is_err() {
            return 1;
        }
    }
    loop {
        let incoming = match read_or_exit(&mut reader) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        };
        let object = incoming.as_object();
        let has_method = object.map(|map| map.contains_key("method")).unwrap_or(false);
        let has_id = object.map(|map| map.contains_key("id")).unwrap_or(false);
        let result = if has_method && has_id {
            answer(&mut app, &mut reader, &incoming)
        } else if incoming.get("id") == Some(&json!(300)) {
            app.stray = Some(
                incoming
                    .get("error")
                    .and_then(|error| error.get("code"))
                    .cloned()
                    .unwrap_or(Value::Null),
            );
            Ok(())
        } else {
            Ok(())
        };
        if let Err(error) = result {
            eprintln!("{error}");
            return 1;
        }
    }
}
