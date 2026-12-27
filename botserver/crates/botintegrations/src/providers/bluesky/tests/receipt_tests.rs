use super::*;

#[test]
fn outbox_worker_records_bluesky_uri_permalink_and_failure_receipt() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![session_response(), created_response()]);
    let adapter = Arc::new(BlueskyPublishAdapter::new(transport, credentials()));
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    adapters.insert("bluesky".to_string(), adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Link, "outbox-ok"), now)
        .expect("enqueue");
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let receipt = outbox.get(entry.receipt.id).expect("receipt").receipt.clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.remote_id.as_deref(), Some("at://did:plc:test/app.bsky.feed.post/rkey1"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://bsky.app/profile/alice.bsky.social/post/rkey1")
    );
    assert_eq!(
        permalink_for("at://did:plc:test/app.bsky.feed.post/rkey1", "alice.bsky.social"),
        receipt.permalink
    );

    let failing = FakeTransport::new(vec![status_response(401, json!({"error": "bad"}))]);
    let adapter = Arc::new(BlueskyPublishAdapter::new(failing, credentials()));
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    adapters.insert("bluesky".to_string(), adapter);
    let failed_entry = outbox
        .enqueue(request(MediaKind::Text, "outbox-fail"), now)
        .expect("enqueue failed");
    runtime.block_on(async {
        process_due_entries(&mut outbox, &adapters, now).await;
    });
    let failed_receipt = outbox.get(failed_entry.receipt.id).expect("failed receipt").receipt.clone();
    assert_eq!(failed_receipt.status, PublishStatus::Failed);
    let error = failed_receipt.error.unwrap_or_default();
    assert!(error.contains("session rejected"));
    assert!(!error.contains("app-password-123"));
}
