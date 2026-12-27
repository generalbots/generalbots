//! Offline deterministic tests for the LinkedIn Organic provider (#4578).
//! Network calls are replaced by `FakeTransport`; no live credentials or
//! LinkedIn hosts are ever contacted.

mod connection_tests;
mod publish_tests;
mod receipt_tests;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use uuid::Uuid;

use super::client::{LinkedInRequest, LinkedInResponse, LinkedInTransport};
use crate::publishing::{MediaKind, ProviderId, PublishRequest};

pub(super) const ACCESS_TOKEN: &str = "linkedin-oauth-synthetic-4578";
pub(super) const MEMBER_ID: &str = "member-42";
pub(super) const ORGANIZATION_ID: &str = "900123";

pub(super) struct FakeTransport {
    requests: Mutex<Vec<LinkedInRequest>>,
    responses: Mutex<VecDeque<Result<LinkedInResponse, String>>>,
}

impl FakeTransport {
    pub(super) fn new(responses: Vec<Result<LinkedInResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    pub(super) fn requests(&self) -> Vec<LinkedInRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl LinkedInTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: LinkedInRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LinkedInResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected linkedin request".to_string()))
        })
    }
}

pub(super) fn json_response(status: u16, value: Value) -> Result<LinkedInResponse, String> {
    Ok(LinkedInResponse {
        status,
        headers: Vec::new(),
        body: value.to_string().into_bytes(),
    })
}

pub(super) fn header_response(
    status: u16,
    headers: &[(&str, &str)],
    value: Option<Value>,
) -> Result<LinkedInResponse, String> {
    Ok(LinkedInResponse {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        body: value
            .map(|value| value.to_string().into_bytes())
            .unwrap_or_default(),
    })
}

pub(super) fn raw_response(status: u16, body: Vec<u8>) -> Result<LinkedInResponse, String> {
    Ok(LinkedInResponse {
        status,
        headers: Vec::new(),
        body,
    })
}

pub(super) fn userinfo_response() -> Result<LinkedInResponse, String> {
    json_response(
        200,
        json!({
            "sub": MEMBER_ID,
            "name": "Alice Fixture",
            "given_name": "Alice",
            "family_name": "Fixture"
        }),
    )
}

pub(super) fn organizations_response() -> Result<LinkedInResponse, String> {
    json_response(
        200,
        json!({
            "elements": [
                {
                    "state": "APPROVED",
                    "role": "ADMINISTRATOR",
                    "organization": {
                        "id": 900123,
                        "localizedName": "Fixture Page",
                        "vanityName": "fixture-page"
                    }
                }
            ]
        }),
    )
}

pub(super) fn image_upload_response() -> Result<LinkedInResponse, String> {
    json_response(
        200,
        json!({
            "value": {
                "uploadUrl": "https://upload.invalid/linkedin/image-part",
                "image": "urn:li:image:C4E22AQH"
            }
        }),
    )
}

pub(super) fn video_upload_response(file_len: usize) -> Result<LinkedInResponse, String> {
    json_response(
        200,
        json!({
            "value": {
                "video": "urn:li:video:C4E22AQV",
                "uploadToken": "synthetic-upload-token",
                "uploadInstructions": [{
                    "uploadUrl": "https://upload.invalid/linkedin/video-part",
                    "firstByte": 0,
                    "lastByte": file_len.saturating_sub(1)
                }]
            }
        }),
    )
}

pub(super) fn created_post_response() -> Result<LinkedInResponse, String> {
    header_response(
        201,
        &[("x-restli-id", "urn:li:share:7400000000000000001")],
        None,
    )
}

pub(super) fn png_bytes() -> Vec<u8> {
    vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0]
}

pub(super) fn mp4_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 16];
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes
}

pub(super) fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4578),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("linkedin_organic").expect("linkedin_organic provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello LinkedIn".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

pub(super) fn request_body(request: &LinkedInRequest) -> Value {
    request
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or(Value::Null)
}

pub(super) fn header<'a>(request: &'a LinkedInRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value.as_str()))
}
