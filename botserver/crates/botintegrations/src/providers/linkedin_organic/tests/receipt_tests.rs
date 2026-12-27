use super::*;

use crate::providers::linkedin_organic::client::LinkedInClient;
use crate::providers::linkedin_organic::connection::LinkedInOrganicCredentials;
use crate::providers::linkedin_organic::publish::LinkedInOrganicPublishAdapter;
use crate::publishing::{
    process_due_entries, PublishAdapter, PublishError, PublishOutbox, PublishStatus,
};

fn member_credentials() -> LinkedInOrganicCredentials {
    LinkedInOrganicCredentials::from_parts(ACCESS_TOKEN, None, Some(MEMBER_ID), None, None)
        .expect("synthetic member credentials")
}

fn adapters(
    adapter: Arc<LinkedInOrganicPublishAdapter>,
) -> BTreeMap<String, Arc<dyn PublishAdapter>> {
    let mut map: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    map.insert("linkedin_organic".to_string(), adapter);
    map
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime")
}

#[test]
fn outbox_replay_is_idempotent_and_rejects_changed_content() {
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let req = request(MediaKind::Text, "linkedin-idem-1");
    let first = outbox.enqueue(req.clone(), now).expect("first enqueue");
    let replay = outbox.enqueue(req.clone(), now).expect("replay enqueue");
    assert_eq!(first.receipt.id, replay.receipt.id);
    assert_eq!(outbox.entries().len(), 1);
    assert_eq!(first.receipt.destination.as_str(), "linkedin_organic");
    let mut changed = req;
    changed.caption = Some("Different commentary".to_string());
    assert_eq!(
        outbox.enqueue(changed, now),
        Err(PublishError::IdempotencyConflict)
    );
}

#[test]
fn outbox_worker_records_linkedin_post_urn_and_permalink() {
    let transport = FakeTransport::new(vec![created_post_response()]);
    let adapter = Arc::new(LinkedInOrganicPublishAdapter::with_client(
        LinkedInClient::new(transport.clone()),
        member_credentials(),
    ));
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "linkedin-outbox-ok"), now)
        .expect("enqueue");
    runtime().block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters(adapter), now).await;
        assert_eq!(processed, vec![entry.receipt.id]);
    });
    let receipt = outbox
        .get(entry.receipt.id)
        .expect("receipt")
        .receipt
        .clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.destination.as_str(), "linkedin_organic");
    assert_eq!(
        receipt.remote_id.as_deref(),
        Some("urn:li:share:7400000000000000001")
    );
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://www.linkedin.com/feed/update/urn:li:share:7400000000000000001")
    );
    assert_eq!(receipt.attempts, 1);
}

#[test]
fn failed_linkedin_receipt_keeps_redacted_error_and_retry_succeeds() {
    let runtime = runtime();
    let failing_transport = FakeTransport::new(vec![json_response(
        403,
        json!({"message": "Not enough permissions to access: POST /rest/posts"}),
    )]);
    let failing = Arc::new(LinkedInOrganicPublishAdapter::with_client(
        LinkedInClient::new(failing_transport),
        member_credentials(),
    ));
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let entry = outbox
        .enqueue(request(MediaKind::Text, "linkedin-outbox-retry"), now)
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
    assert!(!error.contains(ACCESS_TOKEN));
    assert!(failed.remote_id.is_none() && failed.permalink.is_none());

    let retried = outbox.retry_failed(entry.receipt.source_id, Some("linkedin_organic"), now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);

    let retry_transport = FakeTransport::new(vec![created_post_response()]);
    let retry_adapter = Arc::new(LinkedInOrganicPublishAdapter::with_client(
        LinkedInClient::new(retry_transport),
        member_credentials(),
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
    assert_eq!(
        recovered.remote_id.as_deref(),
        Some("urn:li:share:7400000000000000001")
    );
    assert!(recovered.error.is_none());
}

#[test]
fn deterministic_fixture_produces_identical_outcomes_for_repeated_runs() {
    let runtime = runtime();
    let published = |key: &str| -> Result<String, String> {
        let transport = FakeTransport::new(vec![created_post_response()]);
        let client = LinkedInClient::new(transport);
        let adapter = LinkedInOrganicPublishAdapter::with_client(client, member_credentials());
        let req = request(MediaKind::Text, key);
        runtime
            .block_on(adapter.publish(&req))
            .map(|outcome| outcome.remote_id)
            .map_err(|error| error.to_string())
    };
    assert_eq!(
        published("linkedin-fixture-run-1"),
        published("linkedin-fixture-run-2")
    );
}
