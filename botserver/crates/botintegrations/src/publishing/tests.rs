//! Offline contract tests for the shared publishing contract (#4577).

use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::models::ConnectionRecord;

fn request(destination: &str, media: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4577),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse(destination).expect("valid destination"),
        media_kind: media,
        asset_url: Some("https://assets.invalid/image.png".to_string()),
        asset_bytes: None,
        caption: Some("fixture caption".to_string()),
        link: None,
        schedule_at: None,
        target_account: Some("acct-1".to_string()),
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

fn connection_record(provider: &str, status: &str) -> ConnectionRecord {
    ConnectionRecord {
        id: Uuid::from_u128(0x9001),
        provider_slug: provider.to_string(),
        display_name: "Workspace account".to_string(),
        auth_kind: "oauth2".to_string(),
        status: status.to_string(),
        granted_scopes: vec!["instagram_content_publish".to_string()],
        configuration: json!({
            "page_id": "page-1",
            "ig_user_id": "17841400000000000",
            "region": "us-east-1"
        }),
        vault_ref: None,
        vault_item_id: None,
        provider_account_id: Some("acct-42".to_string()),
        credential_version: 2,
        expires_at: None,
        last_refreshed_at: None,
        last_tested_at: None,
        last_test_status: Some("ready".to_string()),
        revoked_at: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn provider_ids_are_bounded_slugs() {
    assert_eq!(
        ProviderId::parse(" Instagram ").map(|id| id.to_string()),
        Err(PublishError::InvalidRequest(
            "provider id must use lowercase letters, digits, '_' or '-'".to_string()
        ))
    );
    assert!(ProviderId::parse("facebook_pages").is_ok());
    assert!(ProviderId::parse("bad/slug").is_err());
    assert!(ProviderId::parse("").is_err());
    let serialized = serde_json::to_string(&ProviderId::builtin("instagram"))
        .expect("provider id serializes");
    assert_eq!(serialized, "\"instagram\"");
}

#[test]
fn capability_matrix_exposes_social_publishing_providers() {
    let matrix = built_in_publishing_matrix();
    let instagram = matrix.capability("instagram").expect("instagram capability");
    assert!(!instagram.supports_text);
    assert!(instagram.supports_image && instagram.supports_video);
    assert_eq!(instagram.max_caption_chars, 2_200);
    assert!(instagram.async_publish);
    assert_eq!(instagram.auth_kind, "oauth2");
    assert!(instagram.token_refresh);
    assert!(instagram.scopes.contains(&"instagram_content_publish".to_string()));
    assert!(instagram.account_selection.contains(&"page".to_string()));
    let double = matrix
        .capability("deterministic")
        .expect("deterministic double capability");
    assert!(!double.requires_connection);
    assert!(double.is_offline_double());
    let response = publishing_capabilities_response();
    assert_eq!(response.contract_version, 1);
    assert!(response.providers.len() >= 8);
    assert!(response.media_kinds.contains(&"video".to_string()));
}

#[test]
fn unsupported_media_fails_explicitly() {
    let matrix = built_in_publishing_matrix();
    let error = validate_request(
        &matrix,
        &request("instagram", MediaKind::Text, "k1"),
    )
    .expect_err("instagram rejects text-only posts");
    assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
    assert_eq!(error.code(), "unsupported_media");
    assert!(error.to_string().contains("instagram"));
    let mut bluesky_video = request("bluesky", MediaKind::Video, "k2");
    bluesky_video.asset_url = Some("https://assets.invalid/reel.mp4".to_string());
    let capability = validate_request(&matrix, &bluesky_video)
        .expect("bluesky accepts video posts through the AT Protocol job flow");
    assert_eq!(capability.provider_id.to_string(), "bluesky");
    assert!(capability.async_publish);
    assert_eq!(capability.max_image_bytes, 1_000_000);
    assert_eq!(capability.max_video_duration_secs, 180);
    let mut bluesky_image = request("bluesky", MediaKind::Image, "k2b");
    bluesky_image.asset_bytes = Some(vec![0; 1_000_001]);
    bluesky_image.asset_url = None;
    assert_eq!(
        validate_request(&matrix, &bluesky_image),
        Err(PublishError::AssetTooLarge { limit: 1_000_000 })
    );
}

#[test]
fn request_limits_assets_links_and_targets_are_validated() {
    let matrix = built_in_publishing_matrix();
    let mut too_large = request("deterministic", MediaKind::Image, "k3");
    too_large.asset_bytes = Some(vec![0; 4_097]);
    too_large.asset_url = None;
    assert!(matches!(
        validate_request(&matrix, &too_large),
        Err(PublishError::AssetTooLarge { .. })
    ));
    let mut long_caption = request("deterministic", MediaKind::Image, "k4");
    long_caption.caption = Some("x".repeat(121));
    assert!(matches!(
        validate_request(&matrix, &long_caption),
        Err(PublishError::CaptionTooLong { .. })
    ));
    let mut missing = request("deterministic", MediaKind::Image, "k5");
    missing.asset_url = None;
    assert_eq!(
        validate_request(&matrix, &missing),
        Err(PublishError::MissingAsset)
    );
    let mut missing_link = request("deterministic", MediaKind::Link, "k6");
    missing_link.link = None;
    assert_eq!(
        validate_request(&matrix, &missing_link),
        Err(PublishError::MissingAsset)
    );
    let mut bad_url = request("deterministic", MediaKind::Image, "k7");
    bad_url.asset_url = Some("javascript:alert(1)".to_string());
    assert!(matches!(
        validate_request(&matrix, &bad_url),
        Err(PublishError::InvalidRequest(_))
    ));
    let mut empty_key = request("deterministic", MediaKind::Image, "   ");
    empty_key.idempotency_key = "   ".to_string();
    assert_eq!(
        validate_request(&matrix, &empty_key),
        Err(PublishError::MissingIdempotencyKey)
    );
    let mut target = request("deterministic", MediaKind::Image, "k8");
    target.target_account = Some("bad\nvalue".to_string());
    assert!(matches!(
        validate_request(&matrix, &target),
        Err(PublishError::InvalidRequest(_))
    ));
}

#[test]
fn metadata_rejects_credentials_and_secret_like_keys() {
    let matrix = built_in_publishing_matrix();
    for key in ["access_token", "client_secret", "password", "api_key", "cookie"] {
        let mut req = request("deterministic", MediaKind::Image, "meta-1");
        req.metadata.insert(key.to_string(), "value".to_string());
        let error = validate_request(&matrix, &req).expect_err("secret-ish metadata rejected");
        assert!(matches!(error, PublishError::InvalidRequest(_)), "{key}");
    }
    let mut safe = request("deterministic", MediaKind::Image, "meta-2");
    safe.metadata.insert("campaign_id".to_string(), "c-1".to_string());
    safe.metadata.insert("locale".to_string(), "pt-BR".to_string());
    assert!(validate_request(&matrix, &safe).is_ok());
}

#[test]
fn unknown_provider_fails_closed_before_any_provider_call() {
    let matrix = built_in_publishing_matrix();
    let error = validate_request(
        &matrix,
        &request("snapchat", MediaKind::Text, "unknown-1"),
    )
    .expect_err("unregistered destination is rejected");
    assert_eq!(
        error,
        PublishError::UnknownProvider("snapchat".to_string())
    );
    assert_eq!(error.code(), "unknown_provider");
    let mut double = DeterministicPublishDouble::new(matrix);
    assert_eq!(
        double.publish(request("snapchat", MediaKind::Text, "unknown-2")),
        Err(PublishError::UnknownProvider("snapchat".to_string()))
    );
    assert_eq!(double.calls(), 0);
    assert!(double.receipts().is_empty());
}

#[test]
fn outbox_replays_idempotent_enqueue_and_rejects_changed_content() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let req = request("instagram", MediaKind::Image, "same-key");
    let first = outbox.enqueue(req.clone(), now).expect("enqueue");
    let second = outbox.enqueue(req.clone(), now).expect("replay");
    assert_eq!(first.receipt.id, second.receipt.id);
    assert_eq!(outbox.entries().len(), 1);
    let mut rescheduled = req.clone();
    rescheduled.schedule_at = Some(now + Duration::minutes(1));
    assert_eq!(outbox.enqueue(rescheduled, now), Err(PublishError::IdempotencyConflict));
    let mut localized = req.clone();
    localized.metadata.insert("locale".into(), "de".into());
    assert_eq!(outbox.enqueue(localized, now), Err(PublishError::IdempotencyConflict));
    let mut changed = req;
    changed.caption = Some("different content".to_string());
    assert_eq!(
        outbox.enqueue(changed, now),
        Err(PublishError::IdempotencyConflict)
    );
}

#[test]
fn retry_only_requeues_failed_destinations() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let source = Uuid::from_u128(0x4577);
    let failed = outbox
        .enqueue(
            request("deterministic-flaky", MediaKind::Image, "retry-fail"),
            now,
        )
        .expect("enqueue failed target");
    let published = outbox
        .enqueue(
            request("deterministic", MediaKind::Image, "retry-ok"),
            now,
        )
        .expect("enqueue published target");
    for entry in [&failed, &published] {
        outbox.begin_attempt(entry.receipt.id, now).expect("attempt");
    }
    outbox
        .fail(failed.receipt.id, "simulated provider failure".to_string(), now)
        .expect("fail");
    outbox
        .complete(
            published.receipt.id,
            "remote-1".to_string(),
            Some("https://remote.invalid/1".to_string()),
            now,
        )
        .expect("complete");
    let retried = outbox.retry_failed(source, None, now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.id, failed.receipt.id);
    assert_eq!(retried[0].receipt.status, PublishStatus::Queued);
    assert_eq!(retried[0].receipt.attempts, 1);
    let still_published = outbox.get(published.receipt.id).expect("published entry");
    assert_eq!(still_published.receipt.status, PublishStatus::Published);
    assert_eq!(still_published.receipt.attempts, 1);
    assert!(outbox.retry_entry(published.receipt.id, now).is_err());
}

#[test]
fn scheduled_and_due_entries_respect_schedule_time() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let mut future = request("instagram", MediaKind::Image, "future");
    future.schedule_at = Some(now + Duration::minutes(30));
    let scheduled = outbox.enqueue(future, now).expect("schedule");
    let immediate = outbox
        .enqueue(request("instagram", MediaKind::Image, "now"), now)
        .expect("immediate");
    assert_eq!(outbox.due(now).len(), 1);
    assert_eq!(outbox.due(now)[0].receipt.id, immediate.receipt.id);
    let later = outbox.due(now + Duration::hours(1));
    assert_eq!(later.len(), 2);
    assert!(later.iter().any(|entry| entry.receipt.id == scheduled.receipt.id));
}

#[test]
fn once_failed_double_retries_and_completes_without_touching_siblings() {
    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    double.fail_once_destination("deterministic-flaky");
    let mut flaky = request("deterministic-flaky", MediaKind::Image, "flaky-1");
    flaky.source_id = Uuid::from_u128(1);
    let first = double.publish(flaky.clone()).expect("first attempt");
    assert_eq!(first.status, PublishStatus::Failed);
    assert_eq!(first.attempts, 1);
    let sibling = double
        .publish(request("deterministic", MediaKind::Image, "sibling-1"))
        .expect("sibling succeeds");
    assert_eq!(sibling.status, PublishStatus::Published);
    let calls_before = double.calls();
    let second = double.publish(flaky.clone()).expect("retry succeeds");
    assert_eq!(second.status, PublishStatus::Published);
    assert_eq!(second.id, first.id);
    assert_eq!(second.attempts, 2);
    assert_eq!(double.calls(), calls_before + 1);
    let replay = double.publish(flaky).expect("replay");
    assert_eq!(replay.id, second.id);
    assert_eq!(double.calls(), calls_before + 1);
}

#[test]
fn duplicate_idempotency_key_prevents_duplicate_external_posts() {
    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    let req = request("deterministic", MediaKind::Image, "same-key");
    let first = double.publish(req.clone()).expect("first publish");
    let second = double.publish(req).expect("replay publish");
    assert_eq!(first.id, second.id);
    assert_eq!(double.calls(), 1);
}

#[test]
fn deterministic_adapter_satisfies_the_adapter_contract() {
    let adapter =
        DeterministicPublishAdapter::new(built_in_publishing_matrix(), "deterministic");
    assert_eq!(adapter.provider(), "deterministic");
}

#[test]
fn connection_health_and_reconnect_flags_are_derived_from_records() {
    let now = Utc::now();
    assert_eq!(
        compute_health("active", None, Some("ready"), now),
        ConnectionHealth::Healthy
    );
    assert_eq!(
        compute_health("active", None, None, now),
        ConnectionHealth::Unverified
    );
    assert_eq!(
        compute_health("active", None, Some("failed"), now),
        ConnectionHealth::Error
    );
    assert_eq!(
        compute_health("active", Some(now + Duration::hours(1)), Some("ready"), now),
        ConnectionHealth::ExpiringSoon
    );
    assert_eq!(
        compute_health("active", Some(now - Duration::hours(1)), Some("ready"), now),
        ConnectionHealth::Expired
    );
    assert_eq!(
        compute_health("revoked", None, Some("ready"), now),
        ConnectionHealth::Revoked
    );

    let matrix = built_in_publishing_matrix();
    let mut record = connection_record("instagram", "expired");
    record.expires_at = Some(now - Duration::hours(1));
    let connection = from_connection_record(record, &matrix, now).expect("publishing connection");
    assert_eq!(connection.health, ConnectionHealth::Expired);
    assert!(connection.reconnect_required);
    assert!(connection.reconnect_supported);
    assert!(!connection.can_publish);
    assert_eq!(connection.target.account_id.as_deref(), Some("17841400000000000"));
    assert_eq!(connection.target.page_id.as_deref(), Some("page-1"));
    assert_eq!(connection.selected_target, "account:17841400000000000 · page:page-1");
    let capability = connection.capability.expect("capability snapshot");
    assert_eq!(capability.provider_id.to_string(), "instagram");
}

#[test]
fn connection_serialization_never_exposes_secrets_or_vault_paths() {
    let now = Utc::now();
    let matrix = built_in_publishing_matrix();
    let mut record = connection_record("instagram", "active");
    record.configuration["access_token"] = json!("synthetic-private-value");
    record.configuration["vault_path"] = json!("synthetic-private-path");
    record.vault_item_id = Some(Uuid::from_u128(0x4540));
    let connection = from_connection_record(record, &matrix, now).expect("connection");
    let mut view = serde_json::to_value(&connection).expect("serialize connection");
    // The capability is public metadata. Check its type before excluding
    // this one field from the credential scan.
    let capability = view["capability"].as_object_mut().expect("capability");
    assert!(capability.remove("token_refresh").is_some_and(|flag| flag.is_boolean()));
    let serialized = view.to_string();
    assert!(!serialized.contains("synthetic-private"));
    assert!(!serialized.contains("vault_item_id"));
    assert!(!serialized.contains("vault_path"));
    assert!(!serialized.contains("secret"));
    assert!(!serialized.contains("token"));
    assert!(!serialized.contains("region"));
    assert!(serialized.contains("healthy"));
    assert!(serialized.contains("instagram_content_publish"));
}

#[test]
fn non_publishing_connections_are_filtered_out() {
    let now = Utc::now();
    let matrix = built_in_publishing_matrix();
    let records = vec![
        connection_record("instagram", "active"),
        connection_record("github", "active"),
    ];
    let mapped = publishing_connections(records, &matrix, now);
    assert_eq!(mapped.len(), 1);
    assert_eq!(mapped[0].provider.to_string(), "instagram");
}

#[test]
fn receipt_event_payload_drops_binary_assets_and_hydrates_entries() {
    let now = Utc::now();
    let mut req = request("instagram", MediaKind::Image, "payload-1");
    req.asset_bytes = Some(vec![1, 2, 3, 4]);
    let mut entry = PublishOutbox::new().enqueue(req.clone(), now).expect("enqueue");
    entry.receipt.connection_id = Some(Uuid::from_u128(0x88));
    let payload = receipt_event_payload(&entry).expect("payload");
    assert_eq!(payload["receipt"]["status"], "queued");
    assert_eq!(payload["receipt"]["idempotency_key"], "payload-1");
    assert_eq!(payload["request"]["destination"], "instagram");
    assert!(payload["request"]["asset_bytes"].is_null());
    let rendered = payload.to_string();
    assert!(!rendered.contains("1,2,3,4"));
    entry.request = serde_json::from_value(payload["request"].clone()).expect("snapshot");
    assert!(entry.matches_replay(&req));
    req.asset_bytes = Some(vec![4, 3, 2, 1]);
    assert!(!entry.matches_replay(&req));
}

#[test]
fn scheduled_flaky_double_waits_then_retries_once_after_reload() {
    let now = Utc::now();
    let due = now + Duration::minutes(5);
    let mut req = request("deterministic-flaky", MediaKind::Image, "scheduled");
    req.schedule_at = Some(due);
    let mut outbox = PublishOutbox::new();
    let id = outbox.enqueue(req, now).expect("enqueue").id();
    assert!(!outbox.run_due_double(id, now).expect("future"));
    assert_eq!(outbox.get(id).expect("queued").receipt.attempts, 0);
    assert!(outbox.run_due_double(id, due).expect("due"));
    let failed = outbox.get(id).expect("failed").clone();
    assert_eq!(failed.receipt.status, PublishStatus::Failed);
    let mut restored = PublishOutbox::new();
    restored.hydrate(failed);
    restored.retry_entry(id, due).expect("retry");
    assert!(restored.run_due_double(id, due).expect("second attempt"));
    assert!(!restored.run_due_double(id, due).expect("already published"));
    let receipt = &restored.get(id).expect("published").receipt;
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.attempts, 2);
}

#[test]
fn always_failing_double_counts_retries_and_never_pretends_to_publish() {
    let mut double = DeterministicPublishDouble::new(built_in_publishing_matrix());
    double.fail_destination("deterministic");
    let req = request("deterministic", MediaKind::Image, "always-fails");
    let first = double.publish(req.clone()).expect("first attempt");
    assert_eq!(first.status, PublishStatus::Failed);
    assert_eq!(first.attempts, 1);
    assert_eq!(double.calls(), 1);
    let second = double.publish(req.clone()).expect("retry attempt");
    assert_eq!(second.status, PublishStatus::Failed);
    assert_eq!(second.id, first.id);
    assert_eq!(second.attempts, 2);
    assert_eq!(double.calls(), 2);
    assert_eq!(double.receipts().len(), 1);
    // Changing the content under the same key still fails closed while the
    // receipt is failed, before any new provider attempt is counted.
    let mut changed = req.clone();
    changed.caption = Some("different caption".to_string());
    assert_eq!(double.publish(changed), Err(PublishError::IdempotencyConflict));
    assert_eq!(double.calls(), 2);
    double.clear_failures();
    let recovered = double.publish(req.clone()).expect("recovered attempt");
    assert_eq!(recovered.status, PublishStatus::Published);
    assert_eq!(recovered.attempts, 3);
    assert_eq!(recovered.id, first.id);
    assert!(recovered.error.is_none());
    let replay = double.publish(req).expect("replay after success");
    assert_eq!(replay.attempts, 3);
    assert_eq!(double.calls(), 3);
}

#[test]
fn idempotency_keys_are_scoped_per_destination_and_source() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let source_a = Uuid::from_u128(0x101);
    let source_b = Uuid::from_u128(0x202);
    let mut instagram = request("instagram", MediaKind::Image, "shared-key");
    instagram.source_id = source_a;
    let mut bluesky = request("bluesky", MediaKind::Image, "shared-key");
    bluesky.source_id = source_a;
    let mut other_source = request("instagram", MediaKind::Image, "shared-key");
    other_source.source_id = source_b;
    let first = outbox.enqueue(instagram.clone(), now).expect("instagram");
    let second = outbox.enqueue(bluesky.clone(), now).expect("bluesky");
    let third = outbox.enqueue(other_source.clone(), now).expect("other source");
    assert_ne!(first.receipt.id, second.receipt.id);
    assert_ne!(first.receipt.id, third.receipt.id);
    assert_eq!(outbox.entries().len(), 3);
    assert_eq!(
        outbox.enqueue(instagram.clone(), now).expect("replay").receipt.id,
        first.receipt.id
    );
    assert_eq!(
        outbox.find_by_idempotency(source_a, "shared-key", "instagram")
            .expect("scoped lookup")
            .receipt
            .id,
        first.receipt.id
    );
    assert_eq!(
        outbox.find_by_idempotency(source_b, "shared-key", "bluesky"),
        None
    );
    assert_eq!(outbox.list_for_source(source_a).len(), 2);
    assert_eq!(outbox.list_for_source(source_b).len(), 1);
}

#[test]
fn failed_receipt_retry_rejects_changed_content_and_keeps_attempt_history() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let original = request("instagram", MediaKind::Image, "retry-content");
    let entry = outbox.enqueue(original.clone(), now).expect("enqueue");
    outbox.begin_attempt(entry.receipt.id, now).expect("attempt");
    outbox
        .fail(entry.receipt.id, "simulated provider failure".to_string(), now)
        .expect("fail");
    let mut changed = original.clone();
    changed.caption = Some("edited after failure".to_string());
    assert_eq!(
        outbox.enqueue(changed, now),
        Err(PublishError::IdempotencyConflict)
    );
    let retried = outbox.retry_entry(entry.receipt.id, now).expect("retry");
    assert_eq!(retried.receipt.status, PublishStatus::Queued);
    assert_eq!(retried.receipt.attempts, 1);
    assert_eq!(retried.receipt.error, None);
    assert_eq!(retried.attempt_history.len(), 1);
    assert_eq!(retried.attempt_history[0].status, PublishStatus::Failed);
    // Replaying the exact original after retry returns the queued entry.
    let replay = outbox.enqueue(original, now).expect("replay queued");
    assert_eq!(replay.receipt.id, entry.receipt.id);
    assert_eq!(replay.receipt.status, PublishStatus::Queued);
    assert_eq!(outbox.entries().len(), 1);
    // A failed retry increments attempts and appends another attempt record.
    outbox
        .begin_attempt(entry.receipt.id, now)
        .expect("second attempt");
    let failed_again = outbox
        .fail(entry.receipt.id, "still failing".to_string(), now)
        .expect("fail again");
    assert_eq!(failed_again.receipt.attempts, 2);
    assert_eq!(failed_again.attempt_history.len(), 2);
    assert_eq!(
        failed_again.attempt_history.last().expect("last attempt").attempt,
        2
    );
}

#[test]
fn retry_failed_is_scoped_to_source_and_optional_destination() {
    let now = Utc::now();
    let mut outbox = PublishOutbox::new();
    let source = Uuid::from_u128(0x303);
    let other_source = Uuid::from_u128(0x404);
    let mut first_req = request("instagram", MediaKind::Image, "scope-1");
    first_req.source_id = source;
    let mut second_req = request("bluesky", MediaKind::Image, "scope-2");
    second_req.source_id = source;
    let mut other_req = request("instagram", MediaKind::Image, "scope-3");
    other_req.source_id = other_source;
    let mut ids = Vec::new();
    for req in [first_req, second_req, other_req] {
        let entry = outbox.enqueue(req, now).expect("enqueue");
        outbox.begin_attempt(entry.receipt.id, now).expect("attempt");
        outbox
            .fail(entry.receipt.id, "simulated provider failure".to_string(), now)
            .expect("fail");
        ids.push(entry.receipt.id);
    }
    let retried = outbox.retry_failed(source, Some("bluesky"), now);
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].receipt.id, ids[1]);
    assert_eq!(
        outbox.get(ids[0]).expect("instagram still failed").receipt.status,
        PublishStatus::Failed
    );
    assert_eq!(
        outbox.get(ids[2]).expect("other source still failed").receipt.status,
        PublishStatus::Failed
    );
}
