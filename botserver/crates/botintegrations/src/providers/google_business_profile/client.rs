//! Google Business Profile REST client for account/location discovery and
//! local posts (#4583).
//!
//! Network I/O goes through [`GbpTransport`] so offline tests can drive the
//! full discovery and local-post flow with a deterministic fake transport.
//! Response bodies are size-capped and provider bodies never reach callers.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};

use super::limits::{ACCOUNTS_ORIGIN, LOCATIONS_ORIGIN, POSTS_ORIGIN};

pub const JSON_RESPONSE_CAP: usize = 512 * 1024;
pub(super) const USER_AGENT: &str = "generalbots-botintegrations";
const MAX_PAGES: usize = 10;

#[derive(Clone)]
pub struct GbpHttpRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub response_cap: usize,
}

#[derive(Clone)]
pub struct GbpHttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl GbpHttpResponse {
    pub fn require_success(&self, what: &str) -> Result<(), String> {
        if (200..300).contains(&self.status) {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&self.body).to_ascii_lowercase();
        log::warn!("{what} failed with status {}", self.status);
        Err(map_status_error(self.status, &detail))
    }

    pub fn json(&self, what: &str) -> Result<Value, String> {
        if self.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&self.body).map_err(|error| {
            log::warn!("{what} returned malformed JSON: {error}");
            "invalid_response: provider returned malformed JSON".to_string()
        })
    }
}

fn map_status_error(status: u16, lower_body: &str) -> String {
    match status {
        400 => "invalid_request: google_business_profile rejected the request".to_string(),
        401 => {
            "authentication_failed: google_business_profile credentials were rejected".to_string()
        }
        403 => {
            if lower_body.contains("quota") || lower_body.contains("rate limit") || lower_body.contains("ratelimit") {
                "quota_exceeded: google_business_profile quota exceeded; retry later".to_string()
            } else {
                "permission_denied: google_business_profile permission denied for the selected location"
                    .to_string()
            }
        }
        404 => "not_found: google_business_profile location or local post was not found".to_string(),
        409 => "invalid_request: google_business_profile detected a conflicting request".to_string(),
        429 => "quota_exceeded: google_business_profile quota exceeded; retry later".to_string(),
        500..=599 => "provider_request_failed: google_business_profile provider is unavailable".to_string(),
        _ => "provider_request_failed: google_business_profile provider request failed".to_string(),
    }
}

/// Narrow transport contract used by the client and offline tests.
pub trait GbpTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: GbpHttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<GbpHttpResponse, String>> + Send + 'a>>;
}

/// Production transport backed by the shared HTTPS REST executor.
#[derive(Debug, Default)]
pub struct RestGbpTransport;

impl GbpTransport for RestGbpTransport {
    fn send<'a>(
        &'a self,
        request: GbpHttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<GbpHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let response = crate::providers::rest_client::send(
                crate::providers::rest_client::RestRequest {
                    method: request.method,
                    url: request.url,
                    headers: request.headers,
                    body: request.body,
                    response_cap: request.response_cap,
                },
            )
            .await?;
            Ok(GbpHttpResponse {
                status: response.status,
                body: response.body.to_vec(),
            })
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbpAccount {
    pub account_id: String,
    pub account_name: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbpLocation {
    pub account_id: String,
    pub location_id: String,
    pub title: String,
    pub address: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbpLocalPost {
    pub post_id: String,
    pub name: String,
    pub state: Option<String>,
    pub search_url: Option<String>,
}

#[derive(Clone)]
pub struct GoogleBusinessProfileClient {
    transport: Arc<dyn GbpTransport>,
    accounts_origin: String,
    locations_origin: String,
    posts_origin: String,
}

fn bearer_headers(token: &str, json_body: bool) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("authorization", format!("Bearer {token}")),
        ("accept", "application/json".to_string()),
        ("user-agent", USER_AGENT.to_string()),
    ];
    if json_body {
        headers.push(("content-type", "application/json".to_string()));
    }
    headers
}

fn trimmed_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn last_segment(raw: &str) -> Option<String> {
    raw.rsplit('/')
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse_account(value: &Value) -> Option<GbpAccount> {
    let name = trimmed_text(value.get("name"))?;
    let account_id = last_segment(&name)?;
    let display_name = trimmed_text(value.get("accountName"))
        .or_else(|| trimmed_text(value.get("displayName")))
        .unwrap_or_else(|| account_id.clone());
    Some(GbpAccount {
        account_id,
        account_name: name,
        display_name,
    })
}

fn format_address(value: Option<&Value>) -> Option<String> {
    let address = value?;
    let mut parts = Vec::new();
    if let Some(lines) = address.get("addressLines").and_then(Value::as_array) {
        for line in lines {
            if let Some(text) = trimmed_text(Some(line)) {
                parts.push(text);
            }
        }
    }
    for key in ["locality", "administrativeArea", "postalCode", "regionCode"] {
        if let Some(text) = trimmed_text(address.get(key)) {
            parts.push(text);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn parse_location(account_id: &str, value: &Value) -> Option<GbpLocation> {
    let name = trimmed_text(value.get("name"))?;
    let location_id = last_segment(&name)?;
    let parsed_account = name
        .split('/')
        .collect::<Vec<_>>()
        .windows(2)
        .find(|pair| pair.first().copied() == Some("accounts"))
        .and_then(|pair| pair.get(1))
        .map(|value| (*value).to_string())
        .unwrap_or_else(|| account_id.to_string());
    let title = trimmed_text(value.get("title")).unwrap_or_else(|| location_id.clone());
    Some(GbpLocation {
        account_id: parsed_account,
        location_id,
        title,
        address: format_address(value.get("storefrontAddress")),
    })
}

fn parse_local_post(value: &Value) -> Option<GbpLocalPost> {
    let name = trimmed_text(value.get("name"))?;
    let post_id = last_segment(&name)?;
    Some(GbpLocalPost {
        post_id,
        name,
        state: trimmed_text(value.get("state")),
        search_url: trimmed_text(value.get("searchUrl")),
    })
}

impl GoogleBusinessProfileClient {
    pub fn new(transport: Arc<dyn GbpTransport>) -> Self {
        Self {
            transport,
            accounts_origin: ACCOUNTS_ORIGIN.to_string(),
            locations_origin: LOCATIONS_ORIGIN.to_string(),
            posts_origin: POSTS_ORIGIN.to_string(),
        }
    }

    pub fn with_origins(mut self, accounts: &str, locations: &str, posts: &str) -> Self {
        self.accounts_origin = accounts.trim_end_matches('/').to_string();
        self.locations_origin = locations.trim_end_matches('/').to_string();
        self.posts_origin = posts.trim_end_matches('/').to_string();
        self
    }

    async fn get_json(&self, url: String, token: &str, what: &str) -> Result<Value, String> {
        let response = self
            .transport
            .send(GbpHttpRequest {
                method: reqwest::Method::GET,
                url,
                headers: bearer_headers(token, false),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success(what)?;
        response.json(what)
    }

    pub async fn list_accounts(&self, token: &str) -> Result<Vec<GbpAccount>, String> {
        let mut accounts = Vec::new();
        let mut page_token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = format!("{}/v1/accounts?pageSize=20", self.accounts_origin);
            if let Some(page) = page_token.as_deref() {
                crate::providers::rest_client::push_query_pair(
                    &mut url,
                    "pageToken",
                    page,
                );
            }
            let body = self
                .get_json(url, token, "Google Business Profile account discovery")
                .await?;
            if let Some(items) = body.get("accounts").and_then(Value::as_array) {
                accounts.extend(items.iter().filter_map(parse_account));
            }
            page_token = trimmed_text(body.get("nextPageToken"));
            if page_token.is_none() {
                break;
            }
        }
        Ok(accounts)
    }

    pub async fn list_locations(
        &self,
        token: &str,
        account_id: &str,
    ) -> Result<Vec<GbpLocation>, String> {
        let mut locations = Vec::new();
        let mut page_token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = format!(
                "{}/v1/accounts/{}/locations?readMask=name,title,storefrontAddress&pageSize=100",
                self.locations_origin,
                urlencoding::encode(account_id)
            );
            if let Some(page) = page_token.as_deref() {
                crate::providers::rest_client::push_query_pair(
                    &mut url,
                    "pageToken",
                    page,
                );
            }
            let body = self
                .get_json(url, token, "Google Business Profile location discovery")
                .await?;
            if let Some(items) = body.get("locations").and_then(Value::as_array) {
                locations.extend(
                    items
                        .iter()
                        .filter_map(|item| parse_location(account_id, item)),
                );
            }
            page_token = trimmed_text(body.get("nextPageToken"));
            if page_token.is_none() {
                break;
            }
        }
        Ok(locations)
    }

    fn local_posts_url(&self, account_id: &str, location_id: &str) -> String {
        format!(
            "{}/v4/accounts/{}/locations/{}/localPosts",
            self.posts_origin,
            urlencoding::encode(account_id),
            urlencoding::encode(location_id)
        )
    }

    pub async fn list_local_posts(
        &self,
        token: &str,
        account_id: &str,
        location_id: &str,
    ) -> Result<Vec<GbpLocalPost>, String> {
        let url = format!("{}?pageSize=100", self.local_posts_url(account_id, location_id));
        let body = self
            .get_json(url, token, "Google Business Profile local post list")
            .await?;
        Ok(body
            .get("localPosts")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(parse_local_post).collect())
            .unwrap_or_default())
    }

    pub async fn create_local_post(
        &self,
        token: &str,
        account_id: &str,
        location_id: &str,
        payload: &Value,
    ) -> Result<GbpLocalPost, String> {
        let response = self
            .transport
            .send(GbpHttpRequest {
                method: reqwest::Method::POST,
                url: self.local_posts_url(account_id, location_id),
                headers: bearer_headers(token, true),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Google Business Profile local post create")?;
        let body = response.json("Google Business Profile local post create")?;
        parse_local_post(&body).ok_or_else(|| {
            "invalid_response: google_business_profile create returned no local post".to_string()
        })
    }

    pub async fn delete_local_post(
        &self,
        token: &str,
        account_id: &str,
        location_id: &str,
        post_id: &str,
    ) -> Result<(), String> {
        let url = format!(
            "{}/{}",
            self.local_posts_url(account_id, location_id),
            urlencoding::encode(post_id)
        );
        let response = self
            .transport
            .send(GbpHttpRequest {
                method: reqwest::Method::DELETE,
                url,
                headers: bearer_headers(token, false),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Google Business Profile local post delete")
    }
}

/// Helper used by tests and diagnostics; keeps payload shape in one place.
pub fn local_post_json(summary: &str) -> Value {
    json!({
        "topicType": "STANDARD",
        "summary": summary,
    })
}
