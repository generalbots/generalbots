use super::*;
use crate::providers::threads::publish::ThreadsPublishAdapter;
use crate::providers::threads::ThreadsCredentials;
use crate::publishing::{
    process_due_entries, MediaKind, PublishAdapter, PublishOutbox, PublishStatus,
};

#[test]
fn outbox_worker_records_threads_remote_id_permalink_and_failure_receipt() {
    let runtime = runtime();
    let credentials = ThreadsCredentials::from_parts(
        Some(ACCESS_TOKEN),
        None,
        Some(ACCOUNT_ID),
        Some(USERNAME),
    )
    .expect("synthetic threads credentials");
    let (provider, _) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-outbox" })),
        json_response(200, json!({ "id": "post-outbox" })),
    ]);
    let adapter = Arc::new(ThreadsPublishAdapter::with_provider(provider, credentials.clone()));
    let mut adapters: std::collections::BTreeMap<String, Arc<dyn PublishAdapter>> =
        std::collections::BTreeMap::new();
    adapters.insert("threads".to_string(), adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "threads-outbox-ok"), now)
        .expect("enqueue");
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let receipt = outbox.get(entry.receipt.id).expect("receipt").receipt.clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.remote_id.as_deref(), Some("post-outbox"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://www.threads.net/@alice.threads/post/post-outbox")
    );
    assert_eq!(receipt.attempts, 1);

    let (failing_provider, _) = fixture_provider(vec![json_response(
        401,
        json!({ "error": { "message": "Invalid OAuth access token" } }),
    )]);
    let failing = Arc::new(ThreadsPublishAdapter::with_provider(
        failing_provider,
        credentials,
    ));
    let mut failing_adapters: std::collections::BTreeMap<String, Arc<dyn PublishAdapter>> =
        std::collections::BTreeMap::new();
    failing_adapters.insert("threads".to_string(), failing);
    let failed_entry = outbox
        .enqueue(request(MediaKind::Text, "threads-outbox-fail"), now)
        .expect("enqueue failed");
    runtime.block_on(async {
        process_due_entries(&mut outbox, &failing_adapters, now).await;
    });
    let failed_receipt = outbox
        .get(failed_entry.receipt.id)
        .expect("failed receipt")
        .receipt
        .clone();
    assert_eq!(failed_receipt.status, PublishStatus::Failed);
    let error = failed_receipt.error.unwrap_or_default();
    assert!(error.contains("credentials were rejected"));
    assert!(!error.contains(ACCESS_TOKEN));

    let retried = outbox.retry_failed(failed_receipt.source_id, None, now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.id, failed_receipt.id);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);
    let published = outbox
        .get(entry.receipt.id)
        .expect("published receipt")
        .receipt
        .clone();
    assert_eq!(published.status, PublishStatus::Published);
}
