//! External contract test pinning the public surface of
//! `botintegrations::publishing` for destination adapter authors (#4577).

use std::collections::BTreeMap;
use std::sync::Arc;

use botintegrations::publishing::{
    built_in_publishing_matrix, process_due_entries, publishing_capabilities_response,
    validate_request, DeterministicPublishAdapter, DeterministicPublishDouble, MediaKind,
    ProviderId, PublishAdapter, PublishError, PublishOutbox, PublishRequest, PublishStatus,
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

#[test]
fn only_an_exact_request_can_replay_or_retry_a_receipt() {
    let original = request("deterministic", MediaKind::Image, "exact");
    let changes: &[fn(&mut PublishRequest)] = &[
        |r| r.source_id = Uuid::from_u128(22),
        |r| r.source_kind = "social_post".into(),
        |r| r.destination = ProviderId::parse("deterministic-flaky").expect("provider"),
        |r| r.media_kind = MediaKind::Video,
        |r| r.asset_url = Some("https://assets.invalid/second.png".into()),
        |r| r.asset_bytes = Some(vec![1, 2, 3]),
        |r| r.caption = Some("edited".into()),
        |r| r.link = Some("https://example.invalid/post".into()),
        |r| r.schedule_at = Some(chrono::DateTime::UNIX_EPOCH),
        |r| r.target_account = Some("another-account".into()),
        |r| r.target_page = Some("another-page".into()),
        |r| r.target_channel = Some("another-channel".into()),
        |r| { r.metadata.insert("locale".into(), "de".into()); },
    ];
    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    double.fail_once_destination("deterministic");
    for expected in [PublishStatus::Failed, PublishStatus::Published] {
        let receipt = double.publish(original.clone()).expect("publish");
        assert_eq!(receipt.status, expected);
        let calls = double.calls();
        for change in changes {
            let mut changed = original.clone();
            change(&mut changed);
            assert_eq!(double.publish(changed), Err(PublishError::IdempotencyConflict));
            assert_eq!(double.calls(), calls);
            assert_eq!(double.receipt("exact"), Some(&receipt));
        }
    }
    let replay = double.publish(original).expect("replay");
    assert_eq!(replay.attempts, 2);
    assert_eq!(double.calls(), 2);
    assert_eq!(double.receipts(), vec![replay]);
}

#[test]
fn empty_media_and_unsupported_formats_never_reach_the_provider() {
    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    let mut image = request("deterministic", MediaKind::Image, "empty");
    image.asset_url = Some("  ".into());
    image.asset_bytes = Some(Vec::new());
    assert_eq!(double.publish(image), Err(PublishError::MissingAsset));
    let mut link = request("deterministic", MediaKind::Link, "blank");
    link.link = Some(" ".into());
    assert_eq!(double.publish(link), Err(PublishError::MissingAsset));
    assert!(matches!(
        double.publish(request("reddit", MediaKind::Video, "unsupported")),
        Err(PublishError::UnsupportedMedia { media_kind: MediaKind::Video, .. })
    ));
    assert_eq!(double.calls(), 0);
    assert!(double.receipts().is_empty());
}

#[test]
fn typed_adapter_rejects_a_misrouted_destination_before_claiming_the_key() {
    let adapter: &dyn PublishAdapter = &DeterministicPublishAdapter::new(
        built_in_publishing_matrix(),
        "deterministic",
    );
    let runtime = tokio::runtime::Builder::new_current_thread().build().expect("runtime");
    let mut req = request("deterministic-flaky", MediaKind::Image, "route");
    assert!(matches!(
        runtime.block_on(adapter.publish(&req)),
        Err(PublishError::InvalidRequest(_))
    ));
    req.destination = ProviderId::parse(adapter.provider()).expect("provider");
    let result = runtime.block_on(adapter.publish(&req)).expect("correct provider");
    assert_eq!(result.remote_id, "double:route");
    assert_eq!(runtime.block_on(adapter.publish(&req)), Ok(result));
}

#[test]
fn fixed_clock_receipts_are_reproducible_across_independent_doubles() {
    let start = chrono::DateTime::from_timestamp(1_767_225_600, 0).expect("fixture time");
    let retry_at = start + chrono::Duration::seconds(30);
    let mut req = request("deterministic-flaky", MediaKind::Image, "fixture-4577");
    req.asset_url = None;
    req.asset_bytes = Some(vec![1, 2, 3]);
    let run = || {
        let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
        double.fail_once_destination("deterministic-flaky");
        let failed = double.publish_at(req.clone(), start).expect("first attempt");
        let success = double.publish_at(req.clone(), retry_at).expect("retry");
        assert_eq!(failed.status, PublishStatus::Failed);
        assert_eq!(success.status, PublishStatus::Published);
        assert_eq!(failed.id, success.id);
        assert_eq!(success.attempts, 2);
        assert_eq!(success.created_at, start);
        assert_eq!(success.updated_at, retry_at);
        assert!(success.error.is_none());
        assert_eq!(success.remote_id.as_deref(), Some("double:fixture-4577"));
        let json = serde_json::to_value(&success).expect("receipt JSON");
        assert!(json.get("asset_bytes").is_none());
        assert!(!format!("{double:?}").contains("asset_bytes"));
        (failed, success)
    };
    assert_eq!(run(), run());
}
