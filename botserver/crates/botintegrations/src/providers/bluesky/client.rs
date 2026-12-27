//! AT Protocol XRPC client for Bluesky (#4581).
//!
//! Network I/O goes through [`AtpTransport`] so offline tests can drive the
//! complete session/upload/poll/record flow with a fake transport. Response
//! bodies are size-capped and provider error details stay out of client-facing
//! sentinels; identifiers, app passwords and JWTs are never logged.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};

use super::connection::{validate_identifier, BlueskyCredentials};
use crate::providers::rest_client::{self, RestRequest};

pub const DEFAULT_PDS_ORIGIN: &str = "https://bsky.social";
pub const DEFAULT_VIDEO_ORIGIN: &str = "https://video.bsky.app";
const DEFAULT_POLL_INTERVAL_MS: u64 = 2_000;
const DEFAULT_POLL_MAX_ATTEMPTS: u32 = 60;
pub const JSON_RESPONSE_CAP: usize = 512 * 1024;
pub(super) const USER_AGENT: &str = "generalbots-botintegrations";

#[derive(Clone)]
pub struct AtpRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone)]
pub struct AtpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl AtpResponse {
    pub fn require_success(&self, what: &str) -> Result<(), String> {
        if (200..300).contains(&self.status) {
            return Ok(());
        }
        log::warn!("{what} failed with status {}", self.status);
        Err(format!(
            "provider_request_failed: {what} returned status {}",
            self.status
        ))
    }

    pub fn json(&self, what: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.body).map_err(|error| {
            log::warn!("{what} returned malformed JSON: {error}");
            "invalid_response: provider returned malformed JSON".to_string()
        })
    }
}

/// Narrow transport contract used by the Bluesky client and offline tests.
pub trait AtpTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: AtpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AtpResponse, String>> + Send + 'a>>;
}

/// Production transport backed by the shared HTTPS REST executor.
#[derive(Debug, Default)]
pub struct RestAtpTransport;

impl AtpTransport for RestAtpTransport {
    fn send<'a>(
        &'a self,
        request: AtpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AtpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let response = rest_client::send(RestRequest {
                method: request.method,
                url: request.url,
                headers: request.headers,
                body: request.body,
                response_cap: request.response_cap,
            })
            .await?;
            Ok(AtpResponse {
                status: response.status,
                body: response.body.to_vec(),
            })
        })
    }
}

#[derive(Clone)]
pub struct BlueskySession {
    pub did: String,
    pub handle: String,
    pub access_jwt: String,
    pub pds_host: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreatedRecord {
    pub uri: String,
    pub cid: Option<String>,
}


#[derive(Clone)]
pub struct BlueskyClient {
    pub(super) transport: Arc<dyn AtpTransport>,
    pub(super) pds_origin: String,
    pub(super) video_origin: String,
    pub(super) poll_interval_ms: u64,
    pub(super) poll_max_attempts: u32,
}

fn json_headers(auth: Option<&str>) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("content-type", "application/json".to_string()),
        ("accept", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ];
    if let Some(token) = auth {
        headers.push(("authorization", format!("Bearer {token}")));
    }
    headers
}

fn bearer_headers(token: &str) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {token}")),
        ("accept", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ]
}

pub(super) fn required_text(value: &Value, key: &str, missing: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| missing.to_string())
}

fn host_of(url: &str) -> Option<String> {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
}

fn session_pds_host(value: &Value) -> Option<String> {
    let services = value.pointer("/didDoc/service")?.as_array()?;
    services.iter().find_map(|service| {
        let id = service.get("id").and_then(Value::as_str)?;
        if !id.ends_with("#atproto_pds") {
            return None;
        }
        let endpoint = service.get("serviceEndpoint").and_then(Value::as_str)?;
        host_of(endpoint)
    })
}

impl BlueskyClient {
    pub fn new(transport: Arc<dyn AtpTransport>) -> Self {
        Self {
            transport,
            pds_origin: DEFAULT_PDS_ORIGIN.to_string(),
            video_origin: DEFAULT_VIDEO_ORIGIN.to_string(),
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            poll_max_attempts: DEFAULT_POLL_MAX_ATTEMPTS,
        }
    }

    pub fn with_origins(mut self, pds_origin: &str, video_origin: &str) -> Self {
        self.pds_origin = pds_origin.trim_end_matches('/').to_string();
        self.video_origin = video_origin.trim_end_matches('/').to_string();
        self
    }

    pub fn with_poll_policy(mut self, max_attempts: u32, interval_ms: u64) -> Self {
        self.poll_max_attempts = max_attempts;
        self.poll_interval_ms = interval_ms;
        self
    }

    pub async fn create_session(
        &self,
        credentials: &BlueskyCredentials,
    ) -> Result<BlueskySession, String> {
        validate_identifier(&credentials.identifier)
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        if credentials.app_password.trim().is_empty() {
            return Err("invalid_request: bluesky app_password is required".to_string());
        }
        let payload = json!({
            "identifier": credentials.identifier.trim(),
            "password": credentials.app_password.trim(),
        });
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::POST,
                url: format!("{}/xrpc/com.atproto.server.createSession", self.pds_origin),
                headers: json_headers(None),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        if !(200..300).contains(&response.status) {
            log::warn!("bluesky createSession rejected with status {}", response.status);
            return Err("provider_request_failed: bluesky session rejected".to_string());
        }
        let body = response.json("bluesky createSession")?;
        let access_jwt = required_text(&body, "accessJwt", "invalid_response: missing accessJwt")?;
        let did = required_text(&body, "did", "invalid_response: missing did")?;
        let handle = required_text(&body, "handle", "invalid_response: missing handle")?;
        let pds_host = session_pds_host(&body)
            .or_else(|| host_of(&self.pds_origin))
            .unwrap_or_else(|| "bsky.social".to_string());
        Ok(BlueskySession {
            did,
            handle,
            access_jwt,
            pds_host,
        })
    }

    pub async fn upload_blob(
        &self,
        access_jwt: &str,
        bytes: &[u8],
        mime: &str,
    ) -> Result<Value, String> {
        let headers = vec![
            ("authorization", format!("Bearer {access_jwt}")),
            ("content-type", mime.to_string()),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::POST,
                url: format!("{}/xrpc/com.atproto.repo.uploadBlob", self.pds_origin),
                headers,
                body: Some(bytes.to_vec()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Bluesky blob upload")?;
        let body = response.json("Bluesky blob upload")?;
        body.get("blob")
            .filter(|blob| blob.is_object())
            .cloned()
            .ok_or_else(|| "invalid_response: bluesky uploadBlob returned no blob".to_string())
    }

    pub async fn create_record(
        &self,
        access_jwt: &str,
        did: &str,
        record: Value,
    ) -> Result<CreatedRecord, String> {
        let payload = json!({
            "repo": did,
            "collection": "app.bsky.feed.post",
            "record": record,
        });
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::POST,
                url: format!("{}/xrpc/com.atproto.repo.createRecord", self.pds_origin),
                headers: json_headers(Some(access_jwt)),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Bluesky createRecord")?;
        let body = response.json("Bluesky createRecord")?;
        let uri = required_text(&body, "uri", "invalid_response: missing record uri")?;
        let cid = body
            .get("cid")
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(CreatedRecord { uri, cid })
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("invalid_request: asset URL must be absolute http(s)".to_string());
        }
        let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::GET,
                url: url.to_string(),
                headers: vec![
                    ("accept", "*/*".to_string()),
                    ("user-agent", USER_AGENT.to_string()),
                ],
                body: None,
                response_cap: cap,
            })
            .await?;
        if (200..300).contains(&response.status) && response.body.len() as u64 > max_bytes {
            return Err(format!("asset_too_large: {max_bytes}"));
        }
        response.require_success("Bluesky asset download")?;
        Ok(response.body)
    }

    pub async fn get_authenticated(
        &self,
        access_jwt: &str,
        url: String,
        what: &str,
    ) -> Result<(Value, u16), String> {
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(access_jwt),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success(what)?;
        let status = response.status;
        Ok((response.json(what)?, status))
    }
}

