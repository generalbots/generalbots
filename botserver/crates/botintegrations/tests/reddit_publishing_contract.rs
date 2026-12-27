//! External contract test pinning the public Reddit destination surface
//! (#4588) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, validate_request, MediaKind, ProviderId, PublishAdapter,
    PublishError, PublishRequest, RedditCredentials, RedditPublishAdapter, RedditRequest,
    RedditResponse, RedditTransport,
};
use serde_json::{json, Value};
use uuid::Uuid;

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

fn response(value: Value) -> Result<RedditResponse, String> {
    Ok(RedditResponse {
        status: 200,
        body: value.to_string().into_bytes(),
        headers: Vec::new(),
    })
}

fn request(kind: MediaKind, key: &str) -> Result<PublishRequest, PublishError> {
    let mut metadata = BTreeMap::new();
    metadata.insert("title".to_string(), "Fixture Reddit post".to_string());
    Ok(PublishRequest {
        source_id: Uuid::from_u128(0x4588),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("reddit")?,
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Fixture Reddit post".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata,
        idempotency_key: key.to_string(),
    })
}

#[test]
fn reddit_adapter_is_public_for_destination_authors() -> Result<(), Box<dyn std::error::Error>> {
    let capability = built_in_publishing_matrix()
        .capability("reddit")
        .cloned()
        .ok_or("reddit capability")?;
    assert!(capability.supports_text && capability.supports_link && capability.supports_image);
    assert!(!capability.supports_video);
    assert_eq!(capability.max_caption_chars, 300);
    assert_eq!(capability.max_image_bytes, 20 * 1024 * 1024);
    assert_eq!(capability.auth_kind, "oauth2");
    assert!(capability.token_refresh && capability.requires_connection);
    assert!(capability.account_selection.contains(&"subreddit".to_string()));

    let mut video = request(MediaKind::Video, "contract-video")?;
    video.asset_url = Some("https://assets.invalid/reel.mp4".to_string());
    assert!(matches!(
        validate_request(&built_in_publishing_matrix(), &video),
        Err(PublishError::UnsupportedMedia { .. })
    ));

    let transport = FakeTransport::new(vec![
        response(json!({
            "kind": "t5",
            "data": {
                "name": "t5_rust",
                "display_name": "rust",
                "title": "The Rust Programming Language",
                "subreddit_type": "public",
                "submission_type": "any",
                "allow_images": true,
                "user_is_banned": false
            }
        })),
        response(json!({
            "json": {
                "errors": [],
                "data": {
                    "id": "abc123",
                    "name": "t3_abc123",
                    "url": "https://www.reddit.com/r/rust/comments/abc123/fixture/",
                    "permalink": "/r/rust/comments/abc123/fixture/"
                }
            }
        })),
    ]);
    let credentials = RedditCredentials::from_parts(
        "fixture-reddit-access-token",
        Some("fixture-reddit-refresh-token"),
        Some("generalbots-reddit-contract/1.0 (+https://general-bots.org)"),
        Some("rust"),
    )
    .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
    let adapter = RedditPublishAdapter::new(transport.clone(), credentials);
    assert_eq!(adapter.provider(), "reddit");
    let publish_request = request(MediaKind::Text, "contract-reddit")?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let outcome = runtime.block_on(adapter.publish(&publish_request))?;
    assert_eq!(outcome.remote_id, "abc123");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.reddit.com/r/rust/comments/abc123/fixture/")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    let ua = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "user-agent")
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    assert!(ua.contains("generalbots-reddit-contract"));
    let auth = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "authorization")
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    assert_eq!(auth, "Bearer fixture-reddit-access-token");
    Ok(())
}
