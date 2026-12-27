//! External contract test pinning the public surface of
//! `botintegrations::publishing` for destination adapter authors (#4577).

use std::collections::BTreeMap;
use std::sync::Arc;

use botintegrations::publishing::{
    built_in_publishing_matrix, process_due_entries, publishing_capabilities_response,
    validate_request, DeterministicPublishAdapter, DeterministicPublishDouble, MediaKind,
    ProviderId, PublishError, PublishOutbox, PublishRequest, PublishStatus,
};
use chrono::Utc;
use uuid::Uuid;

fn request(destination: &str, media: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4577),
        source_kind: "video_asset".to_string(),
        destination: ProviderId::parse(destination).expect("destination id"),
        media_kind: media,
        asset_url: Some("https://assets.invalid/reel.mp4".to_string()),
        asset_bytes: None,
        caption: Some("fixture".to_string()),
        link: None,
        schedule_at: None,
        target_account: Some("channel-1".to_string()),
        target_page: None,
        target_channel: Some("ch-1".to_string()),
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

#[test]
fn bluesky_adapter_is_public_for_destination_authors() {
    let credentials = botintegrations::publishing::BlueskyCredentials {
        identifier: "alice.bsky.social".to_string(),
        app_password: "synthetic-app-password".to_string(),
    };
    let transport = Arc::new(botintegrations::publishing::RestAtpTransport);
    let adapter = botintegrations::publishing::BlueskyPublishAdapter::new(transport, credentials);
    assert_eq!(adapter.provider(), "bluesky");
    let capability = built_in_publishing_matrix()
        .capability("bluesky")
        .cloned()
        .expect("bluesky capability");
    assert!(capability.supports_video && capability.async_publish);
}

#[test]
fn capability_matrix_and_contract_version_are_public() {
    let response = publishing_capabilities_response();
    assert_eq!(response.contract_version, 1);
    let matrix = built_in_publishing_matrix();
    assert!(matrix.contains("instagram"));
    assert!(matrix.contains("deterministic-flaky"));
    assert_eq!(
        validate_request(&matrix, &request("deterministic-flaky", MediaKind::Image, "k"))
            .map(|cap| cap.provider_id.to_string()),
        Ok("deterministic-flaky".to_string())
    );
    let error = validate_request(&matrix, &request("instagram", MediaKind::Text, "k2"))
        .expect_err("unsupported media");
    assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
}

#[test]
fn outbox_and_double_are_public_for_adapter_tests() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let mut req = request("deterministic-flaky", MediaKind::Image, "public-key");
    req.asset_url = Some("https://assets.invalid/image.png".to_string());
    let entry = outbox.enqueue(req.clone(), now).expect("enqueue");
    outbox.begin_attempt(entry.receipt.id, now).expect("attempt");
    outbox
        .fail(entry.receipt.id, "simulated provider failure".to_string(), now)
        .expect("fail");
    let retried = outbox.retry_failed(req.source_id, None, now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);

    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    double.fail_once_destination("deterministic-flaky");
    let first = double.publish(req.clone()).expect("first attempt");
    assert_eq!(first.status, PublishStatus::Failed);
    let second = double.publish(req).expect("retry");
    assert_eq!(second.status, PublishStatus::Published);
    assert_eq!(second.attempts, 2);
}

#[test]
fn worker_processes_due_entries_and_retries_only_failed_destinations() {
    let now = Utc::now();
    let matrix = built_in_publishing_matrix();
    let healthy = Arc::new(DeterministicPublishAdapter::new(
        matrix.clone(),
        "deterministic",
    ));
    let flaky = Arc::new(DeterministicPublishAdapter::new(
        matrix.clone(),
        "deterministic-flaky",
    ));
    flaky.fail_once("deterministic-flaky");
    let mut adapters: BTreeMap<String, Arc<dyn botintegrations::publishing::PublishAdapter>> =
        BTreeMap::new();
    adapters.insert("deterministic".to_string(), healthy.clone());
    adapters.insert("deterministic-flaky".to_string(), flaky.clone());

    let mut outbox = PublishOutbox::new();
    let source = Uuid::from_u128(0x5001);
    let mut flaky_req = request("deterministic-flaky", MediaKind::Image, "worker-flaky");
    flaky_req.asset_url = Some("https://assets.invalid/image.png".to_string());
    flaky_req.source_id = source;
    let failing = outbox.enqueue(flaky_req, now).expect("enqueue flaky");
    let mut ok_req = request("deterministic", MediaKind::Image, "worker-ok");
    ok_req.asset_url = Some("https://assets.invalid/image.png".to_string());
    ok_req.source_id = source;
    let ok = outbox.enqueue(ok_req, now).expect("enqueue healthy");
    assert_eq!(ok.receipt.source_id, failing.receipt.source_id);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let first = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(first.len(), 2);
    });
    let flaky_receipt = outbox.get(failing.receipt.id).expect("flaky entry");
    assert_eq!(flaky_receipt.receipt.status, PublishStatus::Failed);
    assert_eq!(flaky_receipt.receipt.attempts, 1);
    let ok_receipt = outbox.get(ok.receipt.id).expect("healthy entry");
    assert_eq!(ok_receipt.receipt.status, PublishStatus::Published);
    assert_eq!(ok_receipt.receipt.attempts, 1);

    let retried = outbox.retry_failed(failing.receipt.source_id, None, now);
    assert_eq!(retried.len(), 1);
    runtime.block_on(async {
        let second = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(second, vec![failing.receipt.id]);
    });
    let recovered = outbox.get(failing.receipt.id).expect("recovered entry");
    assert_eq!(recovered.receipt.status, PublishStatus::Published);
    assert_eq!(recovered.receipt.attempts, 2);
    let untouched = outbox.get(ok.receipt.id).expect("healthy entry");
    assert_eq!(untouched.receipt.attempts, 1);
}
