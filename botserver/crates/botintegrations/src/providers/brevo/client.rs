//! Brevo REST transport (#4793).
//!
//! Brevo authenticates with the `api-key` request header. Every request is
//! capped and returns only the static sentinels understood by the integration
//! action handler; provider-side details stay in the server log.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use crate::providers::rest_client::{self, RestRequest, MAX_RESPONSE_BYTES};

pub const API_ORIGIN: &str = "https://api.brevo.com/v3";
pub const USER_AGENT: &str = "generalbots-botintegrations";

#[derive(Clone)]
pub struct BrevoRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone)]
pub struct BrevoResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl BrevoResponse {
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

/// Narrow transport contract shared by the production client and offline
/// fixture tests. Requests carry no implicit logging or credential fallbacks.
pub trait BrevoTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: BrevoRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrevoResponse, String>> + Send + 'a>>;
}

#[derive(Debug, Default)]
pub struct RestBrevoTransport;

impl BrevoTransport for RestBrevoTransport {
    fn send<'a>(
        &'a self,
        request: BrevoRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrevoResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let response = rest_client::send(RestRequest {
                method: request.method,
                url: request.url,
                headers: request.headers,
                body: request.body,
                response_cap: request.response_cap,
            })
            .await?;
            Ok(BrevoResponse {
                status: response.status,
                body: response.body.to_vec(),
            })
        })
    }
}

pub(crate) fn origin(path: &str) -> String {
    format!("{API_ORIGIN}{path}")
}

pub(crate) fn json_request(
    method: reqwest::Method,
    url: String,
    api_key: Option<&str>,
    body: Option<Value>,
) -> BrevoRequest {
    let mut headers = vec![
        ("accept", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ];
    if let Some(key) = api_key {
        headers.push(("api-key", key.to_string()));
    }
    let body = body.map(|value| value.to_string().into_bytes());
    if body.is_some() {
        headers.push(("content-type", "application/json".to_string()));
    }
    BrevoRequest {
        method,
        url,
        headers,
        body,
        response_cap: MAX_RESPONSE_BYTES,
    }
}
