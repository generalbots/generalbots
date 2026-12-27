//! Offline tests for the Telegram publishing destination (#4582).
//! Network calls are replaced by `FakeTransport`; no live credentials are used.

mod connection_tests;
mod discovery_tests;
mod publish_tests;
mod receipt_tests;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botchannels::telegram::{TelegramRequest, TelegramResponse, TelegramTransport};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::publishing::{MediaKind, ProviderId, PublishRequest};

pub(super) const BOT_TOKEN: &str = "123456:synthetic-telegram-token-4582";
pub(super) const BOT_USER_ID: i64 = 777001;
pub(super) const CHAT_ID: &str = "-1001234567890";
pub(super) const SECOND_CHAT_ID: &str = "-1009876543210";

pub(super) struct FakeTransport {
    requests: Mutex<Vec<TelegramRequest>>,
    responses: Mutex<VecDeque<Result<TelegramResponse, String>>>,
}

impl FakeTransport {
    pub(super) fn new(responses: Vec<Result<TelegramResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    pub(super) fn requests(&self) -> Vec<TelegramRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl TelegramTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: TelegramRequest,
    ) -> Pin<Box<dyn Future<Output = Result<TelegramResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected telegram request".to_string()))
        })
    }
}

pub(super) fn json_response(status: u16, value: Value) -> Result<TelegramResponse, String> {
    Ok(TelegramResponse {
        status,
        body: value.to_string().into_bytes(),
        retry_after: None,
    })
}

pub(super) fn retry_response(
    status: u16,
    retry_after: Option<u64>,
    value: Value,
) -> Result<TelegramResponse, String> {
    Ok(TelegramResponse {
        status,
        body: value.to_string().into_bytes(),
        retry_after,
    })
}

pub(super) fn raw_response(status: u16, body: Vec<u8>) -> Result<TelegramResponse, String> {
    Ok(TelegramResponse {
        status,
        body,
        retry_after: None,
    })
}

pub(super) fn chat_json(
    id: i64,
    chat_type: &str,
    title: &str,
    username: Option<&str>,
) -> Value {
    let mut chat = json!({
        "id": id,
        "type": chat_type,
        "title": title,
    });
    if let Some(username) = username {
        chat["username"] = json!(username);
    }
    chat
}

pub(super) fn message_json(
    message_id: i64,
    chat_id: i64,
    username: Option<&str>,
) -> Value {    let mut chat = json!({"id": chat_id, "type": "channel"});
    if let Some(username) = username {
        chat["username"] = json!(username);
    }
    json!({
        "ok": true,
        "result": {
            "message_id": message_id,
            "chat": chat,
        }
    })
}

pub(super) fn auth_me() -> Result<TelegramResponse, String> {
    json_response(
        200,
        json!({"ok": true, "result": {"id": BOT_USER_ID, "is_bot": true, "username": "publisher_bot"}}),
    )
}

pub(super) fn ok_chat(id: i64, chat_type: &str, title: &str) -> Result<TelegramResponse, String> {
    json_response(200, json!({"ok": true, "result": chat_json(id, chat_type, title, None)}))
}

pub(super) fn update_with_chat(chat: Value) -> Value {
    json!({"update_id": 1, "channel_post": {"chat": chat}})
}

pub(super) fn member_json(status: &str, can_post: Option<bool>) -> Value {
    let mut member = json!({"status": status, "user": {"id": BOT_USER_ID, "is_bot": true}});
    if let Some(can_post) = can_post {
        member["can_post_messages"] = json!(can_post);
        member["can_send_messages"] = json!(can_post);
    }
    json!({"ok": true, "result": member})
}

pub(super) fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4582),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("telegram").expect("telegram provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello Telegram".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

pub(super) fn png_bytes() -> Vec<u8> {
    vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0]
}

pub(super) fn jpeg_bytes() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]
}

pub(super) fn mp4_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 16];
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes
}

pub(super) fn request_body(request: &TelegramRequest) -> Value {
    request
        .json_body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or(Value::Null)
}

pub(super) fn form_value<'a>(request: &'a TelegramRequest, key: &str) -> Option<&'a str> {
    request
        .form_fields
        .iter()
        .find_map(|(name, value)| if name == key { Some(value.as_str()) } else { None })
}

pub(super) fn header<'a>(request: &'a TelegramRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find_map(|(key, value)| if *key == name { Some(value.as_str()) } else { None })
}
