//! Offline publishing/outbox/action tests for Google Business Profile.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{
    client, credentials, fixture, json_response, publish_request, FakeTransport, ACCOUNT_ID,
    LOCATION_ID, PROVIDER_ID, TOKEN,
};
use crate::providers::google_business_profile::actions::{
    GoogleBusinessProfileAdapter, GOOGLE_BUSINESS_PROFILE_IMPLEMENTED_ACTIONS,
};
use crate::providers::google_business_profile::limits::MAX_IMAGE_BYTES;
use crate::providers::google_business_profile::publish::{
    build_local_post_payload, GoogleBusinessProfilePublishAdapter,
};
use crate::providers::ProviderAdapter;
use crate::publishing::{
    process_due_entries, MediaKind, PublishAdapter, PublishError, PublishOutbox, PublishStatus,
};

#[test]
fn publish_text_with_cta_and_photo_records_remote_id_and_permalink() {
    let data = fixture();
    let transport = FakeTransport::new(vec![json_response(200, data["local_post"].clone())]);
    let adapter = GoogleBusinessProfilePublishAdapter::new(client(transport.clone()), credentials());
    assert_eq!(adapter.provider(), PROVIDER_ID);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let mut request = publish_request(MediaKind::Text, "fixture-text-cta");
    request.link = Some("https://example.invalid/fixture".to_string());
    request
        .metadata
        .insert("call_to_action_type".to_string(), "LEARN_MORE".to_string());
    let outcome = runtime
        .block_on(adapter.publish(&request))
        .expect("text + CTA publish");
    assert_eq!(outcome.remote_id, "777888999");
    assert_eq!(
        outcome.permalink.as_deref(),
        data["local_post"]["searchUrl"].as_str()
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, reqwest::Method::POST);
    assert!(requests[0]
        .url
        .ends_with(&format!("/v4/accounts/{ACCOUNT_ID}/locations/{LOCATION_ID}/localPosts")));
    let body: Value = match requests[0]
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
    {
        Some(value) => value,
        None => panic!("local post body must be JSON"),
    };
    assert_eq!(body["summary"], json!("Fixture local post summary"));
    assert_eq!(body["topicType"], json!("STANDARD"));
    assert_eq!(body["callToAction"]["actionType"], json!("LEARN_MORE"));
    assert_eq!(
        body["callToAction"]["url"],
        json!("https://example.invalid/fixture")
    );

    let photo_transport =
        FakeTransport::new(vec![json_response(200, data["local_post"].clone())]);
    let photo_adapter =
        GoogleBusinessProfilePublishAdapter::new(client(photo_transport.clone()), credentials());
    let photo_request = publish_request(MediaKind::Image, "fixture-photo");
    runtime
        .block_on(photo_adapter.publish(&photo_request))
        .expect("photo publish");
    let photo_requests = photo_transport.requests();
    let photo_body: Value = match photo_requests[0]
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
    {
        Some(value) => value,
        None => panic!("photo local post body must be JSON"),
    };
    assert_eq!(photo_body["media"][0]["mediaFormat"], json!("PHOTO"));
    assert_eq!(
        photo_body["media"][0]["sourceUrl"],
        json!("https://assets.invalid/fixture-photo.png")
    );
}

#[test]
fn local_post_validation_rejects_bad_cta_photo_and_target() {
    let mut bad_cta = publish_request(MediaKind::Text, "bad-cta");
    bad_cta
        .metadata
        .insert("call_to_action_type".to_string(), "CALL_NOW".to_string());
    bad_cta.link = Some("https://example.invalid".to_string());
    assert!(matches!(
        build_local_post_payload(&bad_cta),
        Err(PublishError::InvalidRequest(_))
    ));

    let mut missing_cta_url = publish_request(MediaKind::Text, "missing-cta-url");
    missing_cta_url
        .metadata
        .insert("call_to_action_url".to_string(), "javascript:alert(1)".to_string());
    assert!(matches!(
        build_local_post_payload(&missing_cta_url),
        Err(PublishError::InvalidRequest(_))
    ));

    let mut bytes_only = publish_request(MediaKind::Image, "bytes-only");
    bytes_only.asset_url = None;
    bytes_only.asset_bytes = Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    assert!(matches!(
        build_local_post_payload(&bytes_only),
        Err(PublishError::InvalidRequest(_))
    ));

    let mut oversized = publish_request(MediaKind::Image, "oversized");
    oversized.asset_bytes = Some(vec![0u8; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        build_local_post_payload(&oversized),
        Err(PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES
        })
    );

    let mut mismatch = publish_request(MediaKind::Text, "mismatch");
    mismatch.target_account = Some("999".to_string());
    let transport = FakeTransport::new(vec![]);
    let adapter =
        GoogleBusinessProfilePublishAdapter::new(client(transport.clone()), credentials());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let error = runtime
        .block_on(adapter.publish(&mismatch))
        .expect_err("account mismatch rejected");
    assert!(error.to_string().contains("target_account"));
    assert!(transport.requests().is_empty());
}

#[test]
fn outbox_replay_is_idempotent_and_quota_failure_retries_only_destination() {
    let data = fixture();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(200, data["local_post"].clone())]);
    let adapter: Arc<dyn PublishAdapter> = Arc::new(GoogleBusinessProfilePublishAdapter::new(
        client(transport.clone()),
        credentials(),
    ));
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    adapters.insert(PROVIDER_ID.to_string(), adapter);
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let request = publish_request(MediaKind::Text, &format!(
        "{}",
        data["idempotency_key"].as_str().unwrap_or("fixture-key")
    ));
    let first = outbox.enqueue(request.clone(), now).expect("enqueue");
    let replay = outbox.enqueue(request, now).expect("idempotent replay");
    assert_eq!(first.receipt.id, replay.receipt.id);
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(processed, vec![first.receipt.id]);
    });
    let receipt = outbox.get(first.receipt.id).expect("receipt").receipt.clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.remote_id.as_deref(), Some("777888999"));
    assert_eq!(transport.requests().len(), 1);
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert!(processed.is_empty(), "replay must not call provider again");
    });
    assert_eq!(transport.requests().len(), 1);

    let failing_transport = FakeTransport::new(vec![json_response(
        429,
        json!({ "error": { "status": "RESOURCE_EXHAUSTED" } }),
    )]);
    failing_transport.push(json_response(200, data["local_post"].clone()));
    let failing_adapter: Arc<dyn PublishAdapter> =
        Arc::new(GoogleBusinessProfilePublishAdapter::new(
            client(failing_transport.clone()),
            credentials(),
        ));
    let mut failing_adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    failing_adapters.insert(PROVIDER_ID.to_string(), failing_adapter);
    let mut retry_outbox = PublishOutbox::new();
    let entry = retry_outbox
        .enqueue(publish_request(MediaKind::Text, "quota-retry"), now)
        .expect("enqueue retry");
    runtime.block_on(async {
        process_due_entries(&mut retry_outbox, &failing_adapters, now).await;
    });
    let failed = retry_outbox
        .get(entry.receipt.id)
        .expect("failed receipt")
        .receipt
        .clone();
    assert_eq!(failed.status, PublishStatus::Failed);
    assert!(failed
        .error
        .as_deref()
        .unwrap_or("")
        .contains("quota exceeded"));
    assert!(!failed.error.as_deref().unwrap_or("").contains(TOKEN));
    let retried = retry_outbox.retry_failed(entry.receipt.source_id, None, now);
    assert_eq!(retried.len(), 1);
    runtime.block_on(async {
        process_due_entries(&mut retry_outbox, &failing_adapters, now).await;
    });
    let recovered = retry_outbox
        .get(entry.receipt.id)
        .expect("recovered receipt")
        .receipt
        .clone();
    assert_eq!(recovered.status, PublishStatus::Published);
    assert_eq!(recovered.attempts, 2);
}

#[test]
fn action_adapter_executes_local_post_create_and_video_is_not_exposed() {
    let data = fixture();
    let transport = FakeTransport::new(vec![json_response(200, data["local_post"].clone())]);
    let adapter = GoogleBusinessProfileAdapter::with_client(client(transport.clone()));
    assert_eq!(adapter.provider(), PROVIDER_ID);
    assert_eq!(
        adapter.implemented_actions(),
        GOOGLE_BUSINESS_PROFILE_IMPLEMENTED_ACTIONS
    );
    assert!(adapter
        .implemented_actions()
        .contains(&"local_posts.create"));
    let credentials_envelope = json!({ "token": TOKEN });
    let params = json!({
        "account_id": ACCOUNT_ID,
        "location_id": LOCATION_ID,
        "summary": "Fixture action local post",
        "call_to_action_type": "SHOP",
        "call_to_action_url": "https://example.invalid/shop",
        "photo_url": "https://assets.invalid/fixture-photo.png"
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.invoke("local_posts.create", &credentials_envelope, &params))
        .expect("action create");
    assert_eq!(outcome.data["local_post"]["post_id"], json!("777888999"));
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    let body: Value = match requests[0]
        .body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
    {
        Some(value) => value,
        None => panic!("action body JSON"),
    };
    assert_eq!(body["callToAction"]["actionType"], json!("SHOP"));
    assert_eq!(body["media"][0]["mediaFormat"], json!("PHOTO"));
    assert!(!adapter
        .safe_action_catalog()
        .iter()
        .any(|action| action.name.contains("video")));
}
