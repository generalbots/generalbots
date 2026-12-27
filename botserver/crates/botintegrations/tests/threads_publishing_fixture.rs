//! Deterministic fixture test for Threads publishing and outbox idempotency (#4579).

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    process_due_entries, MediaKind, ProviderId, PublishAdapter, PublishOutbox, PublishRequest,
    PublishStatus, ThreadsCredentials, ThreadsPublishAdapter, ThreadsRequest, ThreadsResponse,
    ThreadsTransport,
};
use chrono::Utc;
use serde_json::Value;
use uuid::Uuid;

const FIXTURE: &str = include_str!("fixtures/threads_publishing_fixture.json");

struct FixtureTransport {
    requests: Mutex<Vec<ThreadsRequest>>,
    responses: Mutex<VecDeque<Result<ThreadsResponse, String>>>,
}

impl FixtureTransport {
    fn new(responses: Vec<Value>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(
                responses
                    .into_iter()
                    .map(|value| {
                        Ok(ThreadsResponse {
                            status: 200,
                            body: value.to_string().into_bytes(),
                        })
                    })
                    .collect(),
            ),
        }
    }

    fn request_count(&self) -> usize {
        self.requests.lock().map(|rows| rows.len()).unwrap_or(0)
    }
}

impl ThreadsTransport for FixtureTransport {
    fn send<'a>(
        &'a self,
        request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut rows) = self.requests.lock() {
                rows.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fixture transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected Threads request".to_string()))
        })
    }
}

fn load_fixture() -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(FIXTURE)?)
}

fn credentials(fixture: &Value) -> Result<ThreadsCredentials, Box<dyn std::error::Error>> {
    let account_id = fixture
        .pointer("/account/id")
        .and_then(Value::as_str)
        .ok_or("fixture account id")?;
    let username = fixture
        .pointer("/account/username")
        .and_then(Value::as_str)
        .ok_or("fixture account username")?;
    Ok(ThreadsCredentials::from_parts(
        Some("threads-fixture-token-4579"),
        None,
        Some(account_id),
        Some(username),
    )?)
}

fn request(
    fixture: &Value,
    section: &str,
    media_kind: MediaKind,
) -> Result<PublishRequest, Box<dyn std::error::Error>> {
    let item = fixture.get(section).ok_or("fixture section")?;
    let key = item
        .get("idempotency_key")
        .and_then(Value::as_str)
        .ok_or("fixture idempotency key")?;
    let caption = item
        .get("caption")
        .and_then(Value::as_str)
        .map(str::to_string);
    let asset_url = item
        .get("asset_url")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(PublishRequest {
        source_id: Uuid::from_u128(0x4579),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("threads")?,
        media_kind,
        asset_url,
        asset_bytes: None,
        caption,
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    })
}

fn png_fixture() -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&1080u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&1080u32.to_be_bytes());
    bytes
}

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn mp4_fixture() -> Vec<u8> {
    let timescale = 1_000u32;
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&timescale.to_be_bytes());
    mvhd[16..20].copy_from_slice(&(15 * timescale).to_be_bytes());
    let moov = mp4_box(b"moov", &mp4_box(b"mvhd", &mvhd));
    let mut ftyp_payload = b"mp4 ".to_vec();
    ftyp_payload.extend_from_slice(&[0u8; 4]);
    let mut out = mp4_box(b"ftyp", &ftyp_payload);
    out.extend_from_slice(&moov);
    out
}

#[test]
fn threads_fixture_text_image_and_video_publish_deterministically(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let profile = fixture
        .get("profile_response")
        .cloned()
        .ok_or("profile response")?;
    let credentials = credentials(&fixture)?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    for (section, media_kind) in [
        ("text", MediaKind::Text),
        ("image", MediaKind::Image),
        ("video", MediaKind::Video),
    ] {
        let item = fixture.get(section).ok_or("fixture item")?;
        let container_id = item
            .get("container_id")
            .and_then(Value::as_str)
            .ok_or("container id")?;
        let post_id = item
            .get("post_id")
            .and_then(Value::as_str)
            .ok_or("post id")?;
        let permalink = item
            .get("permalink")
            .and_then(Value::as_str)
            .ok_or("permalink")?;
        let mut responses = vec![
            profile.clone(),
            serde_json::json!({ "id": container_id }),
        ];
        if let Some(status) = item.get("status_response") {
            responses.push(status.clone());
        }
        responses.push(serde_json::json!({ "id": post_id }));
        let transport = Arc::new(FixtureTransport::new(responses));
        let adapter = ThreadsPublishAdapter::new(transport.clone(), credentials.clone());
        let mut req = request(&fixture, section, media_kind)?;
        if media_kind == MediaKind::Image {
            req.asset_bytes = Some(png_fixture());
            req.metadata
                .insert("mime_type".to_string(), "image/png".to_string());
        }
        if media_kind == MediaKind::Video {
            req.asset_bytes = Some(mp4_fixture());
            req.metadata
                .insert("mime_type".to_string(), "video/mp4".to_string());
        }
        let outcome = runtime.block_on(adapter.publish(&req))?;
        assert_eq!(outcome.remote_id, post_id, "{section} remote id");
        assert_eq!(outcome.permalink.as_deref(), Some(permalink), "{section} permalink");
        let requests = transport.requests.lock().map_err(|_| "requests lock")?;
        assert_eq!(requests[0].url, "https://graph.threads.net/v1.0/me");
        assert!(requests[1].url.ends_with("/threads"));
        let expected_form = item
            .get("expected_form")
            .and_then(Value::as_object)
            .ok_or("expected form")?;
        for (key, value) in expected_form {
            let found = requests[1]
                .form
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str());
            assert_eq!(found, value.as_str(), "{section} form field {key}");
        }
        assert_eq!(
            requests.len(),
            if media_kind == MediaKind::Text { 3 } else { 4 },
            "{section} request count"
        );
        drop(requests);
    }
    Ok(())
}

#[test]
fn threads_fixture_outbox_replay_is_idempotent_and_failure_is_honest(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let profile = fixture
        .get("profile_response")
        .cloned()
        .ok_or("profile response")?;
    let text = fixture.get("text").ok_or("text fixture")?;
    let container_id = text
        .get("container_id")
        .and_then(Value::as_str)
        .ok_or("container id")?;
    let post_id = text
        .get("post_id")
        .and_then(Value::as_str)
        .ok_or("post id")?;
    let credentials = credentials(&fixture)?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let transport = Arc::new(FixtureTransport::new(vec![
        profile,
        serde_json::json!({ "id": container_id }),
        serde_json::json!({ "id": post_id }),
    ]));
    let adapter = Arc::new(ThreadsPublishAdapter::new(transport.clone(), credentials.clone()));
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    adapters.insert("threads".to_string(), adapter);

    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let req = request(&fixture, "text", MediaKind::Text)?;
    let first = outbox.enqueue(req.clone(), now)?;
    let replay = outbox.enqueue(req.clone(), now)?;
    assert_eq!(first.receipt.id, replay.receipt.id);
    assert_eq!(outbox.entries().len(), 1);
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(processed, vec![first.receipt.id]);
    });
    let published = outbox
        .get(first.receipt.id)
        .ok_or("published receipt")?
        .receipt
        .clone();
    assert_eq!(published.status, PublishStatus::Published);
    assert_eq!(published.remote_id.as_deref(), Some(post_id));
    assert_eq!(published.attempts, 1);

    let replayed_after_publish = outbox.enqueue(req.clone(), now)?;
    assert_eq!(replayed_after_publish.receipt.id, first.receipt.id);
    assert_eq!(replayed_after_publish.receipt.status, PublishStatus::Published);
    assert_eq!(transport.request_count(), 3, "replay must not resend");

    let mut changed = req;
    changed.caption = Some("changed fixture content".to_string());
    assert!(outbox.enqueue(changed, now).is_err());

    let failure = fixture.get("failure").ok_or("failure fixture")?;
    let status = failure
        .get("status_response")
        .cloned()
        .ok_or("failure status")?;
    let expected = failure
        .get("expected_error_fragment")
        .and_then(Value::as_str)
        .ok_or("expected error")?;
    let transport = Arc::new(FixtureTransport::new(vec![
        fixture
            .get("profile_response")
            .cloned()
            .ok_or("profile response")?,
        serde_json::json!({ "id": "container-error-4579" }),
        status,
    ]));
    let adapter = ThreadsPublishAdapter::new(transport.clone(), credentials);
    let mut req = request(&fixture, "video", MediaKind::Video)?;
    req.asset_bytes = Some(mp4_fixture());
    req.metadata
        .insert("mime_type".to_string(), "video/mp4".to_string());
    let error = runtime
        .block_on(adapter.publish(&req))
        .err()
        .ok_or("expected provider failure")?;
    assert!(error.to_string().contains(expected));
    assert_eq!(transport.request_count(), 3);
    Ok(())
}
