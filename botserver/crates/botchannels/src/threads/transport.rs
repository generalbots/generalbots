//! Transport seam for the Threads Graph API (#4579).
//!
//! Access tokens are sent only to the fixed Threads hosts and never appear in
//! logs or error sentinels. Offline fixtures implement [`ThreadsTransport`].

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

pub const API_BASE: &str = "https://graph.threads.net/v1.0";
pub const GRAPH_BASE: &str = "https://graph.threads.net";
pub const WEB_BASE: &str = "https://www.threads.net";
pub const REFRESH_URL: &str = "https://graph.threads.net/refresh_access_token";

const REQUEST_TIMEOUT_SECS: u64 = 20;
const USER_AGENT: &str = "generalbots-threads";

/// One outbound Graph API request. Form fields carry the access token for the
/// container endpoints, matching the documented Threads publishing API.
#[derive(Clone)]
pub struct ThreadsRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub form: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub response_cap: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadsResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl ThreadsResponse {
    pub fn json(&self, what: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.body).map_err(|error| {
            log::warn!("Threads {what} returned malformed JSON: {error}");
            "invalid_response: Threads returned malformed JSON".to_string()
        })
    }
}

/// Narrow transport contract used by the client and offline fixtures.
pub trait ThreadsTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>>;
}

fn shared_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .connect_timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .build()
                .map_err(|error| log::error!("Threads http client init failed: {error}"))
                .ok()
        })
        .as_ref()
        .ok_or_else(|| "provider_unreachable".to_string())
}

async fn read_capped(mut response: reqwest::Response, cap: usize) -> Result<Vec<u8>, String> {
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    loop {
        let chunk = response.chunk().await.map_err(|error| {
            log::warn!("Threads response read failed: {error}");
            "provider_unreachable".to_string()
        })?;
        let Some(chunk) = chunk else {
            return Ok(buffer);
        };
        if buffer.len().saturating_add(chunk.len()) > cap {
            log::warn!("Threads response exceeded the {cap} byte cap");
            return Err(format!("response_too_large: exceeds {cap} byte cap"));
        }
        buffer.extend_from_slice(chunk.as_ref());
    }
}

/// Production transport backed by reqwest.
#[derive(Debug, Default)]
pub struct ReqwestThreadsTransport;

impl ReqwestThreadsTransport {
    pub fn new() -> Self {
        Self
    }
}

impl ThreadsTransport for ReqwestThreadsTransport {
    fn send<'a>(
        &'a self,
        request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let client = shared_client()?;
            let mut outgoing = client
                .request(request.method, &request.url)
                .header(reqwest::header::USER_AGENT, USER_AGENT);
            if !request.query.is_empty() {
                outgoing = outgoing.query(&request.query);
            }
            if !request.form.is_empty() {
                outgoing = outgoing.form(&request.form);
            }
            let response = outgoing.send().await.map_err(|error| {
                log::warn!("Threads request failed: {error}");
                "provider_unreachable".to_string()
            })?;
            let status = response.status().as_u16();
            let body = read_capped(response, request.response_cap).await?;
            Ok(ThreadsResponse { status, body })
        })
    }
}


/// Backwards-compatible alias for the REST transport.
pub type RestThreadsTransport = ReqwestThreadsTransport;
