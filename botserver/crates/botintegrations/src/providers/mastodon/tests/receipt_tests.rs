use super::*;
use crate::providers::mastodon::publish::MastodonPublishAdapter;
use crate::publishing::{
    process_due_entries, PublishAdapter, PublishOutbox, PublishStatus,
};

fn adapters(
    adapter: Arc<MastodonPublishAdapter>,
) -> BTreeMap<String, Arc<dyn PublishAdapter>> {
    let mut map: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    map.insert("mastodon".to_string(), adapter);
    map
}

#[test]
fn outbox_worker_records_mastodon_status_id_and_permalink_receipt() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        created_status_json("8100"),
    )]);
    let adapter = Arc::new(
        MastodonPublishAdapter::new(transport.clone(), credentials())
            .expect("mastodon adapter"),
    );
    let registered = adapters(adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "mastodon-outbox-ok"), now)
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
    assert_eq!(receipt.destination.as_str(), "mastodon");
    assert_eq!(receipt.remote_id.as_deref(), Some("8100"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://mastodon.example/@alice/8100")
    );
    assert_eq!(receipt.attempts, 1);
    assert!(receipt.error.is_none());
}

#[test]
fn failed_mastodon_receipt_keeps_static_error_and_retry_succeeds() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let failing_transport = FakeTransport::new(vec![json_response(
        401,
        json!({ "error": format!("invalid token {ACCESS_TOKEN}") }),
    )]);
    let failing = Arc::new(
        MastodonPublishAdapter::new(failing_transport, credentials())
            .expect("mastodon adapter"),
    );
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "mastodon-outbox-retry"), now)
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
    assert!(error.contains("credentials were rejected"));
    assert!(!error.contains(ACCESS_TOKEN));
    assert!(failed.remote_id.is_none() && failed.permalink.is_none());

    let retried = outbox.retry_failed(entry.receipt.source_id, Some("mastodon"), now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);

    let retry_transport = FakeTransport::new(vec![json_response(
        200,
        created_status_json("8101"),
    )]);
    let retry_adapter = Arc::new(
        MastodonPublishAdapter::new(retry_transport, credentials())
            .expect("mastodon adapter"),
    );
    runtime.block_on(async {
        let processed =
            process_due_entries(&mut outbox, &adapters(retry_adapter), now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let recovered = outbox
        .get(entry.receipt.id)
        .expect("recovered receipt")
        .receipt
        .clone();
    assert_eq!(recovered.status, PublishStatus::Published);
    assert_eq!(recovered.attempts, 2);
    assert_eq!(recovered.remote_id.as_deref(), Some("8101"));
    assert!(recovered.error.is_none());
}
