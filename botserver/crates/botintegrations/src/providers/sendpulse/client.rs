//! SendPulse REST transport and OAuth 2.0 client-credentials exchange.
//!
//! SendPulse uses OAuth 2.0 client credentials issued from the account API
//! settings. The exchange happens at invocation time from the Vault-stored
//! credentials, so a short-lived access token is never persisted to the
//! database or written to logs. Every request is capped and returns only the
//! static sentinels understood by the integration action handler.

use std::future::Future;
use std::pin::Pin;

use serde_json::{json, Value};

use super::connection::SendPulseCredentials;
use crate::providers::rest_client::{self, RestRequest, MAX_RESPONSE_BYTES};

pub const API_ORIGIN: &str = "https://api.sendpulse.com";
pub const OAUTH_PATH: &str = "/oauth/authorize";
pub const USER_AGENT: &str = "generalbots-botintegrations";

#[derive(Clone)]
pub struct SendPulseRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone)]
pub struct SendPulseResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl SendPulseResponse {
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
pub trait SendPulseTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: SendPulseRequest,
    ) -> Pin<Box<dyn Future<Output = Result<SendPulseResponse, String>> + Send + 'a>>;
}

#[derive(Debug, Default)]
pub struct RestSendPulseTransport;

impl SendPulseTransport for RestSendPulseTransport {
    fn send<'a>(
        &'a self,
        request: SendPulseRequest,
    ) -> Pin<Box<dyn Future<Output = Result<SendPulseResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let response = rest_client::send(RestRequest {
                method: request.method,
                url: request.url,
                headers: request.headers,
                body: request.body,
                response_cap: request.response_cap,
            })
            .await?;
            Ok(SendPulseResponse {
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
    bearer: Option<&str>,
    body: Option<Value>,
) -> SendPulseRequest {
    let mut headers = vec![
        ("accept", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ];
    if let Some(token) = bearer.filter(|token| !token.is_empty()) {
        headers.push(("authorization", format!("Bearer {token}")));
    }
    let body = body.map(|value| value.to_string().into_bytes());
    if body.is_some() {
        headers.push(("content-type", "application/json".to_string()));
    }
    SendPulseRequest {
        method,
        url,
        headers,
        body,
        response_cap: MAX_RESPONSE_BYTES,
    }
}

pub(crate) fn authorize_request(mut request: SendPulseRequest, token: &str) -> SendPulseRequest {
    request
        .headers
        .push(("authorization", format!("Bearer {token}")));
    request
}

pub(crate) fn token_request(client_id: &str, client_secret: &str) -> SendPulseRequest {
    json_request(
        reqwest::Method::POST,
        origin(OAUTH_PATH),
        None,
        Some(json!({
            "grant_type": "client_credentials",
            "client_id": client_id,
            "client_secret": client_secret,
        })),
    )
}

pub(crate) fn extract_access_token(response: &SendPulseResponse) -> Result<String, String> {
    response.require_success("SendPulse OAuth token")?;
    let body = response.json("SendPulse OAuth token")?;
    let token = body
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| {
            "invalid_response: SendPulse token response is missing access_token".to_string()
        })?;
    Ok(token.to_string())
}

/// Resolves the Bearer token for one call. Client credentials are exchanged
/// for a fresh short-lived token on every invocation; a Vault-stored access
/// token is used directly when no client pair is present.
pub(crate) async fn resolve_access_token(
    credentials: &SendPulseCredentials,
    transport: &dyn SendPulseTransport,
) -> Result<String, String> {
    if let (Some(client_id), Some(client_secret)) =
        (&credentials.client_id, &credentials.client_secret)
    {
        let response = transport
            .send(token_request(client_id, client_secret))
            .await?;
        return extract_access_token(&response);
    }
    credentials.access_token.clone().ok_or_else(|| {
        rest_client::invalid(
            "credential keys client_id and client_secret or access_token are required"
                .to_string(),
        )
    })
}
