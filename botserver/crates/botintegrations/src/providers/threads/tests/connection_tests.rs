use super::*;
use crate::providers::threads::connection::{
    merge_rotation, normalize_request_secrets, provider_with_transport, verify_with_provider,
    ThreadsCredentials,
};
use botchannels::ChannelProvider;

#[test]
fn threads_request_moves_access_token_into_vault_only() {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": "threads",
        "display_name": "Threads account",
        "auth_kind": "oauth2",
        "access_token": ACCESS_TOKEN,
        "account_id": ACCOUNT_ID,
        "username": USERNAME
    }))
    .expect("valid threads connection");
    assert_eq!(parsed.secrets, json!({ "token": ACCESS_TOKEN }));
    assert!(parsed.secrets.get("access_token").is_none());
    assert!(parsed.configuration.get("token").is_none());
    assert!(parsed.configuration.get("access_token").is_none());
    assert_eq!(parsed.configuration["account_id"], json!(ACCOUNT_ID));
    assert_eq!(parsed.configuration["username"], json!(USERNAME));

    let explicit = crate::request::split_request(&json!({
        "provider_slug": "threads",
        "display_name": "Threads explicit",
        "auth_kind": "oauth2",
        "secrets": {
            "access_token": ACCESS_TOKEN,
            "refresh_token": "synthetic-refresh-4579"
        },
        "configuration": {
            "account_id": ACCOUNT_ID,
            "username": format!("@{USERNAME}")
        }
    }))
    .expect("explicit threads secrets");
    assert_eq!(explicit.secrets["token"], json!(ACCESS_TOKEN));
    assert_eq!(explicit.secrets["refresh_token"], json!("synthetic-refresh-4579"));
    assert!(explicit.secrets.get("access_token").is_none());
    assert_eq!(explicit.configuration["username"], json!(USERNAME));
    assert!(explicit.configuration.get("access_token").is_none());
}

#[test]
fn threads_connection_rejects_missing_and_invalid_credentials() {
    let missing = crate::request::split_request(&json!({
        "provider_slug": "threads",
        "display_name": "Threads",
        "auth_kind": "oauth2"
    }))
    .expect_err("missing token rejected");
    assert!(matches!(missing, crate::error::IntegrationError::Validation(_)));

    let bad_account = ThreadsCredentials::from_parts(
        Some(ACCESS_TOKEN),
        None,
        Some("not-a-number"),
        None,
    );
    assert!(bad_account.is_err());
    assert!(ThreadsCredentials::from_parts(Some("bad token"), None, None, None).is_err());
    assert!(ThreadsCredentials::from_parts(None, None, None, None).is_err());
    assert!(ThreadsCredentials::from_parts(Some(ACCESS_TOKEN), None, None, Some("bad/user")).is_err());
    assert_eq!(
        ThreadsCredentials::from_parts(
            Some(ACCESS_TOKEN),
            None,
            Some(ACCOUNT_ID),
            Some("@alice.threads"),
        )
        .expect("valid")
        .username
        .as_deref(),
        Some(USERNAME)
    );
}

#[test]
fn stored_threads_credentials_never_read_token_from_configuration() {
    let leaked = ThreadsCredentials::from_stored(
        &json!({}),
        &json!({ "token": ACCESS_TOKEN }),
    )
    .expect_err("configuration cannot carry access token");
    assert!(leaked.contains("Vault"));
    let leaked_alias = ThreadsCredentials::from_stored(
        &json!({}),
        &json!({ "access_token": ACCESS_TOKEN }),
    )
    .expect_err("configuration cannot carry access_token alias");
    assert!(leaked_alias.contains("Vault"));

    let stored = ThreadsCredentials::from_stored(
        &json!({ "token": ACCESS_TOKEN }),
        &json!({ "account_id": ACCOUNT_ID, "username": USERNAME }),
    )
    .expect("vault envelope plus target config");
    assert_eq!(stored.access_token, ACCESS_TOKEN);
    assert_eq!(stored.account_id.as_deref(), Some(ACCOUNT_ID));
    assert_eq!(stored.username.as_deref(), Some(USERNAME));
}

#[test]
fn threads_rotation_preserves_token_and_canonicalizes_envelope() {
    let mut rotated = crate::request::split_rotation_secrets(&json!({ "token": "new-token-4579" }))
        .expect("token rotation accepted");
    merge_rotation("threads", &mut rotated, &json!({ "token": ACCESS_TOKEN }))
        .expect("rotate token");
    assert_eq!(rotated, json!({ "token": "new-token-4579" }));

    let mut refresh_only =
        crate::request::split_rotation_secrets(&json!({ "refresh_token": "new-refresh-4579" }))
            .expect("refresh rotation accepted");
    merge_rotation(
        "threads",
        &mut refresh_only,
        &json!({ "token": ACCESS_TOKEN, "refresh_token": "old-refresh" }),
    )
    .expect("rotate refresh token");
    assert_eq!(
        refresh_only,
        json!({ "token": ACCESS_TOKEN, "refresh_token": "new-refresh-4579" })
    );

    let mut unrelated = json!({ "unrelated_secret": "x" });
    assert!(merge_rotation("threads", &mut unrelated, &json!({ "token": ACCESS_TOKEN })).is_err());
}

#[test]
fn normalize_request_secrets_is_provider_scoped() {
    let mut secrets = json!({ "access_token": ACCESS_TOKEN }).as_object().cloned().unwrap_or_default();
    let mut configuration = json!({ "account_id": ACCOUNT_ID }).as_object().cloned().unwrap_or_default();
    normalize_request_secrets("discord", &mut secrets, &mut configuration)
        .expect("other provider ignored");
    assert_eq!(secrets.get("access_token"), Some(&json!(ACCESS_TOKEN)));
}

#[test]
fn verify_connection_resolves_profile_and_enforces_configured_target() {
    let runtime = runtime();
    let mut credentials = ThreadsCredentials::from_parts(
        Some(ACCESS_TOKEN),
        None,
        Some(ACCOUNT_ID),
        Some(USERNAME),
    )
    .expect("credentials");
    let (provider, transport) = fixture_provider(vec![profile_response()]);
    runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect("matching profile verified");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.ends_with("/v1.0/me"));
    assert_eq!(
        query_value(&requests[0], "access_token").as_deref(),
        Some(ACCESS_TOKEN)
    );

    credentials.account_id = Some("999999".to_string());
    let (provider, _) = fixture_provider(vec![profile_response()]);
    let error = runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect_err("account mismatch rejected");
    assert!(error.to_string().contains("does not match"));

    credentials.account_id = Some(ACCOUNT_ID.to_string());
    credentials.username = Some("someone_else".to_string());
    let (provider, _) = fixture_provider(vec![profile_response()]);
    let error = runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect_err("username mismatch rejected");
    assert!(error.to_string().contains("username does not match"));

    let (provider, _) = fixture_provider(vec![json_response(
        401,
        json!({ "error": { "message": "Invalid OAuth access token" } }),
    )]);
    let error = runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect_err("rejected token");
    assert!(error.to_string().contains("access token was rejected"));
    assert!(!error.to_string().contains(ACCESS_TOKEN));
}

#[test]
fn provider_with_transport_builds_offline_threads_provider() {
    let transport = FakeTransport::new(vec![]);
    let provider: ThreadsProvider = provider_with_transport(transport);
    let credentials = ThreadsCredentials::from_parts(Some(ACCESS_TOKEN), None, None, None)
        .expect("credentials");
    assert!(credentials.refresh_token.is_none());
    assert_eq!(provider.channel_type(), botchannels::ChannelType::Threads);
}
