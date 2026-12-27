//! Reddit post submission endpoint (`POST /api/submit`) (#4588).
//!
//! Parses Reddit's `json.errors` codes into explicit subreddit-rule, rate-limit
//! or permission errors and builds the canonical comments permalink when the
//! provider omits it. Provider bodies never reach callers.

use serde_json::Value;

use super::client::{first_text, RedditClient, RedditSubmitResult, DEFAULT_WWW_ORIGIN};
use super::connection::RedditCredentials;

fn map_submit_errors(errors: &[Vec<String>], subreddit: &str) -> Option<String> {
    let first = errors
        .iter()
        .filter_map(|entry| entry.first())
        .map(|code| code.trim().to_ascii_uppercase())
        .find(|code| !code.is_empty())?;
    if first.contains("RATELIMIT") || first.contains("RATE_LIMIT") || first.contains("TOO_MUCH") {
        return Some("rate_limited:0".to_string());
    }
    match first.as_str() {
        "SUBREDDIT_NOEXIST" | "SUBREDDIT_NOTEXIST" | "SUBREDDIT_NOT_FOUND" => Some(format!(
            "not_found: r/{subreddit} does not exist"
        )),
        "USER_NOT_ALLOWED" | "SUBREDDIT_NOTALLOWED" | "NOTALLOWED" => Some(format!(
            "subreddit_rule: reddit account is not allowed to post in r/{subreddit}"
        )),
        "NO_SELFS" | "NO_TEXT" => Some(format!(
            "subreddit_rule: r/{subreddit} does not allow text posts"
        )),
        "NO_LINKS" => Some(format!(
            "subreddit_rule: r/{subreddit} does not allow link posts"
        )),
        "NO_IMAGES" | "IMAGE_FAILED" | "IMAGE_UPLOAD_FAILED" => Some(format!(
            "subreddit_rule: r/{subreddit} does not allow image posts or rejected the image"
        )),
        "FORBIDDEN" | "PERMISSION_DENIED" => {
            Some("permission_denied: reddit denied permission for this submission".to_string())
        }
        _ => Some("invalid_request: reddit rejected the post".to_string()),
    }
}

impl RedditClient {
    pub async fn submit_post(
        &self,
        credentials: &RedditCredentials,
        subreddit: &str,
        title: &str,
        kind: &str,
        url: Option<&str>,
        text: Option<&str>,
        nsfw: bool,
        spoiler: bool,
        flair_id: Option<&str>,
        flair_text: Option<&str>,
    ) -> Result<RedditSubmitResult, String> {
        let mut form = vec![
            ("api_type".to_string(), "json".to_string()),
            ("sr".to_string(), subreddit.to_string()),
            ("title".to_string(), title.to_string()),
            ("kind".to_string(), kind.to_string()),
            ("nsfw".to_string(), nsfw.to_string()),
            ("spoiler".to_string(), spoiler.to_string()),
            ("send_replies".to_string(), "true".to_string()),
        ];
        if let Some(url) = url {
            form.push(("url".to_string(), url.to_string()));
        }
        if let Some(text) = text {
            form.push(("text".to_string(), text.to_string()));
        }
        if let Some(flair_id) = flair_id {
            form.push(("flair_id".to_string(), flair_id.to_string()));
        }
        if let Some(flair_text) = flair_text {
            form.push(("flair_text".to_string(), flair_text.to_string()));
        }
        let body = self
            .api_post_form("/api/submit", credentials, &form, "Reddit post submission")
            .await?;
        let errors = body
            .pointer("/json/errors")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_array())
                    .map(|entry| {
                        entry
                            .iter()
                            .filter_map(|part| part.as_str().map(str::to_string))
                            .collect::<Vec<String>>()
                    })
                    .collect::<Vec<Vec<String>>>()
            })
            .unwrap_or_default();
        if !errors.is_empty() {
            if let Some(error) = map_submit_errors(&errors, subreddit) {
                return Err(error);
            }
        }
        let data = body
            .pointer("/json/data")
            .ok_or_else(|| "invalid_response: reddit submit response is missing data".to_string())?;
        let id = first_text(data, &["id"])
            .ok_or_else(|| "invalid_response: reddit submit response is missing post id".to_string())?;
        let name = first_text(data, &["name"]).unwrap_or_else(|| format!("t3_{id}"));
        let permalink = first_text(data, &["permalink"])
            .map(|value| {
                if value.starts_with("https://") || value.starts_with("http://") {
                    value
                } else if value.starts_with('/') {
                    format!("{DEFAULT_WWW_ORIGIN}{value}")
                } else {
                    format!("{DEFAULT_WWW_ORIGIN}/r/{subreddit}/comments/{id}/")
                }
            })
            .unwrap_or_else(|| format!("{DEFAULT_WWW_ORIGIN}/r/{subreddit}/comments/{id}/"));
        let url = first_text(data, &["url"]).unwrap_or_else(|| permalink.clone());
        Ok(RedditSubmitResult {
            id,
            name,
            url,
            permalink,
        })
    }
}
