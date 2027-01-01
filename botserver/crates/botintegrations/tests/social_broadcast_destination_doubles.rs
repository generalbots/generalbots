//! Deterministic provider-double integration contract for the implemented
//! social/broadcast destinations (#4576).
//!
//! Every assertion runs offline: the shared publishing double never performs
//! network I/O, provider connection helpers only normalize synthetic Vault
//! envelopes, and no real provider credentials are read or written.

use std::collections::BTreeMap;

use botintegrations::models::ConnectionRecord;
use botintegrations::publishing::{
    built_in_publishing_matrix, from_connection_record, publishing_connections, validate_request,
    DeterministicPublishAdapter, DeterministicPublishDouble, MediaKind, ProviderId,
    PublishAdapter, PublishError, PublishRequest, PublishStatus,
};
use botintegrations::providers;
use serde_json::{json, Map, Value};
use uuid::Uuid;

const IMPLEMENTED: &[&str] = &[
    "bluesky",
    "discord",
    "google_business_profile",
    "linkedin_organic",
    "mastodon",
    "reddit",
    "telegram",
    "threads",
];

fn request(destination: &str, media: MediaKind, key: &str) -> PublishRequest {
    let (asset_url, link) = match media {
        MediaKind::Image => (
            Some("https://assets.invalid/fixture.png".to_string()),
            None,
        ),
        MediaKind::Video => (
            Some("https://assets.invalid/fixture.mp4".to_string()),
            None,
        ),
        MediaKind::Link => (
            None,
            Some("https://example.invalid/fixture".to_string()),
        ),
        MediaKind::Text => (None, None),
    };
    PublishRequest {
        source_id: Uuid::from_u128(0x4576),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse(destination).expect("valid provider id"),
        media_kind: media,
        asset_url,
        asset_bytes: None,
        caption: Some("synthetic fixture caption".to_string()),
        link,
        schedule_at: None,
        target_account: Some("account-1".to_string()),
        target_page: None,
        target_channel: Some("channel-1".to_string()),
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

#[test]
fn capability_matrix_matches_validation_for_every_implemented_destination() {
    let matrix = built_in_publishing_matrix();
    for provider in IMPLEMENTED {
        let capability = matrix
            .capability(provider)
            .cloned()
            .unwrap_or_else(|| panic!("capability missing for {provider}"));
        assert!(capability.requires_connection, "{provider} requires connection");
        assert!(!capability.is_offline_double(), "{provider} is a real destination");
        for media in [
            MediaKind::Text,
            MediaKind::Image,
            MediaKind::Video,
            MediaKind::Link,
        ] {
            let req = request(provider, media, &format!("cap-{provider}-{}", media.as_str()));
            let result = validate_request(&matrix, &req);
            if capability.supports(media) {
                assert!(
                    result.is_ok(),
                    "{provider} should accept {}: {result:?}",
                    media.as_str()
                );
            } else {
                assert!(
                    matches!(result, Err(PublishError::UnsupportedMedia { .. })),
                    "{provider} should reject {}: {result:?}",
                    media.as_str()
                );
            }
        }
    }
}

#[test]
fn unsupported_media_fails_explicitly_for_every_destination_without_provider_calls() {
    let matrix = built_in_publishing_matrix();
    for provider in IMPLEMENTED {
        let capability = matrix.capability(provider).expect("provider capability");
        for media in [MediaKind::Image, MediaKind::Video, MediaKind::Text, MediaKind::Link] {
            if capability.supports(media) {
                continue;
            }
            let mut double = DeterministicPublishDouble::new(matrix.clone());
            let req = request(
                provider,
                media,
                &format!("unsupported-{provider}-{}", media.as_str()),
            );
            let error = double
                .publish(req)
                .expect_err("unsupported media must fail locally");
            match error {
                PublishError::UnsupportedMedia {
                    destination,
                    media_kind,
                } => {
                    assert_eq!(destination, *provider);
                    assert_eq!(media_kind, media);
                }
                other => panic!("{provider} returned {other:?} instead of UnsupportedMedia"),
            }
            assert_eq!(double.calls(), 0, "{provider} must not call provider transport");
            assert!(double.receipts().is_empty(), "{provider} must not record a receipt");
        }
    }
    assert!(!matrix
        .capability("google_business_profile")
        .expect("gbp")
        .supports_video);
    assert!(!matrix
        .capability("reddit")
        .expect("reddit")
        .supports_video);
}

#[test]
fn deterministic_double_publishes_replays_and_retries_each_implemented_destination() {
    let matrix = built_in_publishing_matrix();
    for provider in IMPLEMENTED {
        let key = format!("double-{provider}");
        let mut double = DeterministicPublishDouble::new(matrix.clone());
        double.fail_once_destination(provider);
        let req = request(provider, MediaKind::Text, &key);
        let failed = double.publish(req.clone()).expect("first attempt");
        assert_eq!(failed.status, PublishStatus::Failed, "{provider}");
        assert_eq!(failed.attempts, 1, "{provider}");
        assert_eq!(failed.destination.as_str(), *provider, "{provider}");

        let sibling = double
            .publish(request("deterministic", MediaKind::Text, "sibling-double"))
            .expect("sibling destination succeeds");
        assert_eq!(sibling.status, PublishStatus::Published);
        assert_eq!(double.calls(), 2, "{provider} sibling is isolated");

        let retried = double.publish(req.clone()).expect("retry succeeds");
        assert_eq!(retried.status, PublishStatus::Published, "{provider}");
        assert_eq!(retried.id, failed.id, "{provider} keeps receipt id");
        assert_eq!(retried.attempts, 2, "{provider}");
        let expected_remote = format!("double:{key}");
        assert_eq!(
            retried.remote_id.as_deref(),
            Some(expected_remote.as_str()),
            "{provider} remote id"
        );
        assert!(retried.permalink.is_some(), "{provider} permalink");
        assert_eq!(double.calls(), 3, "{provider} retry is one call");

        let replay = double.publish(req.clone()).expect("replay");
        assert_eq!(replay.id, retried.id, "{provider} replay id");
        assert_eq!(replay.attempts, 2, "{provider} replay does not retry");
        assert_eq!(double.calls(), 3, "{provider} replay is noop");

        let mut changed = req;
        changed.caption = Some("changed fixture caption".to_string());
        assert_eq!(
            double.publish(changed),
            Err(PublishError::IdempotencyConflict),
            "{provider} content conflict"
        );
        assert_eq!(double.calls(), 3, "{provider} conflict makes no call");
    }
}

fn normalize_provider(
    provider: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), String> {
    let result = match provider {
        "bluesky" => providers::bluesky::normalize_request_secrets(provider, secrets, configuration),
        "discord" => providers::discord::normalize_request_secrets(provider, secrets, configuration),
        "google_business_profile" => {
            providers::google_business_profile::normalize_request_secrets(provider, secrets, configuration)
        }
        "linkedin_organic" => {
            providers::linkedin_organic::normalize_request_secrets(provider, secrets, configuration)
        }
        "mastodon" => providers::mastodon::normalize_request_secrets(provider, secrets, configuration),
        "reddit" => providers::reddit::normalize_request_secrets(provider, secrets, configuration),
        "telegram" => providers::telegram::normalize_request_secrets(provider, secrets, configuration),
        "threads" => providers::threads::normalize_request_secrets(provider, secrets, configuration),
        other => Err(botintegrations::error::IntegrationError::Validation(format!(
            "unexpected provider {other}"
        ))),
    };
    result.map_err(|error| error.to_string())
}

#[test]
fn deterministic_provider_adapters_route_only_their_own_destination() {
    let matrix = built_in_publishing_matrix();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    for provider in IMPLEMENTED {
        let adapter: std::sync::Arc<dyn PublishAdapter> =
            std::sync::Arc::new(DeterministicPublishAdapter::new(matrix.clone(), provider));
        assert_eq!(adapter.provider(), *provider);
        let own = runtime
            .block_on(adapter.publish(&request(provider, MediaKind::Text, &format!("adapter-{provider}"))))
            .unwrap_or_else(|error| panic!("{provider} adapter failed: {error}"));
        assert_eq!(own.remote_id, format!("double:adapter-{provider}"));
        let other = if *provider == "discord" {
            "telegram"
        } else {
            "discord"
        };
        let error = runtime
            .block_on(adapter.publish(&request(other, MediaKind::Text, &format!("misrouted-{provider}"))))
            .expect_err("adapter rejects a misrouted destination");
        assert!(matches!(error, PublishError::InvalidRequest(_)), "{provider}: {error:?}");
    }
}

#[test]
fn declared_capabilities_without_an_adapter_are_explicitly_not_dispatched() {
    let matrix = built_in_publishing_matrix();
    let worker = include_str!("../src/publishing_worker.rs");
    for provider in ["instagram", "facebook_pages", "tiktok", "youtube", "pinterest"] {
        let capability = matrix
            .capability(provider)
            .unwrap_or_else(|| panic!("declared capability missing for {provider}"));
        assert!(capability.requires_connection, "{provider} remains connection-gated");
        assert!(
            !worker.contains(&format!("\"{provider}\" =>")),
            "{provider} has no shared worker adapter yet"
        );
    }
    assert_eq!(
        validate_request(
            &matrix,
            &request("pinterest", MediaKind::Text, "pinterest-not-wired")
        )
        .map(|capability| capability.provider_id.to_string()),
        Ok("pinterest".to_string()),
        "capability metadata remains visible while the worker adapter is absent"
    );
    let unknown = validate_request(
        &matrix,
        &request("snapchat", MediaKind::Text, "snapchat-unsupported")
    )
    .expect_err("providers without a capability are rejected explicitly");
    assert_eq!(
        unknown,
        PublishError::UnknownProvider("snapchat".to_string())
    );
}

#[test]
fn provider_connection_normalization_keeps_secrets_in_vault_only() {
    for provider in IMPLEMENTED {
        let secret = format!("synthetic-{provider}-secret-value");
        let mut secrets = Map::new();
        let mut configuration = Map::new();
        match *provider {
            "bluesky" => {
                secrets.insert("identifier".to_string(), json!("alice.bsky.social"));
                secrets.insert("app_password".to_string(), json!(secret));
            }
            "discord" => {
                secrets.insert("bot_token".to_string(), json!(secret));
                configuration.insert("guild_id".to_string(), json!("111111111111111111"));
                configuration.insert("channel_id".to_string(), json!("222222222222222222"));
            }
            "google_business_profile" => {
                secrets.insert("token".to_string(), json!(secret));
                secrets.insert("refresh_token".to_string(), json!("synthetic-refresh"));
                configuration.insert("account_id".to_string(), json!("111222333"));
                configuration.insert("location_id".to_string(), json!("444555666"));
            }
            "linkedin_organic" => {
                secrets.insert("access_token".to_string(), json!(secret));
                configuration.insert("member_id".to_string(), json!("member-42"));
            }
            "mastodon" => {
                secrets.insert("base_url".to_string(), json!("https://mastodon.example"));
                secrets.insert("access_token".to_string(), json!(secret));
            }
            "reddit" => {
                secrets.insert("token".to_string(), json!(secret));
                configuration.insert("subreddit".to_string(), json!("rust"));
            }
            "telegram" => {
                secrets.insert("bot_token".to_string(), json!("123456:synthetic-token"));
                configuration.insert("chat_id".to_string(), json!("-1001234567890"));
            }
            "threads" => {
                secrets.insert("token".to_string(), json!(secret));
                configuration.insert("account_id".to_string(), json!("12345678901234567"));
            }
            _ => unreachable!(),
        }
        // A legacy or hostile caller may have placed secret material in the
        // non-secret configuration column; normalization removes every alias.
        let aliases: &[&str] = match *provider {
            "bluesky" => &["identifier", "handle", "app_password", "password", "token"],
            "discord" => &["bot_token", "token", "authorization", "password", "secret"],
            "google_business_profile" => &[
                "token",
                "access_token",
                "refresh_token",
                "authorization",
                "password",
                "secret",
            ],
            "linkedin_organic" => &[
                "access_token",
                "oauth_token",
                "token",
                "refresh_token",
                "client_secret",
                "authorization",
                "password",
            ],
            "mastodon" => &["access_token", "token", "password", "authorization", "secret"],
            "reddit" => &[
                "token",
                "access_token",
                "refresh_token",
                "authorization",
                "password",
                "secret",
                "client_secret",
            ],
            "telegram" => &[
                "bot_token",
                "token",
                "telegram-bot-token",
                "webhook_secret",
                "telegram-webhook-secret",
                "password",
                "secret",
                "authorization",
            ],
            "threads" => &[
                "token",
                "access_token",
                "threads_access_token",
                "refresh_token",
                "threads_refresh_token",
            ],
            _ => &[],
        };
        for key in aliases {
            configuration.insert((*key).to_string(), json!("synthetic-config-secret"));
        }
        normalize_provider(provider, &mut secrets, &mut configuration)
            .unwrap_or_else(|error| panic!("{provider} normalize failed: {error}"));
        let secrets_text = Value::Object(secrets.clone()).to_string();
        let configuration_text = Value::Object(configuration.clone()).to_string();
        let expected_token = if *provider == "telegram" {
            "123456:synthetic-token"
        } else {
            secret.as_str()
        };
        assert!(
            secrets_text.contains(expected_token),
            "{provider} secret must remain in the Vault envelope"
        );
        assert!(
            !configuration_text.contains(secret.as_str())
                && !configuration_text.contains("synthetic-config-secret"),
            "{provider} configuration leaked a secret: {configuration_text}"
        );
    }
}

fn connection_record(provider: &str, now: chrono::DateTime<chrono::Utc>) -> ConnectionRecord {
    let capability = built_in_publishing_matrix()
        .capability(provider)
        .cloned()
        .expect("capability");
    let configuration = match provider {
        "bluesky" => json!({ "handle": "alice.bsky.social" }),
        "discord" => json!({ "channel_id": "222222222222222222" }),
        "google_business_profile" => json!({
            "account_id": "111222333",
            "location_id": "444555666"
        }),
        "linkedin_organic" => json!({ "member_id": "member-42", "account_id": "member-42" }),
        "mastodon" => json!({ "base_url": "https://mastodon.example" }),
        "reddit" => json!({ "subreddit": "rust" }),
        "telegram" => json!({ "chat_id": "-1001234567890" }),
        "threads" => json!({
            "account_id": "12345678901234567",
            "username": "alice.threads"
        }),
        _ => json!({}),
    };
    let mut configuration = configuration;
    if let Some(object) = configuration.as_object_mut() {
        object.insert(
            "access_token".to_string(),
            json!("synthetic-private-config-secret"),
        );
        object.insert(
            "refresh_token".to_string(),
            json!("synthetic-private-refresh-secret"),
        );
    }
    ConnectionRecord {
        id: Uuid::new_v4(),
        provider_slug: provider.to_string(),
        display_name: format!("{provider} workspace"),
        auth_kind: capability.auth_kind.clone(),
        status: "active".to_string(),
        granted_scopes: capability.scopes.clone(),
        configuration,
        vault_ref: Some("synthetic-private-vault-path".to_string()),
        vault_item_id: Some(Uuid::from_u128(0x4576)),
        provider_account_id: Some("account-42".to_string()),
        credential_version: 3,
        expires_at: None,
        last_refreshed_at: None,
        last_tested_at: None,
        last_test_status: Some("ready".to_string()),
        revoked_at: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn publishing_connection_view_redacts_every_provider_secret_and_vault_path() {
    let now = chrono::Utc::now();
    let matrix = built_in_publishing_matrix();
    let mut records: Vec<ConnectionRecord> = IMPLEMENTED
        .iter()
        .map(|provider| connection_record(provider, now))
        .collect();
    let mut non_publishing = connection_record("bluesky", now);
    non_publishing.provider_slug = "github".to_string();
    records.push(non_publishing);
    let connections = publishing_connections(records.clone(), &matrix, now);
    assert_eq!(connections.len(), IMPLEMENTED.len());
    assert_eq!(
        connections
            .iter()
            .map(|row| row.provider.to_string())
            .collect::<Vec<_>>(),
        IMPLEMENTED
            .iter()
            .map(|value| (*value).to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(connections.iter().filter(|row| row.can_publish).count(), IMPLEMENTED.len());
    for record in records.into_iter().filter(|record| IMPLEMENTED.contains(&record.provider_slug.as_str())) {
        let provider = record.provider_slug.clone();
        let connection = from_connection_record(record, &matrix, now).expect("publishing connection");
        let rendered = serde_json::to_string(&connection).expect("serialize connection");
        for forbidden in [
            "synthetic-private",
            "vault_ref",
            "vault_item_id",
            "access_token",
            "refresh_token",
        ] {
            assert!(
                !rendered.contains(forbidden),
                "{provider} connection leaked {forbidden}: {rendered}"
            );
        }
        assert_eq!(connection.provider.as_str(), provider.as_str());
        assert!(connection.capability.is_some());
    }
}
