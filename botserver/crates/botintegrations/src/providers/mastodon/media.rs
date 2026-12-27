//! Mastodon media upload, processing polls and asset fetch (#4587).

use std::time::Duration;

use botsecurity_core::validation::validate_url_ssrf_strict;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::client::{required_text, MastodonClient};
use super::transport::{MastodonRequest, MastodonResponse, JSON_RESPONSE_CAP, USER_AGENT};
use crate::providers::rest_client;

fn media_ready(body: &Value) -> bool {
    body.get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_some_and(|value| !value.is_empty())
}

fn multipart_boundary(
    bytes: &[u8],
    filename: &str,
    description: &str,
) -> Result<String, String> {
    for attempt in 0..8u32 {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher.update(filename.as_bytes());
        hasher.update(description.as_bytes());
        hasher.update(attempt.to_be_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let boundary = format!("----gbmastodon{hex}");
        let appears = bytes
            .windows(boundary.len())
            .any(|window| window == boundary.as_bytes())
            || filename.contains(&boundary)
            || description.contains(&boundary);
        if !appears {
            return Ok(boundary);
        }
    }
    Err(rest_client::invalid(
        "mastodon media upload could not be encoded".to_string(),
    ))
}

fn multipart_media_body(
    filename: &str,
    mime: &str,
    bytes: &[u8],
    description: &str,
) -> Result<(String, Vec<u8>), String> {
    let boundary = multipart_boundary(bytes, filename, description)?;
    let mut body = Vec::with_capacity(bytes.len().saturating_add(512));
    if !description.is_empty() {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"description\"\r\n\r\n{description}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Ok((boundary, body))
}

impl MastodonClient {
    async fn raw_media_status(
        &self,
        token: &str,
        media_id: &str,
    ) -> Result<MastodonResponse, String> {
        let id = super::limits::validate_resource_id(media_id, "media_id")
            .map_err(rest_client::invalid)?;
        let url = self.endpoint(&format!(
            "/api/v1/media/{}",
            urlencoding::encode(&id)
        ))?;
        self.send(MastodonRequest {
            method: reqwest::Method::GET,
            url,
            headers: super::client::bearer_headers(token),
            body: None,
            response_cap: JSON_RESPONSE_CAP,
        })
        .await
    }

    pub async fn get_media(
        &self,
        token: &str,
        media_id: &str,
    ) -> Result<(Value, u16), String> {
        Self::check_token(token)?;
        let response = self.raw_media_status(token, media_id).await?;
        if !(200..=206).contains(&response.status) {
            log::warn!("Mastodon media status failed with status {}", response.status);
            return Err(format!(
                "provider_request_failed: Mastodon media status returned status {}",
                response.status
            ));
        }
        let status = response.status;
        Ok((response.json("Mastodon media status")?, status))
    }

    /// Uploads one media attachment and polls `/api/v1/media/:id` while the
    /// instance reports asynchronous processing, returning the media id.
    pub async fn upload_media(
        &self,
        token: &str,
        bytes: &[u8],
        mime: &str,
        filename: &str,
        description: &str,
    ) -> Result<String, String> {
        Self::check_token(token)?;
        if bytes.is_empty() {
            return Err(rest_client::invalid(
                "mastodon media asset is empty".to_string(),
            ));
        }
        let (boundary, body) = multipart_media_body(filename, mime, bytes, description)?;
        let url = self.endpoint("/api/v2/media")?;
        let headers = vec![
            ("authorization", format!("Bearer {token}")),
            ("accept", "application/json".to_string()),
            ("content-type", format!("multipart/form-data; boundary={boundary}")),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let response = self
            .send(MastodonRequest {
                method: reqwest::Method::POST,
                url,
                headers,
                body: Some(body),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        if !(200..300).contains(&response.status) {
            log::warn!("Mastodon media upload failed with status {}", response.status);
            return Err(format!(
                "provider_request_failed: Mastodon media upload returned status {}",
                response.status
            ));
        }
        let body = response.json("Mastodon media upload")?;
        let id = required_text(&body, "id", "invalid_response: missing media id")?;
        if response.status == 202 || !media_ready(&body) {
            self.poll_media(token, &id).await?;
        }
        Ok(id)
    }

    async fn poll_media(&self, token: &str, media_id: &str) -> Result<(), String> {
        let mut polls = 0u32;
        loop {
            if polls >= self.poll_max_attempts {
                return Err(format!(
                    "media_processing_pending: Mastodon media {media_id} was not processed after {polls} status polls; retry later"
                ));
            }
            if self.poll_interval_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.poll_interval_ms)).await;
            }
            let response = self.raw_media_status(token, media_id).await?;
            match response.status {
                200..=206 => {
                    let body = response.json("Mastodon media status")?;
                    if media_ready(&body) {
                        return Ok(());
                    }
                }
                401 | 403 => {
                    log::warn!("Mastodon media status rejected with status {}", response.status);
                    return Err(format!(
                        "provider_request_failed: Mastodon media status returned status {}",
                        response.status
                    ));
                }
                404 => {
                    return Err(
                        "provider_request_failed: Mastodon media attachment was not found"
                            .to_string(),
                    );
                }
                415 | 422 => {
                    return Err(
                        "media_processing_failed: Mastodon rejected the uploaded media".to_string(),
                    );
                }
                other => {
                    log::warn!("Mastodon media status failed with status {other}");
                    return Err(format!(
                        "provider_request_failed: Mastodon media status returned status {other}"
                    ));
                }
            }
            polls = polls.saturating_add(1);
        }
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        let parsed = validate_url_ssrf_strict(url).map_err(|error| {
            log::warn!("refusing Mastodon asset URL: {}", error.detail());
            rest_client::invalid("mastodon asset URL is not permitted".to_string())
        })?;
        if parsed.scheme() != "https" {
            return Err(rest_client::invalid(
                "mastodon asset URL must use https".to_string(),
            ));
        }
        let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
        let response = self
            .send(MastodonRequest {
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
        response.require_success("Mastodon asset download")?;
        Ok(response.body)
    }
}
