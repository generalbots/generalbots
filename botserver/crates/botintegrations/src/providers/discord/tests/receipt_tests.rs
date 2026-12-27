use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::providers::discord::publish::DiscordPublishAdapter;
use crate::providers::discord::DiscordCredentials;
use crate::publishing::{
    process_due_entries, PublishAdapter, PublishOutbox, PublishStatus,
};

fn bot_credentials() -> DiscordCredentials {
    DiscordCredentials::from_parts(None, Some(BOT_TOKEN), Some(CHANNEL_ID), Some(GUILD_ID))
        .expect("bot credentials")
}

fn adapters(
    adapter: Arc<DiscordPublishAdapter>,
) -> BTreeMap<String, Arc<dyn PublishAdapter>> {
    let mut map: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    map.insert("discord".to_string(), adapter);
    map
}

#[test]
fn outbox_worker_records_discord_message_id_and_channel_link_receipt() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        json_response(200, channel_json(CHANNEL_ID, 0, GUILD_ID)),
        json_response(200, message_json("900000000000000010", CHANNEL_ID, GUILD_ID)),
    ]);
    let adapter = Arc::new(DiscordPublishAdapter::new(transport.clone(), bot_credentials()));
    let registered = adapters(adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "discord-outbox-ok"), now)
        .expect("enqueue");
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &registered, now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let receipt = outbox
        .get(entry.receipt.id)
        .expect("receipt")
        .receipt
        .clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.destination.as_str(), "discord");
    assert_eq!(receipt.remote_id.as_deref(), Some("900000000000000010"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://discord.com/channels/111111111111111111/222222222222222222/900000000000000010")
    );
    assert_eq!(receipt.attempts, 1);
}

#[test]
fn failed_discord_receipt_keeps_permission_error_and_retry_succeeds() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let failing_transport = FakeTransport::new(vec![json_response(
        403,
        json!({"message": "Missing Permissions"}),
    )]);
    let failing = Arc::new(DiscordPublishAdapter::new(
        failing_transport,
        bot_credentials(),
    ));
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "discord-outbox-retry"), now)
        .expect("enqueue");
    runtime.block_on(async {
        process_due_entries(&mut outbox, &adapters(failing), now).await;
    });
    let failed = outbox
        .get(entry.receipt.id)
        .expect("failed receipt")
        .receipt
        .clone();
    assert_eq!(failed.status, PublishStatus::Failed);
    assert_eq!(failed.attempts, 1);
    let error = failed.error.unwrap_or_default();
    assert!(error.contains("permission denied"));
    assert!(!error.contains(BOT_TOKEN));
    assert!(failed.remote_id.is_none() && failed.permalink.is_none());

    let retried = outbox.retry_failed(entry.receipt.source_id, Some("discord"), now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);

    let retry_transport = FakeTransport::new(vec![
        json_response(200, channel_json(CHANNEL_ID, 5, GUILD_ID)),
        json_response(200, message_json("900000000000000011", CHANNEL_ID, GUILD_ID)),
    ]);
    let retry_adapter = Arc::new(DiscordPublishAdapter::new(
        retry_transport,
        bot_credentials(),
    ));
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters(retry_adapter), now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let recovered = outbox
        .get(entry.receipt.id)
        .expect("recovered receipt")
        .receipt
        .clone();
    assert_eq!(recovered.status, PublishStatus::Published);
    assert_eq!(recovered.attempts, 2);
    assert_eq!(recovered.remote_id.as_deref(), Some("900000000000000011"));
    assert!(recovered.error.is_none());
}
