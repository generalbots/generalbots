//! HTTPS transport seam for the LinkedIn Organic adapter (#4578).
//!
//! Production calls use reqwest with a hard response byte cap and one bounded
//! retry hint on 429; offline fixtures implement [`LinkedInTransport`] to
//! drive the complete flow without network I/O.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

pub const JSON_RESPONSE_CAP: usize = 512 * 1024;
pub(crate) const USER_AGENT: &str = "generalbots-botintegrations";
const REQUEST_TIMEOUT_SECS: u64 = 20;

#[derive(Clone)]
pub struct LinkedInRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone, Debug)]
pub struct LinkedInResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl LinkedInResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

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

/// Narrow transport contract used by the LinkedIn client and offline fixtures.
pub trait LinkedInTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: LinkedInRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LinkedInResponse, String>> + Send + 'a>>;
}

fn shared_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .connect_timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .build()
                .map_err(|error| {
                    log::error!("LinkedIn REST http client init failed: {error}");
                })
                .ok()
        })
        .as_ref()
        .ok_or_else(|| "provider_unreachable".to_string())
}

async fn read_capped(mut response: reqwest::Response, cap: usize) -> Result<Vec<u8>, String> {
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    loop {
        let chunk = response.chunk().await.map_err(|error| {
            log::warn!("LinkedIn response read failed: {error}");
            "provider_unreachable".to_string()
        })?;
        let Some(chunk) = chunk else {
            return Ok(buffer);
        };
        if buffer.len().saturating_add(chunk.len()) > cap {
            log::warn!("LinkedIn response exceeded the {cap} byte cap");
            return Err(format!("response_too_large: exceeds {cap} byte cap"));
        }
        buffer.extend_from_slice(chunk.as_ref());
    }
}

/// Production transport backed by reqwest with a hard response byte cap.
#[derive(Debug, Default)]
pub struct RestLinkedInTransport;

impl LinkedInTransport for RestLinkedInTransport {
    fn send<'a>(
        &'a self,
        request: LinkedInRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LinkedInResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let mut outgoing = shared_client()?.request(request.method, &request.url);
            for (name, value) in &request.headers {
                outgoing = outgoing.header(*name, value);
            }
            if let Some(body) = request.body {
                outgoing = outgoing.body(body);
            }
            let response = outgoing.send().await.map_err(|error| {
                log::warn!("LinkedIn REST request failed: {error}");
                "provider_unreachable".to_string()
            })?;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(name, value)| {
                    value
                        .to_str()
                        .ok()
                        .map(|value| (name.as_str().to_string(), value.to_string()))
                })
                .collect();
            if status == 429 {
                let wait = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(5)
                    .min(20);
                log::info!("LinkedIn answered 429; retrying once after {wait}s");
                tokio::time::sleep(Duration::from_secs(wait)).await;
                return Err("provider_rate_limited: linkedin rate limited; retry later".to_string());
            }
            let body = read_capped(response, request.response_cap).await?;
            Ok(LinkedInResponse {
                status,
                headers,
                body,
            })
        })
    }
}

