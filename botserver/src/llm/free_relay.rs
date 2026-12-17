//! Browser-relayed free AI provider (per-user free accounts).
//!
//! The user's General Bots browser extension opens `/ws/free-router` with the
//! suite token, registers one connection per user and executes calls to any
//! free provider using credentials that live only in that browser. The server
//! only forwards request/response frames, so no provider token is stored here.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::core::ai_accounts::FREE;

type ProviderError = Box<dyn std::error::Error + Send + Sync>;

/// Per-request timeout for one relayed provider turn.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FreeBridgeInfo {
    pub plan: Option<String>,
    pub email: Option<String>,
}

struct Connection {
    id: Uuid,
    tx: mpsc::UnboundedSender<String>,
    info: FreeBridgeInfo,
}

impl Clone for Connection {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            tx: self.tx.clone(),
            info: self.info.clone(),
        }
    }
}

enum RelayEvent {
    Delta(String),
    Reasoning(String),
    ToolCall { name: String, arguments: String },
    Done,
    Error(String),
}

struct Pending {
    user_id: Uuid,
    tx: mpsc::UnboundedSender<RelayEvent>,
}

static CONNECTIONS: LazyLock<Mutex<HashMap<Uuid, Connection>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn send_frame(user_id: Uuid, frame: &Value) -> Result<(), String> {
    let conn = CONNECTIONS
        .lock()
        .map_err(|_| "Free AI router state unavailable".to_string())?
        .get(&user_id)
        .cloned()
        .ok_or_else(|| {
            "The Free AI router extension is not connected for this account. Open the General Bots browser extension and configure a free provider."
                .to_string()
        })?;
    conn.tx
        .send(frame.to_string())
        .map_err(|_| "The Free AI router extension disconnected.".to_string())
}

/// Registers the extension socket as the current connection for `user_id`.
/// A newer connection replaces the older one; returns its connection id.
pub fn register(user_id: Uuid, tx: mpsc::UnboundedSender<String>) -> Uuid {
    let conn_id = Uuid::new_v4();
    if let Ok(mut connections) = CONNECTIONS.lock() {
        connections.insert(
            user_id,
            Connection {
                id: conn_id,
                tx,
                info: FreeBridgeInfo::default(),
            },
        );
    }
    conn_id
}

/// Removes the connection only when it is still the registered one.
pub fn unregister(user_id: Uuid, conn_id: Uuid) {
    if let Ok(mut connections) = CONNECTIONS.lock() {
        if connections.get(&user_id).is_some_and(|c| c.id == conn_id) {
            connections.remove(&user_id);
        }
    }
    fail_pending_for_user(user_id, "The Free AI router extension disconnected.");
}

/// Stores the metadata the extension reports in its hello frame.
pub fn set_info(user_id: Uuid, conn_id: Uuid, info: FreeBridgeInfo) {
    if let Ok(mut connections) = CONNECTIONS.lock() {
        if let Some(conn) = connections.get_mut(&user_id) {
            if conn.id == conn_id {
                conn.info = info;
            }
        }
    }
}

pub fn is_connected(user_id: Uuid) -> bool {
    CONNECTIONS
        .lock()
        .map(|connections| connections.contains_key(&user_id))
        .unwrap_or(false)
}

pub fn info(user_id: Uuid) -> Option<FreeBridgeInfo> {
    CONNECTIONS
        .lock()
        .ok()?
        .get(&user_id)
        .map(|conn| conn.info.clone())
}

/// Sends a control frame (for example unlink) to the user's extension.
pub fn send_control(user_id: Uuid, frame: Value) -> Result<(), String> {
    send_frame(user_id, &frame)
}

/// Routes one response frame from the extension to the waiting request.
pub fn route_frame(user_id: Uuid, frame: &Value) {
    let Some(request_id) = frame.get("id").and_then(Value::as_str) else {
        return;
    };
    let kind = frame
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let event = match kind {
        "delta" | "chunk" => match frame
            .get("text")
            .or_else(|| frame.get("content"))
            .and_then(Value::as_str)
        {
            Some(text) if !text.is_empty() => RelayEvent::Delta(text.to_string()),
            _ => return,
        },
        "reasoning" => match frame.get("text").and_then(Value::as_str) {
            Some(text) if !text.is_empty() => RelayEvent::Reasoning(text.to_string()),
            _ => return,
        },
        "tool_call" => {
            let Some(name) = frame.get("name").and_then(Value::as_str) else {
                return;
            };
            let arguments = match frame.get("arguments") {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => "{}".to_string(),
            };
            RelayEvent::ToolCall {
                name: name.to_string(),
                arguments,
            }
        }
        "done" => RelayEvent::Done,
        "error" => {
            let message = frame
                .get("error")
                .or_else(|| frame.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Free AI router request failed.")
                .to_string();
            RelayEvent::Error(message)
        }
        _ => return,
    };
    let sender = PENDING
        .lock()
        .ok()
        .and_then(|pending| pending.get(request_id).map(|p| (p.user_id, p.tx.clone())))
        .filter(|(owner, _)| *owner == user_id)
        .map(|(_, tx)| tx);
    if let Some(tx) = sender {
        let terminal = matches!(event, RelayEvent::Done | RelayEvent::Error(_));
        let _ = tx.send(event);
        if terminal {
            if let Ok(mut pending) = PENDING.lock() {
                pending.remove(request_id);
            }
        }
    }
}

fn fail_pending_for_user(user_id: Uuid, reason: &str) {
    let drained: Vec<(String, Pending)> = match PENDING.lock() {
        Ok(mut pending) => {
            let keys: Vec<String> = pending
                .iter()
                .filter(|(_, entry)| entry.user_id == user_id)
                .map(|(key, _)| key.clone())
                .collect();
            keys.into_iter()
                .filter_map(|key| pending.remove(&key).map(|entry| (key, entry)))
                .collect()
        }
        Err(_) => Vec::new(),
    };
    for (_, entry) in drained {
        let _ = entry.tx.send(RelayEvent::Error(reason.to_string()));
    }
}

/// Sends one request to the user's extension and streams the answer back.
async fn relay_turn(
    user_id: Uuid,
    prompt: &str,
    config: &Value,
    model: &str,
    tools: Option<&Vec<Value>>,
    stream_tx: Option<&mpsc::Sender<String>>,
) -> Result<String, ProviderError> {
    if !is_connected(user_id) {
        return Err("The Free AI router extension is not connected for this account. Open the General Bots browser extension and configure a free provider.".into());
    }
    let messages = if let Some(list) = config.as_array().filter(|list| !list.is_empty()) {
        Value::Array(list.clone())
    } else if let Some(list) = config
        .get("messages")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
    {
        Value::Array(list.clone())
    } else {
        json!([{ "role": "user", "content": prompt }])
    };
    let request_id = Uuid::new_v4().to_string();
    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    if let Ok(mut pending) = PENDING.lock() {
        pending.insert(
            request_id.clone(),
            Pending {
                user_id,
                tx: event_tx,
            },
        );
    } else {
        return Err("Free AI router state unavailable".into());
    }
    let mut frame = json!({
        "type": "request",
        "id": request_id,
        "provider": FREE,
        "model": model,
        "messages": messages,
    });
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        frame["tools"] = json!(tools);
    }
    if let Err(error) = send_frame(user_id, &frame) {
        if let Ok(mut pending) = PENDING.lock() {
            pending.remove(&request_id);
        }
        return Err(error.into());
    }
    let outcome = tokio::time::timeout(REQUEST_TIMEOUT, async {
        let mut full = String::new();
        loop {
            let Some(event) = event_rx.recv().await else {
                return Err("The Free AI router extension disconnected.".to_string());
            };
            match event {
                RelayEvent::Delta(text) => {
                    full.push_str(&text);
                    if let Some(tx) = stream_tx {
                        if tx.send(text).await.is_err() {
                            return Ok(full);
                        }
                    }
                }
                RelayEvent::Reasoning(text) => {
                    if let Some(tx) = stream_tx {
                        let _ = tx
                            .send(json!({ "__reasoning__": text }).to_string())
                            .await;
                    }
                }
                RelayEvent::ToolCall { name, arguments } => {
                    if let Some(tx) = stream_tx {
                        let msg = json!({
                            "__tool_call__": true,
                            "name": name,
                            "arguments": arguments,
                        });
                        let _ = tx.send(msg.to_string()).await;
                    }
                }
                RelayEvent::Done => return Ok(full),
                RelayEvent::Error(message) => return Err(message),
            }
        }
    })
    .await;
    if let Ok(mut pending) = PENDING.lock() {
        pending.remove(&request_id);
    }
    match outcome {
        Ok(result) => result.map_err(|message| message.into()),
        Err(_) => Err("Free AI router request timed out.".into()),
    }
}

/// `LLMProvider` that answers through the connected browser extension.
pub struct FreeRelayProvider {
    user_id: Uuid,
    model: String,
}

impl std::fmt::Debug for FreeRelayProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FreeRelayProvider")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl FreeRelayProvider {
    pub fn new(user_id: Uuid, model: String) -> Self {
        Self { user_id, model }
    }
}

#[async_trait]
impl botlib::traits::LLMProvider for FreeRelayProvider {
    async fn generate(
        &self,
        prompt: &str,
        config: &Value,
        model: &str,
        _key: &str,
    ) -> Result<String, ProviderError> {
        let selected = if model.trim().is_empty() {
            self.model.as_str()
        } else {
            model
        };
        relay_turn(self.user_id, prompt, config, selected, None, None).await
    }

    async fn generate_stream(
        &self,
        prompt: &str,
        config: &Value,
        tx: mpsc::Sender<String>,
        model: &str,
        _key: &str,
        tools: Option<&Vec<Value>>,
    ) -> Result<(), ProviderError> {
        let selected = if model.trim().is_empty() {
            self.model.as_str()
        } else {
            model
        };
        relay_turn(self.user_id, prompt, config, selected, tools, Some(&tx))
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconnected_user_is_reported_as_offline() {
        let user = Uuid::new_v4();
        assert!(!is_connected(user));
        assert!(send_control(user, json!({"type":"unlink"})).is_err());
    }

    #[test]
    fn register_and_unregister_track_one_connection() {
        let user = Uuid::new_v4();
        let (tx, _rx) = mpsc::unbounded_channel();
        let id = register(user, tx);
        assert!(is_connected(user));
        unregister(user, Uuid::new_v4());
        assert!(is_connected(user));
        unregister(user, id);
        assert!(!is_connected(user));
    }
}
