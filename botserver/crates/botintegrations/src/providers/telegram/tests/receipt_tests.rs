use super::*;
use crate::providers::telegram::{TelegramCredentials, TelegramPublishAdapter};
use crate::publishing::{
    process_due_entries, PublishAdapter, PublishOutbox, PublishStatus,
};
use std::collections::BTreeMap;
use std::sync::Arc;

fn credentials() -> TelegramCredentials {
    TelegramCredentials::from_parts(Some(BOT_TOKEN), Some(CHAT_ID)).expect("credentials")
}

fn adapters(adapter: Arc<TelegramPublishAdapter>) -> BTreeMap<String, Arc<dyn PublishAdapter>> {
    let mut map: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    map.insert("telegram".to_string(), adapter);
    map
}

#[test]
fn outbox_worker_records_telegram_message_id_and_channel_link_receipt() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json(900000000042, -1001234567890, None),
    )]);
    let adapter = Arc::new(TelegramPublishAdapter::new(transport.clone(), credentials()));
    let registered = adapters(adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "telegram-outbox-ok"), now)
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
    assert_eq!(receipt.destination.as_str(), "telegram");
    assert_eq!(receipt.remote_id.as_deref(), Some("900000000042"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://t.me/c/1234567890/900000000042")
    );
    assert_eq!(receipt.attempts, 1);
}

#[test]
fn failed_telegram_receipt_keeps_permission_error_and_retry_succeeds() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let failing_transport = FakeTransport::new(vec![json_response(
        403,
        json!({"ok": false, "error_code": 403, "description": "Forbidden: not enough rights"}),
    )]);
    let failing = Arc::new(TelegramPublishAdapter::new(
        failing_transport,
        credentials(),
    ));
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "telegram-outbox-retry"), now)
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

    let retried = outbox.retry_failed(entry.receipt.source_id, Some("telegram"), now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);

    let retry_transport = FakeTransport::new(vec![json_response(
        200,
        message_json(900000000043, -1001234567890, None),
    )]);
    let retry_adapter = Arc::new(TelegramPublishAdapter::new(
        retry_transport,
        credentials(),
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
    assert_eq!(recovered.remote_id.as_deref(), Some("900000000043"));
    assert!(recovered.error.is_none());
}
