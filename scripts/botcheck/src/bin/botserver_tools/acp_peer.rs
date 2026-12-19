//! Scripted ACP agent for bridge tests (`test_acp_peer.py`).

use crate::util::{py_display, read_json_line, send_line};
use serde_json::{json, Value};
use std::io::BufRead;

struct Peer {
    next_id: i64,
    stray: Option<Value>,
}

impl Peer {
    fn new() -> Self {
        Self {
            next_id: 100,
            stray: None,
        }
    }

    fn update(&self, session: &Value, body: Value) -> Result<(), String> {
        send_line(&json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": session, "update": body},
        }))
    }

    fn chunk(&self, session: &Value, kind: &str, text: &str) -> Result<(), String> {
        self.update(
            session,
            json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}}),
        )
    }

    fn ask<R: BufRead>(
        &mut self,
        reader: &mut R,
        session: &Value,
        call: &Value,
    ) -> Result<Value, String> {
        self.next_id += 1;
        let request_id = self.next_id;
        send_line(&json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": "session/request_permission",
            "params": {
                "sessionId": session,
                "toolCall": call,
                "options": [
                    {"optionId": "yes-always", "name": "Always", "kind": "allow_always"},
                    {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
                    {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                ],
            },
        }))?;
        loop {
            match read_json_line(reader)? {
                None => return Ok(json!({})),
                Some(message) => {
                    if message.get("id") == Some(&json!(request_id)) {
                        let outcome = message
                            .get("result")
                            .and_then(|result| result.get("outcome"))
                            .cloned()
                            .unwrap_or_else(|| json!({}));
                        return Ok(outcome);
                    }
                }
            }
        }
    }

    fn prompt<R: BufRead>(&mut self, reader: &mut R, mode: &str, request: &Value) -> Result<(), String> {
        let session = request
            .pointer("/params/sessionId")
            .cloned()
            .unwrap_or(Value::Null);
        let blocks = request
            .pointer("/params/prompt")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        match mode {
            "plain" => {
                self.chunk(&session, "agent_thought_chunk", "pensando")?;
                let kinds: Vec<String> = blocks
                    .iter()
                    .map(|block| {
                        block
                            .get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    })
                    .collect();
                self.chunk(&session, "agent_message_chunk", "Olá, ")?;
                self.chunk(
                    &session,
                    "agent_message_chunk",
                    &format!("blocos {}", kinds.join(",")),
                )?;
            }
            "ask" | "edit" => {
                let call = if mode == "ask" {
                    json!({
                        "toolCallId": "t1",
                        "title": "Run true",
                        "kind": "execute",
                        "status": "pending",
                        "rawInput": {"command": "true"},
                    })
                } else {
                    json!({
                        "toolCallId": "t1",
                        "title": "Edit a.txt",
                        "kind": "edit",
                        "status": "pending",
                        "locations": [{"path": "/home/antigravity/a.txt"}],
                    })
                };
                let mut update = call.clone();
                if let Some(object) = update.as_object_mut() {
                    object.insert("sessionUpdate".to_string(), json!("tool_call"));
                }
                self.update(&session, update)?;
                let outcome = self.ask(reader, &session, &call)?;
                let chosen_value = outcome
                    .get("optionId")
                    .or_else(|| outcome.get("outcome"))
                    .cloned()
                    .unwrap_or_else(|| json!(""));
                let chosen = match chosen_value {
                    Value::String(text) => text,
                    other => py_display(&other),
                };
                if chosen == "yes" {
                    self.update(
                        &session,
                        json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "t1",
                            "status": "completed",
                            "content": [{"type": "content", "content": {"type": "text", "text": "done"}}],
                        }),
                    )?;
                }
                self.chunk(&session, "agent_message_chunk", &format!("escolha {chosen}"))?;
            }
            "unasked" => {
                self.update(
                    &session,
                    json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": "t9",
                        "title": "rm",
                        "kind": "execute",
                        "status": "in_progress",
                    }),
                )?;
                self.update(
                    &session,
                    json!({
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": "t9",
                        "status": "completed",
                    }),
                )?;
                self.chunk(&session, "agent_message_chunk", "feito")?;
            }
            "search" => {
                self.update(
                    &session,
                    json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": "s1",
                        "title": "Search the web",
                        "kind": "search",
                        "status": "in_progress",
                        "rawInput": {"query": "rust 2026"},
                    }),
                )?;
                self.update(
                    &session,
                    json!({
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": "s1",
                        "status": "completed",
                    }),
                )?;
                self.chunk(&session, "agent_message_chunk", "achei")?;
            }
            "stray" => {
                let stray_display = match &self.stray {
                    Some(value) if !value.is_null() => py_display(value),
                    _ => "None".to_string(),
                };
                self.chunk(
                    &session,
                    "agent_message_chunk",
                    &format!("stray={stray_display}"),
                )?;
            }
            _ => {}
        }
        let request_id = request.get("id").cloned().unwrap_or(Value::Null);
        send_line(&json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {"stopReason": "end_turn"},
        }))?;
        if mode == "stray" {
            std::thread::sleep(std::time::Duration::from_millis(200));
            send_line(&json!({
                "jsonrpc": "2.0",
                "id": 900,
                "method": "session/request_permission",
                "params": {
                    "sessionId": session,
                    "toolCall": {
                        "toolCallId": "t7",
                        "title": "rm -rf /",
                        "kind": "execute",
                        "status": "pending",
                        "rawInput": {"command": "rm -rf /"},
                    },
                    "options": [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}],
                },
            }))?;
        }
        Ok(())
    }
}

pub fn run(mode: &str) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut peer = Peer::new();
    loop {
        let message = match read_json_line(&mut reader) {
            Ok(Some(message)) => message,
            Ok(None) => break,
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        };
        let method = message.get("method").cloned();
        let method_truthy = method
            .as_ref()
            .and_then(Value::as_str)
            .map(|text| !text.is_empty())
            .unwrap_or(false);
        let result = if method.as_ref().and_then(Value::as_str) == Some("session/prompt") {
            peer.prompt(&mut reader, mode, &message)
        } else if method.as_ref().and_then(Value::as_str) == Some("session/cancel") {
            Ok(())
        } else if message.get("id") == Some(&json!(900)) && !method_truthy {
            peer.stray = Some(
                message
                    .get("error")
                    .and_then(|error| error.get("code"))
                    .cloned()
                    .unwrap_or(Value::Null),
            );
            Ok(())
        } else if let Some(id) = message.get("id") {
            if method_truthy {
                send_line(&json!({"jsonrpc": "2.0", "id": id, "result": {}}))
            } else {
                Ok(())
            }
        } else {
            Ok(())
        };
        if let Err(error) = result {
            eprintln!("{error}");
            return 1;
        }
    }
    0
}
