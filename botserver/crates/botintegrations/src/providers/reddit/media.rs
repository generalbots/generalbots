//! Reddit media asset and image upload endpoints (#4588).
//!
//! Images lease an asset with `/api/media/asset.json`, upload to the returned
//! Reddit S3 action target with the form fields Reddit supplied, and then
//! submit `kind=image` with the returned public image URL. The upload target
//! host is pinned to Reddit-owned S3/redditmedia hosts.

use botchannels::reddit::{RedditRequest, RedditUploadFile, MEDIA_RESPONSE_CAP};
use serde_json::Value;

use super::client::{first_text, RedditClient, RedditMediaAsset, DEFAULT_WWW_ORIGIN};
use super::connection::RedditCredentials;
use super::limits::resolve_user_agent;

fn allowed_upload_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "reddit-uploaded-media.s3-accelerate.amazonaws.com"
        || lower == "reddit-uploaded-media.s3.amazonaws.com"
        || lower.ends_with(".redditmedia.com")
}

fn media_public_url(body: &Value) -> Option<String> {
    let candidate = first_text(body, &["url", "asset_url"])
        .or_else(|| {
            body.pointer("/args/filepath")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            first_text(body, &["asset_id"]).map(|id| format!("https://i.redd.it/{id}"))
        })
        .or_else(|| {
            body.pointer("/args/fields/key")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|key| format!("https://i.redd.it/{key}"))
        })?;
    if candidate.starts_with("https://") {
        Some(candidate)
    } else if candidate.starts_with('/') {
        Some(format!("{DEFAULT_WWW_ORIGIN}{candidate}"))
    } else {
        Some(format!("https://i.redd.it/{candidate}"))
    }
}

impl RedditClient {
    pub async fn fetch_asset(
        &self,
        url: &str,
        user_agent: Option<&str>,
        max_bytes: u64,
    ) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("invalid_request: asset URL must be absolute http(s)".to_string());
        }
        let user_agent = resolve_user_agent(user_agent)
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
        let response = self
            .send(
                reqwest::Method::GET,
                url.to_string(),
                vec![
                    ("accept", "*/*".to_string()),
                    ("user-agent", user_agent),
                ],
                None,
                cap,
            )
            .await?;
        if (200..300).contains(&response.status) && response.body.len() as u64 > max_bytes {
            return Err(format!("asset_too_large:{max_bytes}"));
        }
        if let Some(error) = super::client::status_error(&response, "Reddit asset download") {
            return Err(error);
        }
        Ok(response.body)
    }

    pub async fn create_media_asset(
        &self,
        credentials: &RedditCredentials,
        filename: &str,
        filesize: usize,
    ) -> Result<RedditMediaAsset, String> {
        let body = self
            .api_post_form(
                "/api/media/asset.json",
                credentials,
                &[
                    ("filename".to_string(), filename.to_string()),
                    ("filesize".to_string(), filesize.to_string()),
                ],
                "Reddit media asset",
            )
            .await?;
        let action = body
            .pointer("/args/action")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "invalid_response: reddit media asset is missing args.action".to_string())?;
        let action_url = if let Some(rest) = action.strip_prefix("//") {
            format!("https://{rest}")
        } else if action.starts_with("https://") {
            action.to_string()
        } else {
            return Err("invalid_response: reddit returned an unsafe upload target".to_string());
        };
        let parsed = reqwest::Url::parse(&action_url)
            .map_err(|_| "invalid_response: reddit returned an invalid upload target".to_string())?;
        if parsed.scheme() != "https"
            || parsed.host_str().map(|host| allowed_upload_host(host)) != Some(true)
        {
            return Err("invalid_response: reddit returned an unsafe upload target".to_string());
        }
        let mut fields = Vec::new();
        if let Some(object) = body.pointer("/args/fields").and_then(Value::as_object) {
            for (key, value) in object {
                if let Some(text) = value.as_str() {
                    fields.push((key.clone(), text.to_string()));
                }
            }
        }
        Ok(RedditMediaAsset {
            action_url,
            fields,
            public_url: media_public_url(&body),
        })
    }

    pub async fn upload_media_asset(
        &self,
        credentials: &RedditCredentials,
        asset: &RedditMediaAsset,
        bytes: &[u8],
        mime: &str,
        filename: &str,
    ) -> Result<(), String> {
        let user_agent = resolve_user_agent(Some(&credentials.user_agent))
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let response = self
            .transport
            .send(RedditRequest {
                method: reqwest::Method::POST,
                url: asset.action_url.clone(),
                headers: vec![
                    ("accept", "*/*".to_string()),
                    ("user-agent", user_agent),
                ],
                body: None,
                multipart_fields: asset.fields.clone(),
                multipart_file: Some(RedditUploadFile {
                    field: "file".to_string(),
                    filename: filename.to_string(),
                    content_type: mime.to_string(),
                    bytes: bytes.to_vec(),
                }),
                response_cap: MEDIA_RESPONSE_CAP,
            })
            .await
            .map_err(|_| "provider_request_failed: reddit image upload failed".to_string())?;
        if let Some(error) = super::client::status_error(&response, "Reddit image upload") {
            return Err(error);
        }
        Ok(())
    }
}
