//! Offline request/state tests for the Threads publishing destination (#4579).
//! Network calls are replaced by `FakeTransport`; no live credentials are used.

mod connection_tests;
mod publish_tests;
mod receipt_tests;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botchannels::threads::{
    ThreadsProvider, ThreadsRequest, ThreadsResponse, ThreadsTransport,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::publishing::{MediaKind, ProviderId, PublishRequest};

pub(super) const ACCESS_TOKEN: &str = "threads-token-synthetic-4579";
pub(super) const ACCOUNT_ID: &str = "12345678901234567";
pub(super) const USERNAME: &str = "alice.threads";

pub(super) struct FakeTransport {
    requests: Mutex<Vec<ThreadsRequest>>,
    responses: Mutex<VecDeque<Result<ThreadsResponse, String>>>,
}

impl FakeTransport {
    pub(super) fn new(responses: Vec<Result<ThreadsResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    pub(super) fn requests(&self) -> Vec<ThreadsRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl ThreadsTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected threads request".to_string()))
        })
    }
}

pub(super) fn json_response(status: u16, value: Value) -> Result<ThreadsResponse, String> {
    Ok(ThreadsResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

pub(super) fn raw_response(status: u16, body: Vec<u8>) -> Result<ThreadsResponse, String> {
    Ok(ThreadsResponse { status, body })
}

pub(super) fn profile_response() -> Result<ThreadsResponse, String> {
    json_response(
        200,
        json!({ "id": ACCOUNT_ID, "username": USERNAME }),
    )
}

pub(super) fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime")
}

pub(super) fn fixture_provider(
    responses: Vec<Result<ThreadsResponse, String>>,
) -> (ThreadsProvider, Arc<FakeTransport>) {
    let transport = FakeTransport::new(responses);
    let provider = ThreadsProvider::with_transport(transport.clone()).with_poll_policy(4, 0);
    (provider, transport)
}

pub(super) fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4579),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("threads").expect("threads provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello Threads".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

pub(super) fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

pub(super) fn jpeg_bytes(width: u16, height: u16) -> Vec<u8> {
    // Minimal baseline JPEG segment: SOI, SOF0 with dimensions, EOI.
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
    bytes.extend_from_slice(&[0xFF, 0xD9]);
    bytes
}

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

pub(super) fn mp4_bytes(duration_secs: u32, brand: &[u8; 4]) -> Vec<u8> {
    let timescale = 1_000u32;
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&timescale.to_be_bytes());
    mvhd[16..20].copy_from_slice(&(duration_secs * timescale).to_be_bytes());
    let moov = mp4_box(b"moov", &mp4_box(b"mvhd", &mvhd));
    let mut ftyp_payload = brand.to_vec();
    ftyp_payload.extend_from_slice(&[0u8; 4]);
    let mut out = mp4_box(b"ftyp", &ftyp_payload);
    out.extend_from_slice(&moov);
    out
}

pub(super) fn form_value(request: &ThreadsRequest, key: &str) -> Option<String> {
    request
        .form
        .iter()
        .find_map(|(name, value)| if *name == key { Some(value.clone()) } else { None })
}

pub(super) fn query_value(request: &ThreadsRequest, key: &str) -> Option<String> {
    request
        .query
        .iter()
        .find_map(|(name, value)| if *name == key { Some(value.clone()) } else { None })
}
