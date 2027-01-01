//! External contract test pinning the public Telegram destination surface
//! (#4582) on top of the shared #4577 publishing contract.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, MediaKind, ProviderId, PublishAdapter, PublishRequest,
    TelegramCredentials, TelegramPublishAdapter, TelegramRequest, TelegramResponse,
    TelegramTransport,
};
use serde_json::json;
use uuid::Uuid;

struct FakeTransport {
    calls: Mutex<usize>,
    requests: Mutex<Vec<TelegramRequest>>,
}

impl TelegramTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: TelegramRequest,
    ) -> Pin<Box<dyn Future<Output = Result<TelegramResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut calls) = self.calls.lock() {
                *calls += 1;
            }
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            Ok(TelegramResponse {
                status: 200,
                body: json!({
                    "ok": true,
                    "result": {
                        "message_id": 900_000_000_042_i64,
                        "chat": {"id": -1_001_234_567_890_i64, "type": "channel"}
                    }
                })
                .to_string()
                .into_bytes(),
                retry_after: None,
            })
        })
    }
}

#[test]
fn telegram_adapter_is_public_for_destination_authors() {
    let capability = built_in_publishing_matrix()
        .capability("telegram")
        .cloned()
        .expect("telegram capability");
    assert!(capability.supports_text && capability.supports_image && capability.supports_video);
    assert_eq!(capability.max_caption_chars, 1_024);
    assert_eq!(capability.max_text_chars, 4_096);
    assert_eq!(capability.max_image_bytes, 10 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 50 * 1024 * 1024);
    assert_eq!(capability.max_attachments, 1);
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));

    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        requests: Mutex::new(Vec::new()),
    });
    let credentials = TelegramCredentials::from_parts(
        Some("123456:synthetic-telegram-token-4582"),
        Some("-1001234567890"),
    )
    .expect("synthetic credentials");
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials);
    assert_eq!(adapter.provider(), "telegram");

    let request = PublishRequest {
        source_id: Uuid::from_u128(0x4582),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("telegram").expect("provider id"),
        media_kind: MediaKind::Text,
        asset_url: None,
        asset_bytes: None,
        caption: Some("hello telegram".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: "contract-telegram".to_string(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.publish(&request))
        .expect("telegram publish");
    assert_eq!(outcome.remote_id, "900000000042");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://t.me/c/1234567890/900000000042")
    );
    assert_eq!(*transport.calls.lock().expect("calls"), 1);
    let requests = transport.requests.lock().expect("requests");
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.ends_with("/sendMessage"));
    let body: serde_json::Value = serde_json::from_slice(
        requests[0].json_body.as_deref().unwrap_or_default(),
    )
    .expect("json body");
    assert_eq!(body["chat_id"], json!("-1001234567890"));
    assert_eq!(body["text"], json!("hello telegram"));
}
