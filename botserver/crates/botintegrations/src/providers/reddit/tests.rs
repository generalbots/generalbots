//! Offline regression fixtures/tests for Reddit OAuth publishing (#4588).
//! Network I/O is replaced by `FakeTransport` and fixture JSON; no live
//! credentials or Reddit hosts are contacted.

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botchannels::reddit::{RedditRequest, RedditResponse, RedditTransport};
use chrono::{TimeZone, Utc};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use super::action::request_from_action_params;
use super::connection::{merge_rotation, normalize_request_secrets, RedditCredentials};
use super::limits::*;
use super::oauth::{
    authorize_url, exchange_code, expires_at, refresh_tokens, token_envelope, AUTHORIZE_URL,
    TOKEN_URL,
};
use super::RedditAdapter;
use crate::providers::ProviderAdapter;
use crate::publishing::{MediaKind, ProviderId, PublishRequest};

mod publish_tests;

struct FakeTransport {
    requests: Mutex<Vec<RedditRequest>>,
    responses: Mutex<VecDeque<Result<RedditResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<RedditResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Vec<RedditRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl RedditTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: RedditRequest,
    ) -> Pin<Box<dyn Future<Output = Result<RedditResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected reddit request".to_string()))
        })
    }
}

fn fixture(name: &str) -> Result<Value, Box<dyn Error>> {
    let raw = match name {
        "oauth_token.json" => include_str!("fixtures/oauth_token.json"),
        "subreddit_list.json" => include_str!("fixtures/subreddit_list.json"),
        "subreddit_about.json" => include_str!("fixtures/subreddit_about.json"),
        "subreddit_about_no_images.json" => include_str!("fixtures/subreddit_about_no_images.json"),
        "subreddit_about_self_only.json" => include_str!("fixtures/subreddit_about_self_only.json"),
        "asset.json" => include_str!("fixtures/asset.json"),
        "submit_self.json" => include_str!("fixtures/submit_self.json"),
        "submit_link.json" => include_str!("fixtures/submit_link.json"),
        "submit_image.json" => include_str!("fixtures/submit_image.json"),
        "submit_rule_error.json" => include_str!("fixtures/submit_rule_error.json"),
        "submit_rate_error.json" => include_str!("fixtures/submit_rate_error.json"),
        "me.json" => include_str!("fixtures/me.json"),
        other => return Err(format!("unknown fixture {other}").into()),
    };
    Ok(serde_json::from_str(raw)?)
}

fn json_response(value: Result<Value, Box<dyn Error>>) -> Result<RedditResponse, String> {
    let value = value.map_err(|error| error.to_string())?;
    Ok(RedditResponse {
        status: 200,
        body: value.to_string().into_bytes(),
        headers: Vec::new(),
    })
}

fn status_response(
    status: u16,
    body: Value,
    headers: Vec<(String, String)>,
) -> Result<RedditResponse, String> {
    Ok(RedditResponse {
        status,
        body: body.to_string().into_bytes(),
        headers,
    })
}

fn credentials() -> Result<RedditCredentials, String> {
    RedditCredentials::from_parts(
        "fixture-reddit-access-token",
        Some("fixture-reddit-refresh-token"),
        Some("generalbots-reddit-test/1.0 (+https://general-bots.org)"),
        Some("rust"),
    )
}

fn request(kind: MediaKind, key: &str) -> Result<PublishRequest, Box<dyn Error>> {
    let mut metadata = BTreeMap::new();
    metadata.insert("title".to_string(), format!("Fixture {}", kind.as_str()));
    let asset_bytes = if kind == MediaKind::Image {
        Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0])
    } else {
        None
    };
    let link = if kind == MediaKind::Link {
        Some("https://example.com/article".to_string())
    } else {
        None
    };
    Ok(PublishRequest {
        source_id: Uuid::from_u128(0x4588),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("reddit")?,
        media_kind: kind,
        asset_url: None,
        asset_bytes,
        caption: Some(format!("Fixture {}", kind.as_str())),
        link,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata,
        idempotency_key: key.to_string(),
    })
}

fn body_text(request: &RedditRequest) -> String {
    request
        .body
        .as_ref()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

fn header_value<'a>(headers: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

#[test]
fn capability_checks_reject_video_and_validate_limits() -> Result<(), Box<dyn Error>> {
    let capability = reddit_capability();
    assert_eq!(capability.provider_id.to_string(), "reddit");
    assert!(capability.supports_text && capability.supports_link && capability.supports_image);
    assert!(!capability.supports_video);
    assert_eq!(capability.max_caption_chars, MAX_TITLE_CHARS);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.auth_kind, "oauth2");
    assert!(capability.token_refresh && capability.requires_connection);
    assert!(capability.scopes.contains(&"submit".to_string()));
    assert!(capability.scopes.contains(&"mysubreddits".to_string()));
    assert!(capability.account_selection.contains(&"subreddit".to_string()));
    assert_eq!(
        capability.image_mime_types,
        vec!["image/png".to_string(), "image/jpeg".to_string(), "image/gif".to_string()]
    );
    assert!(ensure_media_supported(MediaKind::Text).is_ok());
    assert!(ensure_media_supported(MediaKind::Link).is_ok());
    assert!(ensure_media_supported(MediaKind::Image).is_ok());
    let video_error = ensure_media_supported(MediaKind::Video).err().unwrap_or_default();
    assert!(video_error.contains("not supported by the official Reddit API"));
    assert_eq!(normalize_subreddit_name("r/rust")?, "rust");
    assert_eq!(normalize_subreddit_name("/r/Alpha_Dev")?, "Alpha_Dev");
    assert!(normalize_subreddit_name("bad/sub").is_err());
    assert!(normalize_subreddit_name("no").is_err());
    assert!(validate_title(&"x".repeat(301)).is_err());
    assert!(validate_title("line\nbreak").is_err());
    assert!(validate_selftext(&"x".repeat(40_001)).is_err());
    assert!(validate_link("javascript:alert(1)").is_err());
    assert!(validate_link("https://example.com/a").is_ok());
    let mut metadata = BTreeMap::new();
    metadata.insert("mime_type".to_string(), "image/jpeg".to_string());
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    assert!(validate_image_type(&png, &metadata).is_err());
    metadata.insert("mime_type".to_string(), "image/png".to_string());
    assert_eq!(validate_image_type(&png, &metadata)?, "image/png");
    assert!(validate_image_size(MAX_IMAGE_BYTES + 1).is_err());
    assert!(validate_user_agent("bot").is_err());
    assert!(validate_user_agent(DEFAULT_USER_AGENT).is_ok());
    Ok(())
}

#[test]
fn connection_moves_secrets_to_vault_and_preserves_rotation() -> Result<(), Box<dyn Error>> {
    let mut secrets = Map::new();
    secrets.insert("access_token".to_string(), json!("fixture-access"));
    secrets.insert("refresh_token".to_string(), json!("fixture-refresh"));
    secrets.insert("client_secret".to_string(), json!("fixture-client-secret"));
    let mut configuration = Map::new();
    configuration.insert("subreddit".to_string(), json!("r/Rust"));
    configuration.insert("user_agent".to_string(), json!("generalbots-reddit-test/1.0 (+https://general-bots.org)"));
    normalize_request_secrets("reddit", &mut secrets, &mut configuration)
        .map_err(|error| error.to_string())?;
    assert_eq!(secrets.get("token"), Some(&json!("fixture-access")));
    assert_eq!(secrets.get("refresh_token"), Some(&json!("fixture-refresh")));
    assert_eq!(secrets.get("client_secret"), Some(&json!("fixture-client-secret")));
    assert!(!secrets.contains_key("access_token"));
    assert!(!configuration.contains_key("token"));
    assert_eq!(configuration.get("subreddit"), Some(&json!("Rust")));
    let stored_envelope = Value::Object(secrets.clone());
    let stored_config = Value::Object(configuration.clone());
    let parsed = RedditCredentials::from_stored(&stored_envelope, &stored_config)
        .map_err(|error| error.to_string())?;
    assert_eq!(parsed.access_token, "fixture-access");
    assert_eq!(parsed.refresh_token.as_deref(), Some("fixture-refresh"));
    assert_eq!(parsed.subreddit.as_deref(), Some("Rust"));
    assert_eq!(
        parsed.user_agent,
        "generalbots-reddit-test/1.0 (+https://general-bots.org)"
    );
    let leaked = RedditCredentials::from_stored(
        &json!({}),
        &json!({ "token": "must-not-be-in-configuration" }),
    );
    assert!(leaked.is_err());

    let mut rotated = json!({ "refresh_token": "new-refresh-token" });
    merge_rotation("reddit", &mut rotated, &stored_envelope).map_err(|error| error.to_string())?;
    assert_eq!(rotated.get("token"), Some(&json!("fixture-access")));
    assert_eq!(rotated.get("refresh_token"), Some(&json!("new-refresh-token")));
    Ok(())
}

#[test]
fn oauth_authorize_and_refresh_use_reddit_endpoints_and_user_agent() -> Result<(), Box<dyn Error>> {
    let url = authorize_url("client-4588", "https://bot.example/callback", "state-1", REDDIT_SCOPES);
    assert!(url.starts_with(AUTHORIZE_URL));
    assert!(url.contains("duration=permanent"));
    assert!(url.contains("scope=identity%20read%20submit%20mysubreddits"));
    let transport = FakeTransport::new(vec![
        json_response(fixture("oauth_token.json")),
        json_response(fixture("oauth_token.json")),
    ]);
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let exchanged = runtime.block_on(exchange_code(
        transport.clone(),
        "client-4588",
        "fixture-client-secret",
        "auth-code-1",
        "https://bot.example/callback",
    ))?;
    assert_eq!(exchanged.access_token, "fixture-reddit-access-token");
    assert_eq!(exchanged.refresh_token.as_deref(), Some("fixture-reddit-refresh-token"));
    let refreshed = runtime.block_on(refresh_tokens(
        transport.clone(),
        "client-4588",
        "fixture-client-secret",
        "fixture-reddit-refresh-token",
        None,
    ))?;
    assert_eq!(refreshed.scope, "identity read submit mysubreddits");
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.url, TOKEN_URL);
        let auth = header_value(&request.headers, "authorization").unwrap_or("");
        assert!(auth.starts_with("Basic "));
        let ua = header_value(&request.headers, "user-agent").unwrap_or("");
        assert!(ua.contains("generalbots"));
        let form = body_text(request);
        assert!(form.contains("grant_type="));
    }
    assert!(body_text(&requests[0]).contains("grant_type=authorization_code"));
    assert!(body_text(&requests[1]).contains("grant_type=refresh_token"));
    let envelope = token_envelope(&exchanged);
    assert_eq!(envelope["token"], json!("fixture-reddit-access-token"));
    let now = Utc.with_ymd_and_hms(2026, 12, 27, 12, 0, 0).single().ok_or("fixed time")?;
    let expiry = expires_at(&exchanged, now).ok_or("expiry")?;
    assert_eq!(expiry.timestamp() - now.timestamp(), 3600);
    Ok(())
}


#[test]
fn action_mapping_and_adapter_catalog_are_reddit_scoped() -> Result<(), Box<dyn Error>> {
    let text = request_from_action_params(&json!({
        "data": { "subreddit": "rust", "title": "Fixture", "kind": "self", "content": "body" }
    }))?;
    assert_eq!(text.media_kind, MediaKind::Text);
    assert_eq!(text.target_channel.as_deref(), Some("rust"));
    assert_eq!(text.metadata.get("body").map(String::as_str), Some("body"));
    assert_eq!(text.idempotency_key, "reddit-action");
    let image = request_from_action_params(&json!({
        "subreddit": "r/rust",
        "title": "Fixture image",
        "image_url": "https://assets.invalid/image.png"
    }))?;
    assert_eq!(image.media_kind, MediaKind::Image);
    assert_eq!(image.asset_url.as_deref(), Some("https://assets.invalid/image.png"));
    let video = request_from_action_params(&json!({
        "subreddit": "rust",
        "title": "Fixture video",
        "video_url": "https://assets.invalid/reel.mp4"
    }))?;
    assert_eq!(video.media_kind, MediaKind::Video);
    assert!(request_from_action_params(&json!({
        "subreddit": "rust",
        "title": "Bad",
        "kind": "poll"
    }))
    .is_err());

    let adapter = RedditAdapter;
    assert_eq!(adapter.provider(), "reddit");
    assert_eq!(
        adapter.implemented_actions(),
        &super::REDDIT_IMPLEMENTED_ACTIONS[..]
    );
    let catalog = adapter.safe_action_catalog();
    let names: Vec<&str> = catalog.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, vec!["reddit.posts.list", "reddit.posts.search", "reddit.posts.create"]);
    assert!(catalog[2].requires_approval);
    let rendered = serde_json::to_string(&catalog)?;
    assert!(!rendered.to_lowercase().contains("password"));
    assert!(!rendered.to_lowercase().contains("secret"));
    Ok(())
}
