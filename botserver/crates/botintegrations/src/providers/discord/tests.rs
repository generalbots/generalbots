//! Offline tests for the Discord publishing destination (#4589).
//! Network calls are replaced by `FakeTransport`; no live credentials are used.

mod connection_tests;
mod publish_tests;
mod receipt_tests;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botchannels::discord::{DiscordRequest, DiscordResponse, DiscordTransport};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::publishing::{MediaKind, ProviderId, PublishRequest};

pub(super) const BOT_TOKEN: &str = "bot-token-synthetic-4589";
pub(super) const WEBHOOK_URL: &str =
    "https://discord.com/api/webhooks/123456789012345678/synthetic-webhook-token";
pub(super) const GUILD_ID: &str = "111111111111111111";
pub(super) const CHANNEL_ID: &str = "222222222222222222";

pub(super) struct FakeTransport {
    requests: Mutex<Vec<DiscordRequest>>,
    responses: Mutex<VecDeque<Result<DiscordResponse, String>>>,
}

impl FakeTransport {
    pub(super) fn new(responses: Vec<Result<DiscordResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    pub(super) fn requests(&self) -> Vec<DiscordRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl DiscordTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: DiscordRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DiscordResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected discord request".to_string()))
        })
    }
}

pub(super) fn json_response(status: u16, value: Value) -> Result<DiscordResponse, String> {
    Ok(DiscordResponse {
        status,
        body: value.to_string().into_bytes(),
        retry_after: None,
    })
}

pub(super) fn retry_response(
    status: u16,
    retry_after: Option<u64>,
    value: Value,
) -> Result<DiscordResponse, String> {
    Ok(DiscordResponse {
        status,
        body: value.to_string().into_bytes(),
        retry_after,
    })
}

pub(super) fn raw_response(status: u16, body: Vec<u8>) -> Result<DiscordResponse, String> {
    Ok(DiscordResponse {
        status,
        body,
        retry_after: None,
    })
}

pub(super) fn channel_json(id: &str, channel_type: u8, guild_id: &str) -> Value {
    json!({
        "id": id,
        "name": "announcements",
        "type": channel_type,
        "guild_id": guild_id,
        "position": 1,
        "topic": "Updates"
    })
}

pub(super) fn message_json(id: &str, channel_id: &str, guild_id: &str) -> Value {
    json!({
        "id": id,
        "channel_id": channel_id,
        "guild_id": guild_id,
        "content": "",
        "timestamp": "2026-01-01T00:00:00+00:00"
    })
}

pub(super) fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4589),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("discord").expect("discord provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello Discord".to_string()),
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

pub(super) fn mp4_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 16];
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes
}

pub(super) fn webm_bytes() -> Vec<u8> {
    vec![0x1A, 0x45, 0xDF, 0xA3, 0, 0, 0, 0]
}

pub(super) fn request_body(request: &DiscordRequest) -> Value {
    request
        .json_body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or(Value::Null)
}

pub(super) fn header<'a>(request: &'a DiscordRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find_map(|(key, value)| if *key == name { Some(value.as_str()) } else { None })
}
