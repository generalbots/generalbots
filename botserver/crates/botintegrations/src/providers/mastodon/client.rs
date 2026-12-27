//! Mastodon REST client for connection verification and status actions (#4587).
//!
//! Every request is built from the connection's validated HTTPS instance
//! origin, so the bearer token is only ever sent to that host. The production
//! transport (`transport.rs`) enforces the shared SSRF policy and disables
//! redirects; media upload/polling lives in `media.rs`.

use std::sync::Arc;

use botsecurity_core::validation::validate_url_ssrf_strict;
use serde_json::{json, Value};

use super::connection::{validate_base_url, MastodonAccount};
use super::transport::USER_AGENT;
pub use super::transport::{
    MastodonRequest, MastodonResponse, MastodonTransport, RestMastodonTransport, JSON_RESPONSE_CAP,
};
use crate::providers::rest_client;

const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;
const DEFAULT_POLL_MAX_ATTEMPTS: u32 = 60;

pub(super) fn json_headers(token: &str) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {token}")),
        ("accept", "application/json".to_string()),
        ("content-type", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ]
}

pub(super) fn bearer_headers(token: &str) -> Vec<(&'static str, String)> {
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

fn bounded_account_text(raw: &str, fallback: &str) -> String {
    let text: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(512)
        .collect();
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

#[derive(Clone)]
pub struct MastodonClient {
    pub(super) transport: Arc<dyn MastodonTransport>,
    pub(super) base_url: String,
    base_host: String,
    pub(super) poll_interval_ms: u64,
    pub(super) poll_max_attempts: u32,
}

impl MastodonClient {
    pub fn new(
        transport: Arc<dyn MastodonTransport>,
        base_url: &str,
    ) -> Result<Self, String> {
        let canonical = validate_base_url(base_url)?;
        let parsed = validate_url_ssrf_strict(&canonical)
            .map_err(|_| "mastodon base_url is not permitted".to_string())?;
        let base_host = parsed
            .host_str()
            .map(str::to_ascii_lowercase)
            .filter(|host| !host.is_empty())
            .ok_or_else(|| "mastodon base_url has no host".to_string())?;
        Ok(Self {
            transport,
            base_url: canonical,
            base_host,
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            poll_max_attempts: DEFAULT_POLL_MAX_ATTEMPTS,
        })
    }

    pub fn with_poll_policy(mut self, max_attempts: u32, interval_ms: u64) -> Self {
        self.poll_max_attempts = max_attempts;
        self.poll_interval_ms = interval_ms;
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub(super) fn endpoint(&self, path: &str) -> Result<String, String> {
        if !path.starts_with('/') || path.starts_with("//") {
            return Err(rest_client::invalid(
                "mastodon API path is invalid".to_string(),
            ));
        }
        let url = format!("{}{}", self.base_url, path);
        let parsed = validate_url_ssrf_strict(&url).map_err(|error| {
            log::warn!("refusing Mastodon endpoint URL: {}", error.detail());
            rest_client::invalid("mastodon instance URL is not permitted".to_string())
        })?;
        let host = parsed.host_str().map(str::to_ascii_lowercase);
        if parsed.scheme() != "https" || host.as_deref() != Some(self.base_host.as_str()) {
            return Err(rest_client::invalid(
                "mastodon request target changed host".to_string(),
            ));
        }
        Ok(url)
    }

    pub(super) fn check_token(token: &str) -> Result<(), String> {
        if token.trim().is_empty() || token.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(rest_client::invalid(
                "mastodon access_token is required".to_string(),
            ));
        }
        Ok(())
    }

    pub(super) async fn send(
        &self,
        request: MastodonRequest,
    ) -> Result<MastodonResponse, String> {
        self.transport.send(request).await
    }

    pub async fn verify_credentials(&self, token: &str) -> Result<MastodonAccount, String> {
        Self::check_token(token)?;
        let url = self.endpoint("/api/v1/accounts/verify_credentials")?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(token),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon account verification")?;
        let body = response.json("Mastodon account verification")?;
        let id = required_text(&body, "id", "invalid_response: missing account id")?;
        let username = required_text(&body, "username", "invalid_response: missing username")?;
        let acct = body
            .get("acct")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| username.clone());
        let display_name = body
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| acct.clone());
        let url = body
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| value.starts_with("https://"))
            .map(str::to_string);
        Ok(MastodonAccount {
            id,
            username,
            acct: bounded_account_text(&acct, &username),
            display_name: bounded_account_text(&display_name, &username),
            url,
            instance: self.base_url.clone(),
        })
    }

    pub async fn list_timeline(
        &self,
        token: &str,
        limit: usize,
    ) -> Result<(Value, u16), String> {
        Self::check_token(token)?;
        let url = self.endpoint(&format!("/api/v1/timelines/home?limit={limit}"))?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(token),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon home timeline")?;
        let status = response.status;
        Ok((response.json("Mastodon home timeline")?, status))
    }

    pub async fn search(
        &self,
        token: &str,
        query: &str,
        limit: usize,
    ) -> Result<(Value, u16), String> {
        Self::check_token(token)?;
        let url = self.endpoint(&format!(
            "/api/v2/search?q={}&limit={limit}",
            urlencoding::encode(query)
        ))?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(token),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon search")?;
        let status = response.status;
        Ok((response.json("Mastodon search")?, status))
    }

    pub async fn get_status(
        &self,
        token: &str,
        status_id: &str,
    ) -> Result<(Value, u16), String> {
        Self::check_token(token)?;
        let id = super::limits::validate_resource_id(status_id, "status_id")
            .map_err(rest_client::invalid)?;
        let url = self.endpoint(&format!(
            "/api/v1/statuses/{}",
            urlencoding::encode(&id)
        ))?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(token),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon status get")?;
        let status = response.status;
        Ok((response.json("Mastodon status get")?, status))
    }

    pub async fn create_status(&self, token: &str, payload: &Value) -> Result<Value, String> {
        Self::check_token(token)?;
        let url = self.endpoint("/api/v1/statuses")?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::POST,
                url,
                headers: json_headers(token),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon status create")?;
        response.json("Mastodon status create")
    }

    pub async fn delete_status(&self, token: &str, status_id: &str) -> Result<Value, String> {
        Self::check_token(token)?;
        let id = super::limits::validate_resource_id(status_id, "status_id")
            .map_err(rest_client::invalid)?;
        let url = self.endpoint(&format!(
            "/api/v1/statuses/{}",
            urlencoding::encode(&id)
        ))?;
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::DELETE,
                url,
                headers: bearer_headers(token),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Mastodon status delete")?;
        if response.body.is_empty() {
            return Ok(json!({ "id": id, "deleted": true }));
        }
        response.json("Mastodon status delete")
    }
}
