//! Threads Graph API request client (#4579).
//!
//! Extracted from the legacy `ThreadsProvider` so both the channel adapter
//! and the shared #4577 publishing contract reuse the same container create,
//! status poll and publish flow against `graph.threads.net`. Network I/O goes
//! through [`ThreadsTransport`] so offline fixtures can drive every call
//! deterministically. Access tokens are sent only to the fixed Threads hosts
//! and never appear in logs or error sentinels.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::transport::{
    ThreadsRequest, ThreadsResponse, ThreadsTransport, API_BASE, GRAPH_BASE, REFRESH_URL,
    WEB_BASE,
};
use super::types::{
    ThreadsContainerInput, ThreadsContainerStatus, ThreadsPost, ThreadsPublishInput, ThreadsUser,
};

const RESPONSE_CAP: usize = 512 * 1024;
const DEFAULT_POLL_INTERVAL_MS: u64 = 2_000;
const DEFAULT_POLL_MAX_ATTEMPTS: u32 = 30;

#[derive(Clone)]
pub struct ThreadsClient {
    transport: Arc<dyn ThreadsTransport>,
    poll_interval_ms: u64,
    poll_max_attempts: u32,
}

fn required_text(value: &Value, key: &str, missing: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| missing.to_string())
}

fn sanitize_detail(raw: &str, access_token: &str) -> String {
    let scrubbed = if access_token.is_empty() {
        raw.to_string()
    } else {
        raw.replace(access_token, "[redacted]")
    };
    let cleaned: String = scrubbed
        .chars()
        .filter(|ch| !ch.is_control())
        .take(160)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Threads media processing failed".to_string()
    } else {
        trimmed.to_string()
    }
}

fn require_success(response: &ThreadsResponse, what: &str) -> Result<(), String> {
    if (200..300).contains(&response.status) {
        return Ok(());
    }
    log::warn!("Threads {what} failed with status {}", response.status);
    Err(match response.status {
        401 | 403 => format!("authentication_failed: Threads {what} was rejected"),
        429 => "provider_rate_limited: Threads rate limited; retry later".to_string(),
        _ => format!(
            "provider_request_failed: Threads {what} returned status {}",
            response.status
        ),
    })
}

impl ThreadsClient {
    pub fn new(transport: Arc<dyn ThreadsTransport>) -> Self {
        Self {
            transport,
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            poll_max_attempts: DEFAULT_POLL_MAX_ATTEMPTS,
        }
    }

    pub fn with_poll_policy(mut self, max_attempts: u32, interval_ms: u64) -> Self {
        self.poll_max_attempts = max_attempts;
        self.poll_interval_ms = interval_ms;
        self
    }

    async fn request_json(
        &self,
        request: ThreadsRequest,
        what: &str,
    ) -> Result<Value, String> {
        let response = self.transport.send(request).await?;
        require_success(&response, what)?;
        response.json(what)
    }

    pub async fn get_user_profile(&self, access_token: &str) -> Result<ThreadsUser, String> {
        let query = vec![
            (
                "fields".to_string(),
                "id,username,threads_profile_picture_url".to_string(),
            ),
            ("access_token".to_string(), access_token.to_string()),
        ];
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::GET,
                    url: format!("{API_BASE}/me"),
                    form: Vec::new(),
                    query,
                    response_cap: RESPONSE_CAP,
                },
                "profile",
            )
            .await?;
        let id = required_text(&body, "id", "invalid_response: Threads profile has no id")?;
        let username = required_text(
            &body,
            "username",
            "invalid_response: Threads profile has no username",
        )?;
        let profile_picture_url = body
            .get("threads_profile_picture_url")
            .or_else(|| body.get("profile_picture_url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        Ok(ThreadsUser {
            id,
            username,
            profile_picture_url,
        })
    }

    pub async fn create_container(
        &self,
        input: ThreadsContainerInput<'_>,
    ) -> Result<String, String> {
        let mut form: Vec<(String, String)> = vec![
            ("media_type".to_string(), input.media_type.to_string()),
            ("access_token".to_string(), input.access_token.to_string()),
        ];
        if let Some(text) = input.text.map(str::trim).filter(|value| !value.is_empty()) {
            form.push(("text".to_string(), text.to_string()));
        }
        if let Some(url) = input.image_url.map(str::trim).filter(|value| !value.is_empty()) {
            form.push(("image_url".to_string(), url.to_string()));
        }
        if let Some(url) = input.video_url.map(str::trim).filter(|value| !value.is_empty()) {
            form.push(("video_url".to_string(), url.to_string()));
        }
        if let Some(alt) = input.alt_text.map(str::trim).filter(|value| !value.is_empty()) {
            form.push(("alt_text".to_string(), alt.to_string()));
        }
        let url = format!(
            "{API_BASE}/{}/threads",
            urlencoding::encode(input.user_id)
        );
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::POST,
                    url,
                    form,
                    query: Vec::new(),
                    response_cap: RESPONSE_CAP,
                },
                "container create",
            )
            .await?;
        required_text(
            &body,
            "id",
            "invalid_response: Threads container has no id",
        )
    }

    pub async fn get_container_status(
        &self,
        access_token: &str,
        container_id: &str,
    ) -> Result<ThreadsContainerStatus, String> {
        let query = vec![
            ("fields".to_string(), "status,error_message".to_string()),
            ("access_token".to_string(), access_token.to_string()),
        ];
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::GET,
                    url: format!("{API_BASE}/{}", urlencoding::encode(container_id)),
                    form: Vec::new(),
                    query,
                    response_cap: RESPONSE_CAP,
                },
                "container status",
            )
            .await?;
        let status = required_text(
            &body,
            "status",
            "invalid_response: Threads container status is missing",
        )?;
        let id = body
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| container_id.to_string());
        Ok(ThreadsContainerStatus {
            id,
            status: status.to_ascii_uppercase(),
            error_message: body
                .get("error_message")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    pub async fn wait_for_container_ready(
        &self,
        access_token: &str,
        container_id: &str,
    ) -> Result<ThreadsContainerStatus, String> {
        let attempts = self.poll_max_attempts.max(1);
        for attempt in 0..attempts {
            if attempt > 0 && self.poll_interval_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.poll_interval_ms)).await;
            }
            let status = self.get_container_status(access_token, container_id).await?;
            match status.status.as_str() {
                "FINISHED" | "PUBLISHED" => return Ok(status),
                "ERROR" => {
                    let raw = status
                        .error_message
                        .as_deref()
                        .unwrap_or("media processing failed");
                    log::warn!("Threads container {container_id} failed: {raw}");
                    let detail = sanitize_detail(raw, access_token);
                    return Err(format!("container_error: {detail}"));
                }
                "EXPIRED" => {
                    return Err(
                        "container_expired: Threads media container expired before publishing"
                            .to_string(),
                    )
                }
                "IN_PROGRESS" | "PUBLISHING" | "QUEUED" | "STARTED" => {}
                other => {
                    log::warn!("Threads container {container_id} returned unknown status {other}");
                    return Err(
                        "container_unknown_status: Threads container returned an unknown status"
                            .to_string(),
                    );
                }
            }
        }
        Err(format!(
            "container_timeout: Threads media did not finish after {attempts} status polls; retry later"
        ))
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        let parsed = botsecurity_core::validation::validate_url_ssrf_strict(url).map_err(|error| {
            log::warn!("Refusing Threads asset URL: {}", error.detail());
            "invalid_asset_url: Threads asset URL is not permitted".to_string()
        })?;
        let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
        let response = self
            .transport
            .send(ThreadsRequest {
                method: reqwest::Method::GET,
                url: parsed.to_string(),
                form: Vec::new(),
                query: Vec::new(),
                response_cap: cap,
            })
            .await
            .map_err(|error| {
                if error.starts_with("response_too_large") {
                    "asset_too_large: Threads asset exceeds the byte limit".to_string()
                } else {
                    error
                }
            })?;
        if !(200..300).contains(&response.status) {
            log::warn!("Threads asset download failed with status {}", response.status);
            return Err(format!(
                "provider_request_failed: Threads asset download returned status {}",
                response.status
            ));
        }
        if response.body.len() as u64 > max_bytes {
            return Err("asset_too_large: Threads asset exceeds the byte limit".to_string());
        }
        Ok(response.body)
    }

    pub async fn publish_container(
        &self,
        access_token: &str,
        user_id: &str,
        container_id: &str,
    ) -> Result<String, String> {
        let form = vec![
            ("creation_id".to_string(), container_id.to_string()),
            ("access_token".to_string(), access_token.to_string()),
        ];
        let url = format!(
            "{API_BASE}/{}/threads_publish",
            urlencoding::encode(user_id)
        );
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::POST,
                    url,
                    form,
                    query: Vec::new(),
                    response_cap: RESPONSE_CAP,
                },
                "publish",
            )
            .await?;
        required_text(&body, "id", "invalid_response: Threads post has no id")
    }

    pub fn permalink_for(username: &str, post_id: &str) -> String {
        let handle = username.trim().trim_start_matches('@');
        if handle.is_empty() {
            format!("{WEB_BASE}/post/{post_id}")
        } else {
            format!("{WEB_BASE}/@{handle}/post/{post_id}")
        }
    }

    /// Shared create -> poll async media -> publish flow used by both the
    /// channel adapter and the Integrations publishing adapter.
    pub async fn publish_flow(&self, input: ThreadsPublishInput<'_>) -> Result<ThreadsPost, String> {
        let container_id = self
            .create_container(ThreadsContainerInput {
                access_token: input.access_token,
                user_id: input.user_id,
                media_type: input.media_type,
                text: input.text,
                image_url: input.image_url,
                video_url: input.video_url,
                alt_text: input.alt_text,
            })
            .await?;
        let upper = input.media_type.to_ascii_uppercase();
        if matches!(upper.as_str(), "IMAGE" | "VIDEO") {
            self.wait_for_container_ready(input.access_token, &container_id)
                .await?;
        }
        let post_id = self
            .publish_container(input.access_token, input.user_id, &container_id)
            .await?;
        let permalink = Self::permalink_for(input.username, &post_id);
        Ok(ThreadsPost { post_id, permalink })
    }

    pub async fn exchange_long_lived_token(
        &self,
        client_secret: &str,
        short_lived: &str,
    ) -> Result<(String, Option<i64>), String> {
        let query = vec![
            ("grant_type".to_string(), "th_exchange_token".to_string()),
            ("client_secret".to_string(), client_secret.to_string()),
            ("access_token".to_string(), short_lived.to_string()),
        ];
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::GET,
                    url: format!("{GRAPH_BASE}/access_token"),
                    form: Vec::new(),
                    query,
                    response_cap: RESPONSE_CAP,
                },
                "long-lived token exchange",
            )
            .await?;
        let token = required_text(
            &body,
            "access_token",
            "invalid_response: Threads token exchange returned no access_token",
        )?;
        let expires_in = body.get("expires_in").and_then(Value::as_i64);
        Ok((token, expires_in))
    }

    pub async fn refresh_access_token(
        &self,
        access_token: &str,
    ) -> Result<(String, Option<i64>), String> {
        let query = vec![
            ("grant_type".to_string(), "th_refresh_token".to_string()),
            ("access_token".to_string(), access_token.to_string()),
        ];
        let body = self
            .request_json(
                ThreadsRequest {
                    method: reqwest::Method::GET,
                    url: REFRESH_URL.to_string(),
                    form: Vec::new(),
                    query,
                    response_cap: RESPONSE_CAP,
                },
                "token refresh",
            )
            .await?;
        let token = required_text(
            &body,
            "access_token",
            "invalid_response: Threads token refresh returned no access_token",
        )?;
        let expires_in = body.get("expires_in").and_then(Value::as_i64);
        Ok((token, expires_in))
    }
}
