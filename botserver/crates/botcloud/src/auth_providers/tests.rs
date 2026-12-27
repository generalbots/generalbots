use chrono::Utc;
use uuid::Uuid;

use super::model::{
    audit_details, changed_fields, check_expected_version, domains_from_json, domains_to_json,
    start_url, vault_path, AuthProviderDraft, AuthProviderErrorKind, AuthProviderMetadata,
    LoginProvider, VersionDecision,
};
use super::rules::{
    discovery_url, metadata_configuration_usable, normalize_allowed_email_domains,
    normalize_auth_provider, normalize_client_id, normalize_microsoft_tenant,
    normalize_redirect_uri, preflight_provider_test, provider_is_usable, validate_client_secret,
};
use super::view::{discovery_entries, provider_response, provider_test_response};
use super::model::ProviderTestOutcome;

fn metadata(provider: LoginProvider, enabled: bool) -> AuthProviderMetadata {
    let (client_id, tenant) = match provider {
        LoginProvider::Google => ("google-client-id.apps.googleusercontent.com", None),
        LoginProvider::Microsoft => ("11111111-2222-3333-4444-555555555555", Some("common")),
    };
    AuthProviderMetadata {
        id: Uuid::from_u128(1),
        provider,
        enabled,
        client_id: client_id.to_string(),
        microsoft_tenant: tenant.map(str::to_string),
        allowed_email_domains: vec!["example.com".to_string()],
        redirect_uri: "https://login.example.com/api/cloud/auth/callback".to_string(),
        version: 1,
        secret_version: 1,
        updated_by: Some("root@example.com".to_string()),
        updated_at: Utc::now(),
    }
}

#[test]
fn provider_parser_only_accepts_google_and_microsoft() {
    assert_eq!(LoginProvider::parse("google"), Ok(LoginProvider::Google));
    assert_eq!(
        LoginProvider::parse(" Microsoft "),
        Ok(LoginProvider::Microsoft)
    );
    let err = LoginProvider::parse("github");
    assert!(err.is_err());
}

#[test]
fn tenant_normalizes_common_and_guid_and_rejects_hostile_values() {
    assert_eq!(
        normalize_microsoft_tenant(LoginProvider::Microsoft, None),
        Ok(Some("common".to_string()))
    );
    assert_eq!(
        normalize_microsoft_tenant(LoginProvider::Microsoft, Some("COMMON")),
        Ok(Some("common".to_string()))
    );
    assert_eq!(
        normalize_microsoft_tenant(
            LoginProvider::Microsoft,
            Some("AAAAAAAABBBBCCCCDDDDEEEEFFFF0000")
        ),
        Ok(Some("aaaaaaaabbbbccccddddeeeeffff0000".to_string()))
    );
    for bad in [
        "common/../evil",
        "evil.example.com",
        "https://login.microsoftonline.com",
        "11111111-2222-3333-4444-555555555555/extra",
    ] {
        assert!(
            normalize_microsoft_tenant(LoginProvider::Microsoft, Some(bad)).is_err(),
            "{bad} must be rejected"
        );
    }
    assert_eq!(
        normalize_microsoft_tenant(LoginProvider::Google, Some("common")),
        Err(super::model::AuthProviderError::invalid_code(
            "invalid_tenant",
            "A Microsoft tenant is only valid for the Microsoft provider."
        ))
    );
}

#[test]
fn allowed_domains_normalize_deduplicate_and_reject_unsafe_syntax() {
    let domains = normalize_allowed_email_domains(Some(vec![
        " Example.COM ".to_string(),
        "example.com".to_string(),
        "sub.example.org".to_string(),
    ]));
    assert_eq!(
        domains,
        Ok(vec!["example.com".to_string(), "sub.example.org".to_string()])
    );
    assert_eq!(normalize_allowed_email_domains(None), Ok(Vec::new()));
    for bad in [
        "",
        "localhost",
        "*.example.com",
        "https://example.com",
        "user@example.com",
        "bad domain.com",
        "-bad.example.com",
        "bad-.example.com",
        "example..com",
    ] {
        assert!(
            normalize_allowed_email_domains(Some(vec![bad.to_string()])).is_err(),
            "{bad} must be rejected"
        );
    }
}

#[test]
fn redirect_uri_accepts_https_and_loopback_http_only() {
    assert_eq!(
        normalize_redirect_uri("https://login.example.com/callback"),
        Ok("https://login.example.com/callback".to_string())
    );
    assert!(normalize_redirect_uri("http://localhost:5000/callback").is_ok());
    assert!(normalize_redirect_uri("http://127.0.0.1:8080/callback").is_ok());
    for bad in [
        "",
        "not-a-url",
        "javascript:alert(1)",
        "data:text/html,hi",
        "file:///etc/passwd",
        "http://login.example.com/callback",
        "https://user:pass@login.example.com/callback",
        "https://login.example.com/callback#fragment",
        "https://*.example.com/callback",
        "https://login.example.com/call back",
        "https://login.example.com\\callback",
    ] {
        assert!(normalize_redirect_uri(bad).is_err(), "{bad} must be rejected");
    }
}

#[test]
fn client_ids_and_secrets_reject_blank_and_control_input() {
    assert!(normalize_client_id("  abc-123.apps.googleusercontent.com ").is_ok());
    assert!(normalize_client_id("").is_err());
    assert!(normalize_client_id("abc def").is_err());
    assert!(normalize_client_id("abc\n").is_err());
    assert!(validate_client_secret("  ").is_err());
    assert!(validate_client_secret("line\nbreak").is_err());
    assert!(validate_client_secret(&"a".repeat(4097)).is_err());
    assert!(validate_client_secret("valid-secret~123").is_ok());
}

#[test]
fn upsert_validation_keeps_enabled_and_normalizes_fields() {
    let draft = AuthProviderDraft {
        client_id: "  google-id  ".to_string(),
        microsoft_tenant: None,
        allowed_email_domains: Some(vec!["Example.COM".to_string()]),
        redirect_uri: "https://login.example.com/cb".to_string(),
        enabled: None,
    };
    let normalized = normalize_auth_provider(LoginProvider::Google, &draft, true);
    match normalized {
        Ok(value) => {
            assert_eq!(value.client_id, "google-id");
            assert!(value.enabled);
            assert_eq!(value.microsoft_tenant, None);
            assert_eq!(value.allowed_email_domains, vec!["example.com".to_string()]);
        }
        Err(_) => assert!(false, "valid draft must normalize"),
    }
    let bad = AuthProviderDraft {
        client_id: "id".to_string(),
        microsoft_tenant: None,
        allowed_email_domains: None,
        redirect_uri: "http://example.com/cb".to_string(),
        enabled: None,
    };
    assert!(normalize_auth_provider(LoginProvider::Google, &bad, false).is_err());
}

#[test]
fn version_checks_require_match_on_update_and_allow_initial_insert() {
    assert_eq!(check_expected_version(None, None), Ok(VersionDecision::Insert));
    assert_eq!(check_expected_version(Some(1), None), Ok(VersionDecision::Insert));
    assert_eq!(check_expected_version(Some(3), Some(3)), Ok(VersionDecision::Update));

    let missing = check_expected_version(None, Some(3));
    assert!(matches!(
        missing,
        Err(ref error) if error.kind == AuthProviderErrorKind::VersionRequired
    ));
    let stale = check_expected_version(Some(2), Some(3));
    match stale {
        Err(error) => {
            assert_eq!(error.kind, AuthProviderErrorKind::StaleVersion);
            assert!(error.message.contains("current version 3"));
        }
        Ok(_) => assert!(false, "stale version must not update"),
    }
    let bad_insert_version = check_expected_version(Some(9), None);
    assert!(matches!(
        bad_insert_version,
        Err(ref error) if error.kind == AuthProviderErrorKind::StaleVersion
    ));
}

#[test]
fn responses_are_write_only_and_never_expose_secret_material() {
    let meta = metadata(LoginProvider::Google, true);
    let response = provider_response(&meta, true);
    let text = response.to_string();
    assert_eq!(response["configured"], serde_json::json!(true));
    assert_eq!(response["usable"], serde_json::json!(true));
    assert_eq!(
        response["login_url"],
        serde_json::json!("/api/cloud/auth/oauth/google/start")
    );
    assert_eq!(
        response["callback_path"],
        serde_json::json!("/api/cloud/auth/oauth/google/callback")
    );
    assert!(response.get("client_secret").is_none());
    assert!(response.get("secret").is_none());
    assert!(!text.to_ascii_lowercase().contains("client_secret"));
    assert!(!text.contains("s3cr3t-value"));

    let audit = audit_details(LoginProvider::Google, 4, "secret_rotated", &["secret"]);
    let parsed: serde_json::Value = match serde_json::from_str(&audit) {
        Ok(value) => value,
        Err(_) => serde_json::Value::Null,
    };
    assert_eq!(parsed["provider"], serde_json::json!("google"));
    assert_eq!(parsed["change"], serde_json::json!("secret_rotated"));
    assert!(!audit.contains("s3cr3t-value"));
    assert!(!audit.to_ascii_lowercase().contains("value"));
}

#[test]
fn discovery_emits_only_enabled_fully_configured_providers_with_vault_secret() {
    let google = metadata(LoginProvider::Google, true);
    let mut microsoft_disabled = metadata(LoginProvider::Microsoft, false);
    microsoft_disabled.version = 2;
    let mut google_missing_secret = metadata(LoginProvider::Google, true);
    google_missing_secret.id = Uuid::from_u128(2);
    let mut google_missing_redirect = metadata(LoginProvider::Google, true);
    google_missing_redirect.redirect_uri = String::new();

    let entries = discovery_entries(&[
        (google.clone(), true),
        (microsoft_disabled, true),
        (google_missing_secret, false),
        (google_missing_redirect, true),
    ]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["id"], serde_json::json!("google"));
    assert_eq!(entries[0]["name"], serde_json::json!("Google"));
    assert_eq!(
        entries[0]["start_url"],
        serde_json::json!(start_url(LoginProvider::Google))
    );
    assert!(entries[0].get("client_id").is_none());
    assert!(entries[0].get("redirect_uri").is_none());
    assert!(entries[0].get("client_secret").is_none());

    assert!(provider_is_usable(&google, true));
    assert!(!provider_is_usable(&google, false));
    assert!(metadata_configuration_usable(&google));
}

#[test]
fn provider_test_preflight_returns_typed_failures_without_network() {
    let mut meta = metadata(LoginProvider::Google, true);
    assert_eq!(
        preflight_provider_test(&meta, true),
        Ok("https://accounts.google.com/.well-known/openid-configuration".to_string())
    );
    let missing_secret = preflight_provider_test(&meta, false);
    assert!(matches!(missing_secret, Err(ref f) if f.status == "missing_secret"));

    meta.client_id = String::new();
    let missing_client = preflight_provider_test(&meta, true);
    assert!(matches!(missing_client, Err(ref f) if f.status == "missing_client_id"));

    let microsoft = metadata(LoginProvider::Microsoft, true);
    assert_eq!(
        preflight_provider_test(&microsoft, true),
        Ok(
            "https://login.microsoftonline.com/common/v2.0/.well-known/openid-configuration"
                .to_string()
        )
    );
    assert_eq!(
        discovery_url(LoginProvider::Google, None),
        Ok("https://accounts.google.com/.well-known/openid-configuration".to_string())
    );

    let outcome = ProviderTestOutcome::failure(
        "missing_secret",
        None,
        "Store an OAuth client secret in Vault before testing.",
    );
    let json = provider_test_response(LoginProvider::Google, &outcome, Utc::now());
    assert_eq!(json["ok"], serde_json::json!(false));
    assert_eq!(json["status"], serde_json::json!("missing_secret"));
    assert!(json.get("client_secret").is_none());
    assert!(!json.to_string().to_ascii_lowercase().contains("s3cr3t"));
}

#[test]
fn vault_path_is_provider_scoped_and_not_in_database() {
    assert_eq!(vault_path(LoginProvider::Google), "gbo/cloud/auth-providers/google");
    assert_eq!(
        vault_path(LoginProvider::Microsoft),
        "gbo/cloud/auth-providers/microsoft"
    );
    let migration = include_str!("../../../../migrations/7.0.0-cloud-auth-providers/up.sql");
    let schema = include_str!("../../../../../botschema/src/cloud.rs");
    assert!(!migration.contains("client_secret"));
    assert!(migration.contains("cloud_auth_providers"));
    assert!(schema.contains("cloud_auth_providers"));
    assert!(!schema.contains("client_secret"));
}

#[test]
fn domain_json_round_trips_and_changed_fields_are_audited() {
    let domains = vec!["example.com".to_string(), "corp.example".to_string()];
    assert_eq!(domains_from_json(&domains_to_json(&domains)), domains);

    let previous = metadata(LoginProvider::Google, false);
    let next = super::model::NormalizedAuthProvider {
        provider: LoginProvider::Google,
        enabled: true,
        client_id: "new-client".to_string(),
        microsoft_tenant: None,
        allowed_email_domains: vec!["example.com".to_string()],
        redirect_uri: previous.redirect_uri.clone(),
    };
    let fields = changed_fields(Some(&previous), &next);
    assert!(fields.contains(&"enabled"));
    assert!(fields.contains(&"client_id"));
    assert!(!fields.contains(&"redirect_uri"));
    assert_eq!(changed_fields(None, &next), vec!["provider"]);
}

#[test]
fn every_admin_auth_provider_handler_checks_platform_admin_before_data() {
    let admin_source = [
        include_str!("../api/auth_providers.rs"),
        include_str!("../api/auth_providers_lifecycle.rs"),
    ];
    let mut checked = 0;
    for source in admin_source {
        for chunk in source.split("async fn ").skip(1) {
            if !chunk.contains("headers: HeaderMap") {
                continue;
            }
            let name = chunk.split('(').next().unwrap_or_default();
            if name == "discover_auth_providers" {
                continue;
            }
            checked += 1;
            let gate = chunk.find("require_platform_admin(&headers, &mut conn)?;");
            let delegates = chunk.contains("set_provider_enabled(");
            assert!(
                gate.is_some() || delegates,
                "{name} is missing the platform-admin gate"
            );
            if let Some(gate_index) = gate {
                let data_access = chunk
                    .find("load_provider")
                    .or_else(|| chunk.find("load_all_providers"));
                if let Some(data_index) = data_access {
                    assert!(
                        gate_index < data_index,
                        "{name} must authorize before reading provider metadata"
                    );
                }
            }
        }
    }
    assert!(checked >= 6, "all admin handlers must be checked");
}
