//! Scripted Claude Code peers (`test_peer.py` and `test_warm_peer.py`).

use crate::util::{py_display, read_json_line, send_line, value_string};
use serde_json::{json, Value};
use std::io::BufRead;

fn pointer_value(value: &Value, pointer: &str) -> Result<Value, String> {
    value
        .pointer(pointer)
        .cloned()
        .ok_or_else(|| format!("missing field {pointer}"))
}

fn text(model: &str, message: &str) -> Result<(), String> {
    send_line(&json!({
        "type": "assistant",
        "message": {"model": model, "role": "assistant", "content": [{"type": "text", "text": message}]},
        "parent_tool_use_id": null,
    }))
}

fn tool_use(tid: &str, name: &str, args: Value) -> Result<(), String> {
    send_line(&json!({
        "type": "assistant",
        "message": {"model": "claude-test", "role": "assistant", "content": [{"type": "tool_use", "id": tid, "name": name, "input": args}]},
        "parent_tool_use_id": null,
    }))
}

fn tool_result(tid: &str, content: Value, err: bool) -> Result<(), String> {
    send_line(&json!({
        "type": "user",
        "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": tid, "content": content, "is_error": err}]},
        "parent_tool_use_id": null,
    }))
}

fn ask(rid: &str, name: &str, args: Value, tid: &str) -> Result<(), String> {
    send_line(&json!({
        "type": "control_request",
        "request_id": rid,
        "request": {"subtype": "can_use_tool", "tool_name": name, "display_name": name, "input": args, "tool_use_id": tid},
    }))
}

fn result(sub: &str, err: bool, res: &str, sid: &str) -> Result<(), String> {
    send_line(&json!({
        "type": "result",
        "subtype": sub,
        "is_error": err,
        "result": res,
        "session_id": sid,
        "permission_denials": [],
    }))
}

fn read_required<R: BufRead>(reader: &mut R) -> Result<Value, String> {
    read_json_line(reader)?.ok_or_else(|| "unexpected end of input".to_string())
}

fn assert_eq_str(value: Option<&Value>, expected: &str, label: &str) -> Result<(), String> {
    match value.and_then(Value::as_str) {
        Some(actual) if actual == expected => Ok(()),
        _ => Err(format!("assertion failed: {label}")),
    }
}

fn run_mode<R: BufRead>(reader: &mut R, mode: &str) -> Result<i32, String> {
    let init = read_required(reader)?;
    assert_eq_str(init.get("type"), "control_request", "init type")?;
    assert_eq_str(
        init.pointer("/request/subtype"),
        "initialize",
        "init subtype",
    )?;
    let init_id = pointer_value(&init, "/request_id")?;
    send_line(&json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": init_id, "response": {}},
    }))?;
    let user = read_required(reader)?;
    assert_eq_str(user.get("type"), "user", "user type")?;
    let prompt = pointer_value(&user, "/message/content")?;
    let prompt_text = matching_string(&prompt);
    send_line(&json!({
        "type": "system", "subtype": "init", "session_id": "sess-1",
        "cwd": "/home/claude", "permissionMode": "default",
    }))?;
    match mode {
        "flow" => {
            let prefix: String = prompt_text.chars().take(40).collect();
            text("claude-test", &format!("Working on: {prefix}"))?;
            tool_use("toolu_1", "Bash", json!({"command": "ls /nope"}))?;
            ask("req-1", "Bash", json!({"command": "ls /nope"}), "toolu_1")?;
            let response_message = read_required(reader)?;
            let r = pointer_value(&response_message, "/response")?;
            if r.get("request_id").and_then(Value::as_str) != Some("req-1") {
                return Err("assertion failed: request_id".to_string());
            }
            let b = pointer_value(&r, "/response")?;
            let behavior = b.get("behavior").and_then(Value::as_str).unwrap_or("");
            if behavior == "allow" {
                if b.get("updatedInput") != Some(&json!({"command": "ls /nope"})) {
                    return Err("assertion failed: updatedInput".to_string());
                }
                tool_result(
                    "toolu_1",
                    json!("Exit code 2\nls: cannot access '/nope'\n<system-reminder>x</system-reminder>"),
                    true,
                )?;
                text("claude-test", "Done.")?;
            } else {
                let message = b.get("message").cloned().unwrap_or(Value::Null);
                tool_result("toolu_1", message.clone(), true)?;
                text("claude-test", &format!("Denied: {}", value_string(&message)))?;
            }
            result("success", false, "", "sess-1")?;
        }
        "unknown" => {
            send_line(&json!({
                "type": "control_request", "request_id": "h1",
                "request": {"subtype": "hook_callback", "callback_id": "x"},
            }))?;
            let first_message = read_required(reader)?;
            let first = pointer_value(&first_message, "/response")?;
            ask(
                "req-2",
                "CronCreate",
                json!({"cron": "* * * * *"}),
                "toolu_2",
            )?;
            let second_message = read_required(reader)?;
            let second = pointer_value(&second_message, "/response")?;
            let first_subtype = first.get("subtype").map(value_string).unwrap_or_default();
            let first_request_id = first
                .get("request_id")
                .map(value_string)
                .unwrap_or_default();
            let second_behavior = second
                .pointer("/response/behavior")
                .map(value_string)
                .unwrap_or_else(|| "None".to_string());
            text(
                "claude-test",
                &format!("peer saw: {first_subtype}/{first_request_id}/{second_behavior}"),
            )?;
            result("success", false, "", "sess-1")?;
        }
        "midway" => {
            tool_use(
                "toolu_3",
                "Write",
                json!({"file_path": "notes.txt", "content": "x"}),
            )?;
            ask(
                "req-3",
                "Write",
                json!({"file_path": "notes.txt", "content": "x"}),
                "toolu_3",
            )?;
            return Ok(3);
        }
        "unasked" => {
            tool_use("toolu_9", "Bash", json!({"command": "true"}))?;
            tool_result("toolu_9", json!(""), false)?;
            text("claude-test", "ran it")?;
            result("success", false, "", "sess-1")?;
        }
        "interrupt" => {
            text("claude-test", "thinking")?;
            loop {
                let message = match read_json_line(reader)? {
                    Some(message) => message,
                    None => return Ok(4),
                };
                if message.get("type").and_then(Value::as_str) == Some("control_request")
                    && message.pointer("/request/subtype").and_then(Value::as_str)
                        == Some("interrupt")
                {
                    let request_id = message.get("request_id").cloned().unwrap_or(Value::Null);
                    send_line(&json!({
                        "type": "control_response",
                        "response": {"subtype": "success", "request_id": request_id, "response": {}},
                    }))?;
                    result("error_during_execution", true, "", "sess-1")?;
                    break;
                }
            }
        }
        "synthetic" => {
            send_line(&json!({
                "type": "assistant",
                "message": {"model": "<synthetic>", "role": "assistant", "content": [{"type": "text", "text": "Not logged in · Please run /login"}]},
                "parent_tool_use_id": null,
            }))?;
            result(
                "success",
                true,
                "Not logged in · Please run /login",
                "sess-1",
            )?;
        }
        _ => {}
    }
    let mut sink = String::new();
    loop {
        sink.clear();
        let read = reader
            .read_line(&mut sink)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
    }
    Ok(0)
}

fn matching_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => py_display(other),
    }
}

pub fn run_peer(mode: &str) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    match run_mode(&mut reader, mode) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn assistant_warm(block: Value) -> Result<(), String> {
    send_line(&json!({
        "type": "assistant",
        "message": {"model": "claude-test", "role": "assistant", "content": [block]},
        "parent_tool_use_id": null,
    }))
}

fn ask_warm(rid: &str, command: &str, tid: &str) -> Result<(), String> {
    send_line(&json!({
        "type": "control_request",
        "request_id": rid,
        "request": {
            "subtype": "can_use_tool",
            "tool_name": "Bash",
            "input": {"command": command},
            "tool_use_id": tid,
        },
    }))
}

pub fn run_warm_peer(mode: &str) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    match warm_loop(&mut reader, mode) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn warm_loop<R: BufRead>(reader: &mut R, mode: &str) -> Result<(), String> {
    let init = read_required(reader)?;
    assert_eq_str(
        init.pointer("/request/subtype"),
        "initialize",
        "init subtype",
    )?;
    let init_id = pointer_value(&init, "/request_id")?;
    send_line(&json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": init_id, "response": {}},
    }))?;
    let mut stray: Option<String> = None;
    let mut n: i64 = 0;
    loop {
        let message = match read_json_line(reader)? {
            Some(message) => message,
            None => break,
        };
        if message.get("type").and_then(Value::as_str) == Some("control_response")
            && message
                .pointer("/response/request_id")
                .and_then(Value::as_str)
                == Some("req-stray")
        {
            stray = message
                .pointer("/response/response/behavior")
                .map(value_string);
            continue;
        }
        if message.get("type").and_then(Value::as_str) != Some("user") {
            continue;
        }
        n += 1;
        send_line(&json!({
            "type": "system", "subtype": "init", "session_id": "sess-1", "cwd": "/home/claude",
        }))?;
        assistant_warm(json!({"type": "thinking", "thinking": format!("pondering {n}")}))?;
        let tid = format!("toolu_{n}");
        assistant_warm(json!({
            "type": "tool_use",
            "id": tid,
            "name": "Bash",
            "input": {"command": format!("echo {n}")},
        }))?;
        ask_warm(&format!("req-{n}"), &format!("echo {n}"), &tid)?;
        let response_message = read_required(reader)?;
        let behavior = response_message
            .pointer("/response/response/behavior")
            .map(value_string)
            .unwrap_or_else(|| "None".to_string());
        if behavior == "allow" {
            send_line(&json!({
                "type": "user",
                "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": tid, "content": "ok", "is_error": false}]},
                "parent_tool_use_id": null,
            }))?;
        }
        let stray_display = stray.clone().unwrap_or_else(|| "None".to_string());
        assistant_warm(json!({
            "type": "text",
            "text": format!("turn {n} {behavior} stray={stray_display}"),
        }))?;
        send_line(&json!({
            "type": "result", "subtype": "success", "is_error": false,
            "result": "", "session_id": "sess-1", "permission_denials": [],
        }))?;
        if mode == "stray" && n == 1 {
            ask_warm("req-stray", "rm -rf /", "toolu_x")?;
        }
    }
    Ok(())
}
