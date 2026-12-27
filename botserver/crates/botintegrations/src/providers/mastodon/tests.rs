//! Offline request/state test support for the Mastodon adapter (#4587).
//! Network calls are fully replaced by `FakeTransport`; no live credentials
//! are used and no external Mastodon host is contacted.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::publishing::{MediaKind, PublishRequest, ProviderId};

mod connection_tests;
mod publish_tests;
mod receipt_tests;
mod security_tests;

const BASE_URL: &str = "https://mastodon.example";
const ACCESS_TOKEN: &str = "secret-access-token";

struct FakeTransport {
    requests: Mutex<Vec<MastodonRequest>>,
    responses: Mutex<VecDeque<Result<MastodonResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<MastodonResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Vec<MastodonRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl MastodonTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: MastodonRequest,
    ) -> Pin<Box<dyn Future<Output = Result<MastodonResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected provider request".to_string()))
        })
    }
}

fn json_response(status: u16, value: Value) -> Result<MastodonResponse, String> {
    Ok(MastodonResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

fn empty_response(status: u16) -> Result<MastodonResponse, String> {
    Ok(MastodonResponse {
        status,
        body: Vec::new(),
    })
}

fn credentials() -> MastodonCredentials {
    MastodonCredentials::from_parts(BASE_URL, ACCESS_TOKEN).expect("synthetic credentials")
}

fn client(transport: Arc<FakeTransport>) -> MastodonClient {
    MastodonClient::new(transport, BASE_URL).expect("valid mastodon test client")
}

fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4587),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("mastodon").expect("mastodon provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello https://example.com/a".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

fn mp4_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 32];
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes[8..12].copy_from_slice(b"isom");
    bytes
}

fn webm_bytes() -> Vec<u8> {
    let mut bytes = vec![0x1A, 0x45, 0xDF, 0xA3];
    bytes.extend_from_slice(&[0u8; 28]);
    bytes
}

fn account_json() -> Value {
    json!({
        "id": "108000",
        "username": "alice",
        "acct": "alice",
        "display_name": "Alice Example",
        "url": "https://mastodon.example/@alice"
    })
}

fn created_status_json(id: &str) -> Value {
    json!({
        "id": id,
        "url": format!("{BASE_URL}/@alice/{id}"),
        "account": { "acct": "alice" }
    })
}

fn media_pending(id: &str, status: u16) -> Result<MastodonResponse, String> {
    json_response(status, json!({ "id": id, "url": null }))
}

fn media_ready(id: &str) -> Result<MastodonResponse, String> {
    json_response(
        200,
        json!({ "id": id, "url": format!("{BASE_URL}/media/{id}.png") }),
    )
}

fn parse_body(request: &MastodonRequest) -> Value {
    request
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
        .unwrap_or(Value::Null)
}

fn request_body_text(request: &MastodonRequest) -> String {
    String::from_utf8_lossy(request.body.as_deref().unwrap_or_default()).into_owned()
}
