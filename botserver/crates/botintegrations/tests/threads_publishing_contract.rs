//! External contract test pinning the public Threads destination surface
//! (#4579) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, MediaKind, ProviderId, PublishAdapter, PublishRequest,
    ThreadsCredentials, ThreadsPublishAdapter, ThreadsRequest, ThreadsResponse, ThreadsTransport,
};
use serde_json::json;
use uuid::Uuid;

struct FakeTransport {
    calls: Mutex<usize>,
    responses: Mutex<VecDeque<Result<ThreadsResponse, String>>>,
}

impl ThreadsTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        _request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut calls) = self.calls.lock() {
                *calls += 1;
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected threads request".to_string()))
        })
    }
}

fn response(value: serde_json::Value) -> Result<ThreadsResponse, String> {
    Ok(ThreadsResponse {
        status: 200,
        body: value.to_string().into_bytes(),
    })
}

#[test]
fn threads_adapter_is_public_for_destination_authors() {
    let capability = built_in_publishing_matrix()
        .capability("threads")
        .cloned()
        .expect("threads capability");
    assert!(capability.supports_text && capability.supports_image && capability.supports_video);
    assert_eq!(capability.max_caption_chars, 500);
    assert_eq!(capability.max_image_bytes, 8 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 1024 * 1024 * 1024);
    assert_eq!(capability.max_video_duration_secs, 300);
    assert!(capability.async_publish && capability.token_refresh);
    assert!(capability.scopes.iter().any(|scope| scope == "threads_basic"));
    assert!(capability
        .scopes
        .iter()
        .any(|scope| scope == "threads_content_publish"));

    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        responses: Mutex::new(
            vec![
                response(json!({ "id": "12345678901234567", "username": "alice.threads" })),
                response(json!({ "id": "container-contract" })),
                response(json!({ "id": "post-contract" })),
            ]
            .into(),
        ),
    });
    let credentials = ThreadsCredentials::from_parts(
        Some("threads-token-synthetic-contract"),
        None,
        Some("12345678901234567"),
        Some("alice.threads"),
    )
    .expect("synthetic credentials");
    let adapter = ThreadsPublishAdapter::new(transport.clone(), credentials);
    assert_eq!(adapter.provider(), "threads");

    let request = PublishRequest {
        source_id: Uuid::from_u128(0x4579),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("threads").expect("provider id"),
        media_kind: MediaKind::Text,
        asset_url: None,
        asset_bytes: None,
        caption: Some("contract".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: "contract-threads".to_string(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.publish(&request))
        .expect("threads publish");
    assert_eq!(outcome.remote_id, "post-contract");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.threads.net/@alice.threads/post/post-contract")
    );
    assert_eq!(*transport.calls.lock().expect("calls"), 3);
}
