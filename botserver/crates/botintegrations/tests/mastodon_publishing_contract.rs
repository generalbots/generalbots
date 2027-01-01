//! External contract test pinning the public Mastodon destination surface
//! (#4587) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, validate_request, MastodonClient, MastodonCredentials,
    MastodonPublishAdapter, MastodonRequest, MastodonResponse, MastodonTransport, MediaKind,
    ProviderId, PublishAdapter, PublishError, PublishRequest,
};
use serde_json::{json, Value};
use uuid::Uuid;

const BASE_URL: &str = "https://mastodon.example";
const TOKEN: &str = "synthetic-contract-token-4587";
const FIXTURE: &str = include_str!("fixtures/mastodon_publishing_fixture.json");

struct FakeTransport {
    requests: Mutex<Vec<MastodonRequest>>,
    responses: Mutex<VecDeque<Result<MastodonResponse, String>>>,
}

impl MastodonTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: MastodonRequest,
    ) -> Pin<Box<dyn Future<Output = Result<MastodonResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected mastodon request".to_string()))
        })
    }
}

fn response(status: u16, value: serde_json::Value) -> Result<MastodonResponse, String> {
    Ok(MastodonResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

fn request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4587),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("mastodon").expect("provider id"),
        media_kind: kind,
        asset_url: None,
        asset_bytes: None,
        caption: Some("contract caption".to_string()),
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
fn mastodon_adapter_and_capability_are_public_for_destination_authors() {
    let capability = built_in_publishing_matrix()
        .capability("mastodon")
        .cloned()
        .expect("mastodon capability");
    assert!(capability.supports_text && capability.supports_image && capability.supports_video);
    assert!(capability.supports_link && capability.async_publish && capability.requires_connection);
    assert_eq!(capability.max_caption_chars, 500);
    assert_eq!(capability.max_image_bytes, 16 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 16 * 1024 * 1024);
    assert_eq!(capability.max_attachments, 1);
    assert_eq!(capability.auth_kind, "token");
    assert!(!capability.token_refresh);
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));

    let transport = Arc::new(FakeTransport {
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(
            vec![response(
                200,
                json!({
                    "id": "900000000000000099",
                    "url": "https://mastodon.example/@alice/900000000000000099"
                }),
            )]
            .into(),
        ),
    });
    let credentials = MastodonCredentials::from_parts(BASE_URL, TOKEN)
        .expect("synthetic credentials");
    let adapter = MastodonPublishAdapter::new(transport.clone(), credentials)
        .expect("mastodon adapter");
    assert_eq!(adapter.provider(), "mastodon");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "contract-mastodon")))
        .expect("mastodon publish");
    assert_eq!(outcome.remote_id, "900000000000000099");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://mastodon.example/@alice/900000000000000099")
    );
    let requests = transport.requests.lock().expect("requests");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, format!("{BASE_URL}/api/v1/statuses"));
    let authorization = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "authorization")
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    assert_eq!(authorization, format!("Bearer {TOKEN}"));
}

#[test]
fn mastodon_shared_validation_enforces_character_and_media_limits() {
    let matrix = built_in_publishing_matrix();
    let mut long = request(MediaKind::Text, "contract-long");
    long.caption = Some("x".repeat(501));
    assert_eq!(
        validate_request(&matrix, &long),
        Err(PublishError::CaptionTooLong { limit: 500 })
    );
    let mut image = request(MediaKind::Image, "contract-image");
    image.asset_url = Some("https://assets.invalid/photo.png".to_string());
    assert!(validate_request(&matrix, &image).is_ok());
    image.asset_bytes = Some(vec![0; 16 * 1024 * 1024 + 1]);
    assert_eq!(
        validate_request(&matrix, &image),
        Err(PublishError::AssetTooLarge {
            limit: 16 * 1024 * 1024
        })
    );
    let credentials = MastodonCredentials::from_envelope(&json!({
        "base_url": BASE_URL,
        "access_token": TOKEN
    }))
    .expect("envelope credentials");
    assert_eq!(credentials.base_url, BASE_URL);
    assert_eq!(credentials.access_token, TOKEN);
}

fn fixture_png() -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&640u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&480u32.to_be_bytes());
    bytes
}

#[test]
fn mastodon_fixture_matches_capability_and_publishes_media_status(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture: Value = serde_json::from_str(FIXTURE)?;
    let base_url = fixture
        .get("base_url")
        .and_then(Value::as_str)
        .ok_or("fixture base_url")?;
    let capability = built_in_publishing_matrix()
        .capability("mastodon")
        .cloned()
        .ok_or("mastodon capability")?;
    let expected = fixture.get("capability").ok_or("fixture capability")?;
    assert_eq!(
        capability.display_name,
        expected["display_name"].as_str().ok_or("display_name")?
    );
    assert_eq!(
        capability.supports_text,
        expected["supports_text"].as_bool().ok_or("supports_text")?
    );
    assert_eq!(
        capability.supports_image,
        expected["supports_image"].as_bool().ok_or("supports_image")?
    );
    assert_eq!(
        capability.supports_video,
        expected["supports_video"].as_bool().ok_or("supports_video")?
    );
    assert_eq!(
        capability.supports_link,
        expected["supports_link"].as_bool().ok_or("supports_link")?
    );
    assert_eq!(
        capability.max_caption_chars as u64,
        expected["max_caption_chars"].as_u64().ok_or("max_caption_chars")?
    );
    assert_eq!(
        capability.max_image_bytes,
        expected["max_image_bytes"].as_u64().ok_or("max_image_bytes")?
    );
    assert_eq!(
        capability.max_video_bytes,
        expected["max_video_bytes"].as_u64().ok_or("max_video_bytes")?
    );
    assert_eq!(
        capability.max_attachments as u64,
        expected["max_attachments"].as_u64().ok_or("max_attachments")?
    );
    assert_eq!(
        capability.async_publish,
        expected["async_publish"].as_bool().ok_or("async_publish")?
    );
    assert_eq!(
        capability.auth_kind,
        expected["auth_kind"].as_str().ok_or("auth_kind")?
    );
    assert_eq!(
        capability.requires_connection,
        expected["requires_connection"]
            .as_bool()
            .ok_or("requires_connection")?
    );
    let expected_scopes: Vec<String> =
        serde_json::from_value(expected["scopes"].clone())?;
    let expected_accounts: Vec<String> =
        serde_json::from_value(expected["account_selection"].clone())?;
    let expected_images: Vec<String> =
        serde_json::from_value(expected["image_mime_types"].clone())?;
    let expected_videos: Vec<String> =
        serde_json::from_value(expected["video_mime_types"].clone())?;
    assert_eq!(capability.scopes, expected_scopes);
    assert_eq!(capability.account_selection, expected_accounts);
    assert_eq!(capability.image_mime_types, expected_images);
    assert_eq!(capability.video_mime_types, expected_videos);

    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let account_body = fixture.get("account").cloned().ok_or("fixture account")?;
    let account_transport = Arc::new(FakeTransport {
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(vec![response(200, account_body)].into()),
    });
    let client = MastodonClient::new(account_transport, base_url)?;
    let account = runtime.block_on(client.verify_credentials(TOKEN))?;
    let expected_account = fixture.get("account").ok_or("fixture account")?;
    assert_eq!(
        account.id,
        expected_account["id"].as_str().ok_or("account id")?
    );
    assert_eq!(
        account.acct,
        expected_account["acct"].as_str().ok_or("account acct")?
    );
    assert_eq!(account.instance, base_url);

    let responses = fixture
        .get("responses")
        .and_then(Value::as_array)
        .ok_or("fixture responses")?;
    let mut queue = VecDeque::new();
    for entry in responses {
        let status = entry
            .get("status")
            .and_then(Value::as_u64)
            .ok_or("fixture response status")? as u16;
        let body = entry.get("body").cloned().ok_or("fixture response body")?;
        queue.push_back(response(status, body));
    }
    let transport = Arc::new(FakeTransport {
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(queue),
    });
    let credentials = MastodonCredentials::from_parts(base_url, TOKEN)?;
    let publish_client =
        MastodonClient::new(transport.clone(), base_url)?.with_poll_policy(10, 0);
    let adapter = MastodonPublishAdapter::with_client(publish_client, credentials);
    let request_section = fixture.get("requests").ok_or("fixture request")?;
    let mut metadata = BTreeMap::new();
    metadata.insert(
        "visibility".to_string(),
        request_section["visibility"]
            .as_str()
            .ok_or("fixture visibility")?
            .to_string(),
    );
    metadata.insert(
        "spoiler_text".to_string(),
        request_section["spoiler_text"]
            .as_str()
            .ok_or("fixture spoiler_text")?
            .to_string(),
    );
    let publish_request = PublishRequest {
        source_id: Uuid::from_u128(0x4587),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("mastodon")?,
        media_kind: MediaKind::Image,
        asset_url: None,
        asset_bytes: Some(fixture_png()),
        caption: request_section["caption"]
            .as_str()
            .map(str::to_string),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata,
        idempotency_key: request_section["idempotency_key"]
            .as_str()
            .ok_or("fixture idempotency key")?
            .to_string(),
    };
    let outcome = runtime.block_on(adapter.publish(&publish_request))?;
    let expected_result = fixture.get("expected").ok_or("fixture expected")?;
    assert_eq!(
        outcome.remote_id,
        expected_result["remote_id"].as_str().ok_or("remote_id")?
    );
    assert_eq!(
        outcome.permalink.as_deref(),
        Some(expected_result["permalink"].as_str().ok_or("permalink")?)
    );
    let requests = transport.requests.lock().map_err(|_| "requests lock")?;
    let urls: Vec<String> = requests.iter().map(|item| item.url.clone()).collect();
    assert_eq!(
        urls,
        vec![
            format!("{base_url}/api/v2/media"),
            format!("{base_url}/api/v1/media/mediafixture1"),
            format!("{base_url}/api/v1/media/mediafixture1"),
            format!("{base_url}/api/v1/statuses"),
        ]
    );
    let status_body: Value = serde_json::from_slice(
        requests[3].body.as_deref().ok_or("status body")?,
    )?;
    assert_eq!(
        status_body["status"],
        json!(request_section["caption"].as_str().ok_or("caption")?)
    );
    assert_eq!(status_body["visibility"], json!("unlisted"));
    assert_eq!(status_body["spoiler_text"], json!("fixture cw"));
    assert_eq!(
        status_body["media_ids"],
        json!([expected_result["media_id"].as_str().ok_or("media_id")?])
    );
    Ok(())
}
