//! External contract test pinning the public Google Business Profile
//! destination surface (#4583) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    build_local_post_payload, built_in_publishing_matrix, validate_request,
    GbpHttpRequest, GbpHttpResponse, GbpTransport, GoogleBusinessProfileClient,
    GoogleBusinessProfileCredentials, GoogleBusinessProfilePublishAdapter, MediaKind,
    ProviderId, PublishAdapter, PublishError, PublishRequest,
};
use serde_json::{json, Value};
use uuid::Uuid;

const FIXTURE: &str =
    include_str!("fixtures/google_business_profile_fixture.json");

struct FakeTransport {
    requests: Mutex<Vec<GbpHttpRequest>>,
    responses: Mutex<VecDeque<Result<GbpHttpResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<GbpHttpResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Vec<GbpHttpRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

impl GbpTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: GbpHttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<GbpHttpResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected google business profile request".to_string()))
        })
    }
}

fn fixture() -> Value {
    match serde_json::from_str(FIXTURE) {
        Ok(value) => value,
        Err(error) => panic!("fixture JSON invalid: {error}"),
    }
}

fn response(value: Value) -> Result<GbpHttpResponse, String> {
    Ok(GbpHttpResponse {
        status: 200,
        body: value.to_string().into_bytes(),
    })
}

fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4583),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("google_business_profile").expect("provider id"),
        media_kind: kind,
        asset_url: Some("https://assets.invalid/fixture-photo.png".to_string()),
        asset_bytes: None,
        caption: Some("Contract local post".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

#[test]
fn google_business_profile_capability_is_public_with_dedicated_scope_and_video_gap() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix
        .capability("google_business_profile")
        .cloned()
        .expect("google_business_profile capability");
    assert!(capability.supports_text);
    assert!(capability.supports_image);
    assert!(!capability.supports_video);
    assert!(capability.supports_link);
    assert_eq!(capability.max_caption_chars, 1_500);
    assert_eq!(capability.max_image_bytes, 5 * 1024 * 1024);
    assert_eq!(capability.max_attachments, 1);
    assert_eq!(
        capability.scopes,
        vec!["https://www.googleapis.com/auth/business.manage".to_string()]
    );
    assert_eq!(
        capability.account_selection,
        vec!["account".to_string(), "location".to_string()]
    );
    assert!(capability.requires_connection);
    assert!(capability.token_refresh);

    let mut video = request(MediaKind::Video, "contract-video-4583");
    video.asset_url = Some("https://assets.invalid/fixture.mp4".to_string());
    let error = validate_request(&matrix, &video).expect_err("video rejected");
    assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
    assert_eq!(error.code(), "unsupported_media");
    assert!(matches!(
        build_local_post_payload(&video),
        Err(PublishError::UnsupportedMedia { .. })
    ));
}

#[test]
fn google_business_profile_adapter_publishes_fixture_local_post() {
    let data = fixture();
    let transport = FakeTransport::new(vec![response(data["local_post"].clone())]);
    let credentials = GoogleBusinessProfileCredentials::from_parts(
        "synthetic-contract-token",
        Some("synthetic-contract-refresh"),
        Some("accounts/111222333"),
        Some("locations/444555666"),
    )
    .expect("synthetic credentials");
    let adapter = GoogleBusinessProfilePublishAdapter::new(
        GoogleBusinessProfileClient::new(transport.clone()),
        credentials,
    );
    assert_eq!(adapter.provider(), "google_business_profile");

    let mut local_post = request(MediaKind::Image, "contract-image-cta");
    local_post.link = Some("https://example.invalid/fixture".to_string());
    local_post
        .metadata
        .insert("call_to_action_type".to_string(), "BOOK".to_string());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let outcome = runtime
        .block_on(adapter.publish(&local_post))
        .expect("local post publish");
    assert_eq!(outcome.remote_id, "777888999");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.google.com/maps/search/?api=1&query=Fixture+Downtown+Location")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.ends_with(
        "/v4/accounts/111222333/locations/444555666/localPosts"
    ));
    let body: Value = match requests[0]
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
    {
        Some(value) => value,
        None => panic!("local post body must be JSON"),
    };
    assert_eq!(body["callToAction"]["actionType"], json!("BOOK"));
    assert_eq!(
        body["callToAction"]["url"],
        json!("https://example.invalid/fixture")
    );
    assert_eq!(body["media"][0]["mediaFormat"], json!("PHOTO"));
    assert_eq!(
        body["media"][0]["sourceUrl"],
        json!("https://assets.invalid/fixture-photo.png")
    );
}
