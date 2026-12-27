//! Mastodon HTTP transport and SSRF policy (#4587).
//!
//! The production transport re-validates every URL with the shared SSRF
//! policy, resolves and checks every address, disables redirects and rejects
//! non-global peers. Response bodies are size-capped; provider details stay in
//! logs and never reach callers.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use botsecurity_core::validation::{
    is_blocked_address, resolve_checked, validate_url_ssrf_strict,
};
use serde_json::Value;

use crate::providers::rest_client;

pub const JSON_RESPONSE_CAP: usize = 512 * 1024;
const REQUEST_TIMEOUT_SECS: u64 = 20;
pub(super) const USER_AGENT: &str = "generalbots-botintegrations";

#[derive(Clone)]
pub struct MastodonRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone)]
pub struct MastodonResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl MastodonResponse {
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

/// Narrow transport contract used by the Mastodon client and offline tests.
pub trait MastodonTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: MastodonRequest,
    ) -> Pin<Box<dyn Future<Output = Result<MastodonResponse, String>> + Send + 'a>>;
}

fn shared_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .connect_timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .build()
                .map_err(|error| {
                    log::error!("mastodon REST client init failed: {error}");
                })
                .ok()
        })
        .as_ref()
        .ok_or_else(|| rest_client::ERR_NETWORK.to_string())
}

async fn read_capped(
    mut response: reqwest::Response,
    cap: usize,
) -> Result<Vec<u8>, String> {
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    loop {
        let chunk = response.chunk().await.map_err(|error| {
            log::warn!("mastodon response read failed: {error}");
            rest_client::ERR_NETWORK.to_string()
        })?;
        let Some(chunk) = chunk else {
            return Ok(buffer);
        };
        if buffer.len().saturating_add(chunk.len()) > cap {
            log::warn!("mastodon response exceeded the {cap} byte cap");
            return Err(format!(
                "{}: response exceeds {cap} byte cap",
                rest_client::ERR_RESPONSE_CAP
            ));
        }
        buffer.extend_from_slice(chunk.as_ref());
    }
}

/// Production transport with SSRF validation, DNS checks and no redirects.
#[derive(Debug, Default)]
pub struct RestMastodonTransport;

impl MastodonTransport for RestMastodonTransport {
    fn send<'a>(
        &'a self,
        request: MastodonRequest,
    ) -> Pin<Box<dyn Future<Output = Result<MastodonResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let parsed = validate_url_ssrf_strict(&request.url).map_err(|error| {
                log::warn!("refusing Mastodon request URL: {}", error.detail());
                rest_client::invalid("mastodon request URL is not permitted".to_string())
            })?;
            if parsed.scheme() != "https" {
                return Err(rest_client::invalid(
                    "mastodon requests must use https".to_string(),
                ));
            }
            resolve_checked(&parsed).await.map_err(|error| {
                log::warn!("refusing Mastodon request host: {}", error.detail());
                rest_client::ERR_NETWORK.to_string()
            })?;
            let client = shared_client()?;
            let mut outgoing = client.request(request.method, request.url.as_str());
            for (name, value) in &request.headers {
                outgoing = outgoing.header(*name, value.as_str());
            }
            if let Some(body) = request.body.as_ref() {
                outgoing = outgoing.body(body.clone());
            }
            let response = outgoing.send().await.map_err(|error| {
                log::warn!("Mastodon request failed: {error}");
                rest_client::ERR_NETWORK.to_string()
            })?;
            if let Some(peer) = response.remote_addr() {
                if is_blocked_address(peer.ip()) {
                    log::warn!("Mastodon request connected to a non-global peer");
                    return Err(rest_client::ERR_NETWORK.to_string());
                }
            }
            let status = response.status().as_u16();
            let body = read_capped(response, request.response_cap).await?;
            Ok(MastodonResponse { status, body })
        })
    }
}
