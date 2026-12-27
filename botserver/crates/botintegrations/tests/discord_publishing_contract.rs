//! External contract test pinning the public Discord destination surface
//! (#4589) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, DiscordCredentials, DiscordPublishAdapter, DiscordRequest,
    DiscordResponse, DiscordTransport, MediaKind, ProviderId, PublishAdapter, PublishRequest,
};
use serde_json::json;
use uuid::Uuid;

struct FakeTransport {
    calls: Mutex<usize>,
    responses: Mutex<VecDeque<Result<DiscordResponse, String>>>,
}

impl DiscordTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        _request: DiscordRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DiscordResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected discord request".to_string()))
        })
    }
}

fn response(value: serde_json::Value) -> Result<DiscordResponse, String> {
    Ok(DiscordResponse {
        status: 200,
        body: value.to_string().into_bytes(),
        retry_after: None,
    })
}

#[test]
fn discord_adapter_is_public_for_destination_authors() {
    let capability = built_in_publishing_matrix()
        .capability("discord")
        .cloned()
        .expect("discord capability");
    assert!(capability.supports_text && capability.supports_image && capability.supports_video);
    assert_eq!(capability.max_caption_chars, 2_000);
    assert_eq!(capability.max_image_bytes, 10 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 10 * 1024 * 1024);
    assert_eq!(capability.max_attachments, 1);
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));

    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        responses: Mutex::new(
            vec![
                response(json!({
                    "id": "222222222222222222",
                    "name": "announcements",
                    "type": 0,
                    "guild_id": "111111111111111111"
                })),
                response(json!({
                    "id": "900000000000000099",
                    "channel_id": "222222222222222222",
                    "guild_id": "111111111111111111",
                    "content": "hello"
                })),
            ]
            .into(),
        ),
    });
    let credentials = DiscordCredentials::from_parts(
        None,
        Some("bot-token-synthetic-contract"),
        Some("222222222222222222"),
        Some("111111111111111111"),
    )
    .expect("synthetic credentials");
    let adapter = DiscordPublishAdapter::new(transport.clone(), credentials);
    assert_eq!(adapter.provider(), "discord");

    let request = PublishRequest {
        source_id: Uuid::from_u128(0x4589),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("discord").expect("provider id"),
        media_kind: MediaKind::Text,
        asset_url: None,
        asset_bytes: None,
        caption: Some("hello".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: "contract-discord".to_string(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.publish(&request))
        .expect("discord publish");
    assert_eq!(outcome.remote_id, "900000000000000099");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://discord.com/channels/111111111111111111/222222222222222222/900000000000000099")
    );
    assert_eq!(*transport.calls.lock().expect("calls"), 2);
}
