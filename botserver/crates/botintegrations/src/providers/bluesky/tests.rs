//! Offline request/state tests for the Bluesky adapter (#4581).
//! Network calls are fully replaced by `FakeTransport`; no live credentials
//! are used and no public AT Protocol host is contacted.

mod receipt_tests;
mod video_tests;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use uuid::Uuid;

use super::client::{AtpRequest, AtpResponse, AtpTransport, BlueskyClient};
use super::connection::{merge_rotation, BlueskyCredentials};
use super::limits::*;
use super::action::request_from_action_params;
use super::publish::{permalink_for, publish_bluesky_request, BlueskyPublishAdapter};
use crate::publishing::{
    built_in_publishing_matrix, process_due_entries, AdapterOutcome, MediaKind, PublishAdapter,
    PublishError, PublishOutbox, PublishRequest, PublishStatus, ProviderId,
};

struct FakeTransport {
    requests: Mutex<Vec<AtpRequest>>,
    responses: Mutex<VecDeque<Result<AtpResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<AtpResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Vec<AtpRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

fn json_response(value: Value) -> Result<AtpResponse, String> {
    Ok(AtpResponse {
        status: 200,
        body: value.to_string().into_bytes(),
    })
}

fn status_response(status: u16, value: Value) -> Result<AtpResponse, String> {
    Ok(AtpResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

impl AtpTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: AtpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AtpResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected provider request".to_string()))
        })
    }
}

fn session_response() -> Result<AtpResponse, String> {
    json_response(json!({
        "accessJwt": "jwt-secret-1",
        "refreshJwt": "refresh-secret-1",
        "did": "did:plc:test",
        "handle": "alice.bsky.social",
        "didDoc": { "service": [{
            "id": "did:plc:test#atproto_pds",
            "serviceEndpoint": "https://pds.test"
        }]}
    }))
}

fn created_response() -> Result<AtpResponse, String> {
    json_response(json!({
        "uri": "at://did:plc:test/app.bsky.feed.post/rkey1",
        "cid": "bafycid"
    }))
}

fn credentials() -> BlueskyCredentials {
    BlueskyCredentials {
        identifier: "alice.bsky.social".to_string(),
        app_password: "app-password-123".to_string(),
    }
}

fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4581),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("bluesky").expect("bluesky provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("Hello https://example.com/a #atproto".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn mp4_bytes(duration_secs: u32) -> Vec<u8> {
    let timescale = 1_000u32;
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&timescale.to_be_bytes());
    mvhd[16..20].copy_from_slice(&(duration_secs * timescale).to_be_bytes());
    let moov = mp4_box(b"moov", &mp4_box(b"mvhd", &mvhd));
    let mut ftyp_payload = b"isom".to_vec();
    ftyp_payload.extend_from_slice(&[0u8; 4]);
    let mut out = mp4_box(b"ftyp", &ftyp_payload);
    out.extend_from_slice(&moov);
    out
}

fn parse_body(request: &AtpRequest) -> Value {
    request
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
        .unwrap_or(Value::Null)
}

#[test]
fn session_failures_and_invalid_handles_do_not_leak_secrets() {
    let bad = BlueskyCredentials::from_parts("bad handle", "super-secret-password")
        .err().expect("spaces in handle rejected");
    assert!(!bad.contains("super-secret-password"));
    let no_domain = BlueskyCredentials::from_parts("notahandle", "secret")
        .err().expect("bare word handle rejected");
    assert!(no_domain.contains("handle"));
    let rejected = FakeTransport::new(vec![status_response(401, json!({"error": "AuthFactorTokenRequired"}))]);
    let client = BlueskyClient::new(rejected);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let error = runtime
        .block_on(client.create_session(&credentials()))
        .err()
        .expect("session rejected");
    assert_eq!(error, "provider_request_failed: bluesky session rejected");
    assert!(!error.contains("app-password-123"));
    assert!(!error.contains("alice.bsky.social"));
}

#[test]
fn session_creation_parses_identity_and_pds_host() {
    let transport = FakeTransport::new(vec![session_response()]);
    let client = BlueskyClient::new(transport.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let session = runtime
        .block_on(client.create_session(&credentials()))
        .expect("session created");
    assert_eq!(session.did, "did:plc:test");
    assert_eq!(session.handle, "alice.bsky.social");
    assert_eq!(session.pds_host, "pds.test");
    assert_eq!(session.access_jwt, "jwt-secret-1");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.ends_with("/xrpc/com.atproto.server.createSession"));
    let body = parse_body(&requests[0]);
    assert_eq!(body["identifier"], "alice.bsky.social");
    assert_eq!(body["password"], "app-password-123");
}

#[test]
fn connection_request_moves_handle_and_app_password_to_vault() {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": "bluesky",
        "display_name": "Bluesky",
        "auth_kind": "protocol",
        "identifier": "alice.bsky.social",
        "app_password": "app-password-123"
    }))
    .expect("valid bluesky connection");
    assert_eq!(
        parsed.secrets,
        json!({"identifier": "alice.bsky.social", "app_password": "app-password-123"})
    );
    assert!(parsed.configuration.get("identifier").is_none());
    assert!(parsed.configuration.get("app_password").is_none());
    let missing = crate::request::split_request(&json!({
        "provider_slug": "bluesky",
        "display_name": "Bluesky",
        "auth_kind": "protocol",
        "identifier": "alice.bsky.social"
    }))
    .expect_err("missing app password rejected");
    assert!(matches!(missing, crate::error::IntegrationError::Validation(_)));

    let mut rotated = json!({"app_password": "new-password-456"});
    merge_rotation(
        "bluesky",
        &mut rotated,
        &json!({"identifier": "alice.bsky.social", "app_password": "old"}),
    )
    .expect("rotation keeps identifier");
    assert_eq!(rotated["identifier"], "alice.bsky.social");
    assert_eq!(rotated["app_password"], "new-password-456");
}

#[test]
fn text_facets_cover_links_and_hashtags_within_limits() {
    let text = "See https://example.com/a. and #atproto";
    let facets = build_facets(text);
    assert_eq!(facets.len(), 2);
    let link = facets
        .iter()
        .find(|facet| facet["features"][0]["$type"] == "app.bsky.richtext.facet#link")
        .expect("link facet");
    assert_eq!(link["features"][0]["uri"], "https://example.com/a");
    let start = text.find("https://example.com/a").expect("start");
    assert_eq!(link["index"]["byteStart"], start);
    assert_eq!(link["index"]["byteEnd"], start + "https://example.com/a".len());
    let tag = facets
        .iter()
        .find(|facet| facet["features"][0]["$type"] == "app.bsky.richtext.facet#tag")
        .expect("tag facet");
    assert_eq!(tag["features"][0]["tag"], "atproto");
    assert!(validate_text(&"x".repeat(301)).is_err());
    assert!(validate_text("line\nbreak").is_ok());
    assert!(validate_text("bad\u{0007}bell").is_err());
}

#[test]
fn image_publish_validates_limits_aspect_and_embeds_blob() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let too_big = FakeTransport::new(vec![]);
    let adapter = BlueskyPublishAdapter::new(too_big.clone(), credentials());
    let mut request_big = request(MediaKind::Image, "img-big");
    request_big.asset_bytes = Some(vec![0u8; 1_000_001]);
    let error = runtime
        .block_on(adapter.publish(&request_big))
        .expect_err("oversized image rejected");
    assert_eq!(error, PublishError::AssetTooLarge { limit: 1_000_000 });
    assert!(too_big.requests().is_empty());

    let bad_aspect = FakeTransport::new(vec![]);
    let adapter = BlueskyPublishAdapter::new(bad_aspect.clone(), credentials());
    let mut wide = request(MediaKind::Image, "img-wide");
    wide.asset_bytes = Some(png_bytes(1_000, 10));
    let error = runtime
        .block_on(adapter.publish(&wide))
        .expect_err("extreme aspect ratio rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("aspect ratio"));
    assert!(bad_aspect.requests().is_empty());

    let transport = FakeTransport::new(vec![
        session_response(),
        json_response(json!({"blob": {"$type": "blob", "ref": {"$link": "bafyimg"}}})),
        created_response(),
    ]);
    let adapter = BlueskyPublishAdapter::new(transport.clone(), credentials());
    let mut ok = request(MediaKind::Image, "img-ok");
    ok.asset_bytes = Some(png_bytes(4, 4));
    let outcome = runtime.block_on(adapter.publish(&ok)).expect("image published");
    assert_eq!(outcome.remote_id, "at://did:plc:test/app.bsky.feed.post/rkey1");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://bsky.app/profile/alice.bsky.social/post/rkey1")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].url.ends_with("/xrpc/com.atproto.repo.uploadBlob"));
    let headers = requests[1]
        .headers
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(headers.get("content-type"), Some(&"image/png"));
    let record = parse_body(&requests[2]);
    assert_eq!(record["collection"], "app.bsky.feed.post");
    assert_eq!(record["record"]["embed"]["$type"], "app.bsky.embed.images");
    assert_eq!(record["record"]["embed"]["images"][0]["image"]["ref"]["$link"], "bafyimg");
    assert_eq!(record["record"]["embed"]["images"][0]["aspectRatio"]["width"], 4);
    assert_eq!(record["record"]["facets"].as_array().map(Vec::len), Some(2));
}

#[test]
fn image_asset_url_is_fetched_without_credentials() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let png = png_bytes(8, 8);
    let transport = FakeTransport::new(vec![
        Ok(AtpResponse { status: 200, body: png }),
        session_response(),
        json_response(json!({"blob": {"$type": "blob", "ref": {"$link": "bafyurl"}}})),
        created_response(),
    ]);
    let adapter = BlueskyPublishAdapter::new(transport.clone(), credentials());
    let mut ok = request(MediaKind::Image, "img-url");
    ok.asset_bytes = None;
    ok.asset_url = Some("https://cdn.invalid/image.png".to_string());
    runtime.block_on(adapter.publish(&ok)).expect("remote image");
    let requests = transport.requests();
    assert_eq!(requests[0].url, "https://cdn.invalid/image.png");
    assert!(requests[0]
        .headers
        .iter()
        .all(|(name, _)| *name != "authorization"));
}

#[test]
fn capability_matrix_and_action_params_cover_bluesky_media() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix.capability("bluesky").expect("bluesky capability");
    assert!(capability.supports_text && capability.supports_link);
    assert!(capability.supports_image && capability.supports_video);
    assert!(capability.async_publish);
    assert_eq!(capability.max_caption_chars, 300);
    assert_eq!(capability.max_image_bytes, 1_000_000);
    assert_eq!(capability.max_video_bytes, 300_000_000);
    assert_eq!(capability.max_video_duration_secs, 180);
    assert_eq!(capability.min_image_aspect_ratio_milli, 50);
    assert_eq!(capability.max_image_aspect_ratio_milli, 20_000);

    let image = request_from_action_params(&json!({
        "data": {"text": "hello", "image_url": "https://cdn.invalid/a.png", "alt": "picture"}
    }))
    .expect("image params");
    assert_eq!(image.media_kind, MediaKind::Image);
    assert_eq!(image.metadata.get("alt").map(String::as_str), Some("picture"));

    let link = request_from_action_params(&json!({"link": "https://example.com"})).expect("link params");
    assert_eq!(link.media_kind, MediaKind::Link);
    assert_eq!(link.asset_url, None);
    let both = request_from_action_params(&json!({
        "image_url": "https://cdn.invalid/a.png",
        "video_url": "https://cdn.invalid/a.mp4"
    }))
    .expect_err("mixed media rejected");
    assert!(matches!(both, PublishError::InvalidRequest(_)));
    assert!(request_from_action_params(&json!({"text": "plain"}))
        .map(|item| item.media_kind == MediaKind::Text)
        .unwrap_or(false));
}

#[test]
fn publish_text_without_network_credentials_check() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![session_response(), created_response()]);
    let mut req = request(MediaKind::Text, "text-ok");
    req.caption = Some("Hello @alice.bsky.social https://example.com/a".to_string());
    let outcome: AdapterOutcome = runtime
        .block_on(publish_bluesky_request(
            &BlueskyClient::new(transport.clone()),
            &credentials(),
            &req,
        ))
        .expect("text published");
    assert_eq!(outcome.remote_id, "at://did:plc:test/app.bsky.feed.post/rkey1");
    assert!(outcome.permalink.is_some());
    assert_eq!(transport.requests().len(), 2);
}
