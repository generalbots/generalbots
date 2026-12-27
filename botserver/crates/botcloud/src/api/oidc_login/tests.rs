//! Offline contract and security tests for #4593 Cloud OIDC login.
//!
//! No cargo/server/browser/network is needed: fixture-driven account-linking
//! decisions, redirect/query sanitization, cookie hand-off selection and
//! static source checks for secret/token/logging boundaries.

use super::*;

use axum::http::{header, HeaderMap, HeaderValue};
use uuid::Uuid;
use super::account::{
    resolve_account_decision, AccountDecision, AccountDeny, AccountFacts, EmailAccountFacts,
    ProviderSlot,
};
use super::flow::{
    build_destination, cookie_authenticates_target, login_error_redirect, sanitize_relative_path,
    token_error_code, OidcStartQuery,
};
use super::session::suite_sso_hop;
use botsecurity_auth::oidc_login::OidcTokenError;

const FIXTURE: &str = include_str!("../../../fixtures/oidc_login_4593.json");

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).expect("fixture uuid")
}

fn fixture_facts(value: &serde_json::Value) -> AccountFacts {
    let facts = value.get("facts").expect("facts");
    let email_owner = facts.get("email_owner").and_then(|owner| {
        if owner.is_null() {
            return None;
        }
        Some(EmailAccountFacts {
            user_id: uuid(owner.get("user_id").and_then(serde_json::Value::as_str).expect("owner id")),
            active: owner.get("active").and_then(serde_json::Value::as_bool).unwrap_or(false),
        })
    });
    let provider_slot = facts.get("provider_slot").and_then(|slot| {
        if slot.is_null() {
            return None;
        }
        Some(ProviderSlot {
            user_id: uuid(slot.get("user_id").and_then(serde_json::Value::as_str).expect("slot id")),
            provider_subject: slot
                .get("provider_subject")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
    });
    AccountFacts {
        linked_user_id: facts
            .get("linked_user_id")
            .and_then(serde_json::Value::as_str)
            .map(uuid),
        linked_user_active: facts
            .get("linked_user_active")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        email_owner,
        duplicate_email_rows: facts
            .get("duplicate_email_rows")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        provider_slot,
    }
}

#[test]
fn fixture_account_linking_matrix_denies_takeover_and_preserves_links() {
    let document: serde_json::Value =
        serde_json::from_str(FIXTURE).expect("oidc fixture json");
    let cases = document
        .get("account_cases")
        .and_then(serde_json::Value::as_array)
        .expect("account cases");
    assert!(cases.len() >= 8);
    for case in cases {
        let name = case
            .get("name")
            .and_then(serde_json::Value::as_str)
            .expect("case name");
        let expected = case
            .get("expect")
            .and_then(serde_json::Value::as_str)
            .expect("case expectation");
        let verified = case
            .get("email_verified")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let subject = case
            .get("provider_subject")
            .and_then(serde_json::Value::as_str)
            .expect("subject");
        let facts = fixture_facts(case);
        let decision = resolve_account_decision(verified, &facts, subject);
        match decision {
            AccountDecision::LinkExisting(id) => {
                assert_eq!(expected, format!("link_existing:{id}"), "{name}");
            }
            AccountDecision::LoginExisting(id) => {
                assert_eq!(expected, format!("login_existing:{id}"), "{name}");
            }
            AccountDecision::Deny(reason) => {
                assert_eq!(expected, format!("deny:{}", reason.as_code()), "{name}");
            }
        }
    }
    let denied = resolve_account_decision(
        false,
        &AccountFacts {
            email_owner: Some(EmailAccountFacts {
                user_id: Uuid::new_v4(),
                active: true,
            }),
            ..AccountFacts::default()
        },
        "subject",
    );
    assert_eq!(
        denied,
        AccountDecision::Deny(AccountDeny::EmailUnverified)
    );
}

#[test]
fn account_source_only_links_oauth_accounts_and_never_mutates_users_roles() {
    let source = include_str!("account.rs");
    assert!(source.contains("INSERT INTO oauth_account_links"));
    assert!(!source.contains("INSERT INTO users"));
    assert!(!source.contains("UPDATE users"));
    assert!(!source.contains("DELETE FROM users"));
    assert!(!source.contains("rbac_user_groups"));
    assert!(!source.contains("is_admin"));
    assert!(source.contains("lower(u.email) = lower($1)"));
    assert!(source.contains("COALESCE(u.is_active, false)"));
}

#[test]
fn start_and_callback_source_are_fail_closed_and_never_log_credentials() {
    let start = include_str!("start.rs");
    let callback = include_str!("callback.rs");
    let exchange = include_str!("exchange.rs");
    let config = include_str!("config.rs");
    assert!(start.contains("load_provider_runtime"));
    assert!(start.contains("build_authorization_url"));
    assert!(start.contains("register_nonce"));
    assert!(start.contains("nonce_cookie"));
    assert!(callback.contains("verify_browser_nonce"));
    assert!(callback.contains("verify_id_token"));
    assert!(callback.contains("derive_signing_key"));
    assert!(callback.contains("token_error_code"));
    assert!(callback.contains("record_oidc_audit"));
    assert!(callback.contains("session_redirect_response"));
    let session = include_str!("session.rs");
    assert!(session.contains("session_cookie_header"));
    assert!(session.contains("resolve_rbac_roles"));
    assert!(session.contains("persist_session"));
    assert!(config.contains("get_secret_strict"));
    assert!(config.contains("vault_path"));
    assert!(config.contains("provider_is_usable"));
    assert!(config.contains("if !meta.enabled"));
    assert!(config.contains("RuntimeError::DisabledOrMissing"));
    assert!(exchange.contains("ExchangeError::InvalidResponse"));
    assert!(!exchange.contains("error_description"));
    for forbidden in ["error_description", "id_token", "client_secret", "access_token"] {
        assert!(!start.contains(forbidden), "start.rs must not mention {forbidden}");
    }
    for forbidden in ["error_description", "tracing::info!(\"{id_token", "tracing::warn!(\"{code"] {
        assert!(!callback.contains(forbidden), "callback.rs must not leak {forbidden}");
    }
    assert!(!exchange.contains("tracing::error!(\"{client_secret"));
    assert!(!callback.contains("println!"));
    assert!(!start.contains("println!"));
}

#[test]
fn start_query_sanitizes_redirect_and_preserves_only_public_keys() {
    assert_eq!(sanitize_relative_path("/suite/desktop.html?app=chat").as_deref(), Some("/suite/desktop.html?app=chat"));
    for bad in [
        "",
        "//evil.example/x",
        "/\\evil.example",
        "https://evil.example/x",
        "/bad\nvalue",
        "/bad\\value",
    ] {
        assert_eq!(sanitize_relative_path(bad), None, "{bad:?}");
    }
    let query = OidcStartQuery {
        redirect: Some("/suite/desktop.html".to_string()),
        return_to: Some("//evil.example".to_string()),
        offer: Some("offer-1".to_string()),
        plan: Some("free".to_string()),
        template: None,
        locale: Some("pt-BR".to_string()),
        embedded: Some("1".to_string()),
        auth_request_id: Some("V2_123".to_string()),
        auth_request: None,
        referrer: Some("campaign".to_string()),
        campaign: Some("spring".to_string()),
        source: Some("login".to_string()),
        app: Some("chat".to_string()),
        provider: Some("acme".to_string()),
    };
    assert_eq!(query.redirect_after().as_deref(), Some("/suite/desktop.html"));
    let pairs = query.public_query();
    assert!(pairs.iter().any(|(key, value)| key == "offer" && value == "offer-1"));
    assert!(pairs.iter().any(|(key, value)| key == "authRequestID" && value == "V2_123"));
    assert!(!pairs.iter().any(|(key, _)| key == "redirect" || key == "return_to"));
    let poisoned = OidcStartQuery {
        offer: Some("bad\nvalue".to_string()),
        plan: Some("x".repeat(600)),
        ..OidcStartQuery::default()
    };
    assert!(poisoned.public_query().is_empty());
}

#[test]
fn destination_preserves_public_query_and_validates_redirect() {
    let query = vec![
        ("offer".to_string(), "offer-1".to_string()),
        ("plan".to_string(), "free".to_string()),
    ];
    let workspace = build_destination(
        Some("/suite/desktop.html?app=chat"),
        &query,
        Some("https://pragmatismo.generalbots.org"),
        "https://cloud.generalbots.org",
        "https://login.generalbots.org",
    )
    .expect("workspace destination");
    assert_eq!(workspace.host_str(), Some("pragmatismo.generalbots.org"));
    assert_eq!(workspace.path(), "/suite/desktop.html");
    let params: std::collections::HashMap<String, String> = workspace
        .query_pairs()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    assert_eq!(params.get("app").map(String::as_str), Some("chat"));
    assert_eq!(params.get("offer").map(String::as_str), Some("offer-1"));
    assert_eq!(params.get("plan").map(String::as_str), Some("free"));

    let cloud = build_destination(
        None,
        &[],
        None,
        "https://cloud.generalbots.org",
        "https://login.generalbots.org",
    )
    .expect("cloud fallback");
    assert_eq!(cloud.as_str(), "https://cloud.generalbots.org/dashboard");

    let absolute_redirect_ignored = build_destination(
        Some("https://evil.example/steal"),
        &[],
        Some("https://pragmatismo.generalbots.org"),
        "https://cloud.generalbots.org",
        "https://login.generalbots.org",
    )
    .expect("only relative redirects are honored");
    assert_eq!(
        absolute_redirect_ignored.as_str(),
        "https://pragmatismo.generalbots.org/"
    );
}

#[test]
fn shared_cookie_domain_redirect_carries_no_token() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-host",
        HeaderValue::from_static("login.generalbots.org"),
    );
    let workspace = url::Url::parse("https://pragmatismo.generalbots.org/").expect("url");
    assert!(cookie_authenticates_target(&headers, &workspace));
    let foreign = url::Url::parse("https://custom.example/").expect("url");
    assert!(!cookie_authenticates_target(&headers, &foreign));

    let mut local = HeaderMap::new();
    local.insert(header::HOST, HeaderValue::from_static("localhost:5000"));
    let cloud_local = url::Url::parse("http://localhost:4000/dashboard").expect("url");
    assert!(cookie_authenticates_target(&local, &cloud_local));
    let other_local = url::Url::parse("http://127.0.0.1:4000/dashboard").expect("url");
    assert!(!cookie_authenticates_target(&local, &other_local));

    let clean = workspace.to_string();
    assert!(!clean.contains("token"));
    let hop = suite_sso_hop(&workspace, "SECRET.JWT.VALUE").expect("hop");
    let parsed = url::Url::parse(&hop).expect("hop url");
    assert_eq!(parsed.path(), "/api/auth/suite-sso");
    assert_eq!(parsed.host_str(), Some("pragmatismo.generalbots.org"));
    assert_eq!(
        parsed
            .query_pairs()
            .find(|(key, _)| key == "redirect")
            .map(|(_, value)| value.to_string())
            .as_deref(),
        Some("/")
    );

    let redirect = login_error_redirect("email_unverified", &[("offer".to_string(), "a b".to_string())]);
    assert!(redirect.starts_with("/login?oauth_error=email_unverified"));
    assert!(redirect.contains("offer=a+b") || redirect.contains("offer=a%20b"));
}

#[test]
fn token_errors_map_to_clear_login_states() {
    assert_eq!(token_error_code(OidcTokenError::EmailUnverified), "email_unverified");
    assert_eq!(token_error_code(OidcTokenError::EmailInvalid), "email_unverified");
    assert_eq!(token_error_code(OidcTokenError::DomainNotAllowed), "tenant_not_allowed");
    assert_eq!(token_error_code(OidcTokenError::TenantMismatch), "tenant_not_allowed");
    assert_eq!(token_error_code(OidcTokenError::WrongNonce), "invalid_token");
    assert_eq!(token_error_code(OidcTokenError::InvalidToken), "invalid_token");
}
