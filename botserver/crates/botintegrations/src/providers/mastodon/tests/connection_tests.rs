use super::*;
use crate::error::IntegrationError;
use crate::providers::mastodon::connection::{
    merge_rotation, verify_with_client, MastodonCredentials,
};
use crate::request::split_request;

#[test]
fn mastodon_base_url_validation_rejects_non_public_or_non_https_origins() {
    let cases = [
        "",
        "http://mastodon.example",
        "https://localhost",
        "https://127.0.0.1",
        "https://10.0.0.5",
        "https://169.254.169.254",
        "https://[::1]",
        "https://mastodon.local",
        "https://mastodon",
        "https://user:pass@mastodon.example",
        "https://mastodon.example/api/v1",
        "https://mastodon.example?x=1",
        "https://mastodon.example#frag",
        "https://mastodon.example:5432",
        "https://2130706433",
    ];
    for raw in cases {
        let error = MastodonCredentials::from_parts(raw, "synthetic-token")
            .expect_err("unsafe instance URL rejected");
        assert!(
            error.contains("base_url"),
            "expected base_url error for {raw:?}, got {error:?}"
        );
        assert!(!error.contains("synthetic-token"));
    }
    assert_eq!(
        MastodonCredentials::from_parts("https://Mastodon.Example/", "token")
            .expect("valid origin")
            .base_url,
        "https://mastodon.example"
    );
    let token_error = MastodonCredentials::from_parts(BASE_URL, "bad token")
        .expect_err("whitespace in token rejected");
    assert!(!token_error.contains("bad token"));
    let long_token = "x".repeat(4097);
    assert!(MastodonCredentials::from_parts(BASE_URL, &long_token).is_err());
}

#[test]
fn mastodon_request_splits_token_to_vault_and_keeps_validated_base_url() {
    let parsed = split_request(&json!({
        "provider_slug": "mastodon",
        "display_name": "Mastodon instance",
        "auth_kind": "token",
        "base_url": "https://Mastodon.Example/",
        "access_token": ACCESS_TOKEN
    }))
    .expect("valid mastodon connection");
    assert_eq!(
        parsed.secrets,
        json!({ "base_url": BASE_URL, "access_token": ACCESS_TOKEN })
    );
    assert_eq!(parsed.configuration["base_url"], json!(BASE_URL));
    assert!(parsed.configuration.get("access_token").is_none());
    assert!(parsed.configuration.get("token").is_none());
    let serialized_config = parsed.configuration.to_string();
    assert!(!serialized_config.contains(ACCESS_TOKEN));

    let from_config = split_request(&json!({
        "provider_slug": "mastodon",
        "display_name": "Mastodon instance",
        "auth_kind": "token",
        "secrets": { "access_token": ACCESS_TOKEN },
        "configuration": { "base_url": BASE_URL }
    }))
    .expect("base URL from configuration accepted");
    assert_eq!(from_config.configuration["base_url"], json!(BASE_URL));

    let missing_token = split_request(&json!({
        "provider_slug": "mastodon",
        "display_name": "Mastodon instance",
        "auth_kind": "token",
        "base_url": BASE_URL
    }))
    .expect_err("missing token rejected");
    assert!(matches!(missing_token, IntegrationError::Validation(_)));

    let missing_base = split_request(&json!({
        "provider_slug": "mastodon",
        "display_name": "Mastodon instance",
        "auth_kind": "token",
        "access_token": ACCESS_TOKEN
    }))
    .expect_err("missing base URL rejected");
    assert!(matches!(missing_base, IntegrationError::Validation(_)));

    let parsed_record = split_request(&json!({
        "provider_slug": "mastodon",
        "display_name": "Mastodon instance",
        "auth_kind": "token",
        "base_url": "https://localhost",
        "access_token": ACCESS_TOKEN
    }));
    assert!(matches!(parsed_record, Err(IntegrationError::Validation(_))));

    let stored = MastodonCredentials::from_stored(
        &json!({ "base_url": BASE_URL, "access_token": ACCESS_TOKEN }),
        &json!({ "base_url": BASE_URL }),
    )
    .expect("stored credentials accepted");
    assert_eq!(stored.base_url, BASE_URL);
    let leaked_token = MastodonCredentials::from_stored(
        &json!({}),
        &json!({ "base_url": BASE_URL, "access_token": ACCESS_TOKEN }),
    );
    assert!(leaked_token.is_err(), "token in configuration must be rejected");

    let mut rotated = json!({ "access_token": "new-token-456" });
    merge_rotation(
        "mastodon",
        &mut rotated,
        &json!({ "base_url": BASE_URL, "access_token": ACCESS_TOKEN }),
    )
    .expect("rotation preserves instance origin");
    assert_eq!(rotated["base_url"], BASE_URL);
    assert_eq!(rotated["access_token"], "new-token-456");

    let mut rotated_base = json!({ "base_url": "https://social.example" });
    merge_rotation(
        "mastodon",
        &mut rotated_base,
        &json!({ "base_url": BASE_URL, "access_token": ACCESS_TOKEN }),
    )
    .expect("rotation preserves stored token");
    assert_eq!(rotated_base["base_url"], "https://social.example");
    assert_eq!(rotated_base["access_token"], ACCESS_TOKEN);
}

#[test]
fn mastodon_connection_verification_returns_account_without_leaking_token() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(200, account_json())]);
    let client = client(transport.clone());
    let account = runtime
        .block_on(verify_with_client(&client, &credentials()))
        .expect("account verified");
    assert_eq!(account.id, "108000");
    assert_eq!(account.acct, "alice");
    assert_eq!(account.display_name, "Alice Example");
    assert_eq!(account.url.as_deref(), Some("https://mastodon.example/@alice"));
    assert_eq!(account.instance, BASE_URL);
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .url
        .ends_with("/api/v1/accounts/verify_credentials"));
    let auth = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "authorization")
        .map(|(_, value)| value.as_str());
    let expected_auth = format!("Bearer {ACCESS_TOKEN}");
    assert_eq!(auth, Some(expected_auth.as_str()));

    let rejected = FakeTransport::new(vec![json_response(
        401,
        json!({ "error": "The access token is invalid" }),
    )]);
    let client = super::client(rejected);
    let error = runtime
        .block_on(verify_with_client(&client, &credentials()))
        .expect_err("rejected token fails verification");
    match error {
        IntegrationError::Validation(message) => {
            assert!(!message.contains(ACCESS_TOKEN));
            assert!(message.contains("invalid"));
        }
        other => panic!("expected validation error, got {other:?}"),
    }

    let unreachable = FakeTransport::new(vec![Err("provider_unreachable".to_string())]);
    let client = super::client(unreachable);
    let error = runtime
        .block_on(verify_with_client(&client, &credentials()))
        .expect_err("unreachable instance fails");
    assert!(matches!(error, IntegrationError::ProviderUnavailable));
}

#[test]
fn mastodon_client_rejects_non_public_base_and_keeps_token_on_instance() {
    assert!(MastodonClient::new(
        FakeTransport::new(vec![]),
        "http://mastodon.example"
    )
    .is_err());
    assert!(MastodonClient::new(
        FakeTransport::new(vec![]),
        "https://localhost"
    )
    .is_err());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![empty_response(200)]);
    let client = client(transport.clone());
    let error = runtime
        .block_on(client.create_status(ACCESS_TOKEN, &json!({ "status": "hi" })))
        .expect_err("empty response is invalid");
    assert!(!error.contains(ACCESS_TOKEN));
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.starts_with(BASE_URL));
    assert!(requests[0].url.ends_with("/api/v1/statuses"));
}
