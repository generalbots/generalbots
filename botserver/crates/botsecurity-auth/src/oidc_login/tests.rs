//! Offline fixtures for #4593: OIDC state/PKCE/browser binding and strict
//! ID-token validation. No network, server, browser or database is used.

use axum::http::{header::COOKIE, HeaderMap, HeaderValue};
use base64::Engine as _;

use super::id_token::normalize_oidc_email;
use super::*;

const FIXTURE: &str = include_str!("fixtures/id_tokens_4593.json");
const KEY_ID: &str = "fixture-key-1";

fn fixture() -> serde_json::Value {
    serde_json::from_str(FIXTURE).expect("fixture json")
}

fn fixture_key() -> jsonwebtoken::DecodingKey {
    let document = fixture();
    let jwks = document
        .get("jwks")
        .expect("jwks")
        .to_string();
    let keys = keys_from_jwks(&jwks).expect("fixture jwks parses");
    keys.get(KEY_ID).cloned().expect("fixture signing key")
}

fn token(name: &str) -> String {
    fixture()
        .get("tokens")
        .and_then(|tokens| tokens.get(name))
        .and_then(serde_json::Value::as_str)
        .expect("fixture token")
        .to_string()
}

fn google_expectations<'a>(domains: &'a [String]) -> IdTokenExpectations<'a> {
    IdTokenExpectations {
        provider: OidcProvider::Google,
        client_id: "client-google",
        nonce: "google-nonce-4593",
        microsoft_tenant: None,
        allowed_email_domains: domains,
    }
}

fn microsoft_expectations<'a>(
    tenant: Option<&'a str>,
    domains: &'a [String],
) -> IdTokenExpectations<'a> {
    IdTokenExpectations {
        provider: OidcProvider::Microsoft,
        client_id: "client-microsoft",
        nonce: "microsoft-nonce-4593",
        microsoft_tenant: tenant,
        allowed_email_domains: domains,
    }
}

fn verify_google(name: &str, domains: &[String]) -> Result<VerifiedOidcIdentity, OidcTokenError> {
    verify_id_token_with_key(&token(name), &fixture_key(), &google_expectations(domains))
}

fn verify_microsoft(
    name: &str,
    tenant: Option<&str>,
    domains: &[String],
) -> Result<VerifiedOidcIdentity, OidcTokenError> {
    verify_id_token_with_key(
        &token(name),
        &fixture_key(),
        &microsoft_expectations(tenant, domains),
    )
}

#[test]
fn fixture_jwks_parses_and_endpoints_are_fixed() {
    assert_eq!(keys_from_jwks("{}").err(), Some(OidcTokenError::InvalidToken));
    assert_eq!(
        keys_from_jwks(r#"{"keys":[{"kid":"x","kty":"EC"}]}"#).err(),
        Some(OidcTokenError::InvalidToken)
    );
    assert_eq!(
        jwks_uri(OidcProvider::Google, None).ok().as_deref(),
        Some("https://www.googleapis.com/oauth2/v3/certs")
    );
    let tenant = "11111111-1111-4111-8111-111111111111";
    assert_eq!(
        jwks_uri(OidcProvider::Microsoft, Some(tenant)).ok().as_deref(),
        Some("https://login.microsoftonline.com/11111111-1111-4111-8111-111111111111/discovery/v2.0/keys")
    );
    assert_eq!(
        jwks_uri(OidcProvider::Microsoft, Some("common")).ok().as_deref(),
        Some("https://login.microsoftonline.com/common/discovery/v2.0/keys")
    );
    assert_eq!(
        jwks_uri(OidcProvider::Microsoft, Some("not-a-tenant")).err(),
        Some(OidcTokenError::TenantMismatch)
    );
}

#[test]
fn google_valid_token_yields_normalized_verified_identity() {
    let domains = vec!["example.com".to_string()];
    let identity = verify_google("google_valid", &domains).expect("valid google identity");
    assert_eq!(identity.subject, "google-sub-1");
    assert_eq!(identity.email, "alice@example.com");
    assert!(identity.email_verified);
    assert_eq!(identity.name.as_deref(), Some("Alice Example"));
    assert_eq!(identity.tenant_id, None);
}

#[test]
fn microsoft_token_enforces_tenant_and_verified_email_rules() {
    let tenant = "11111111-1111-4111-8111-111111111111";
    let domains = vec!["example.com".to_string()];
    let identity = verify_microsoft("microsoft_valid", Some(tenant), &domains)
        .expect("valid microsoft identity");
    assert_eq!(identity.email, "bob@example.com");
    assert_eq!(identity.tenant_id.as_deref(), Some(tenant));
    assert!(verify_microsoft("microsoft_common_valid", Some("common"), &domains).is_ok());
    assert_eq!(
        verify_microsoft("microsoft_wrong_tenant", Some(tenant), &domains).err(),
        Some(OidcTokenError::TenantMismatch)
    );
    assert_eq!(
        verify_microsoft("microsoft_wrong_issuer", Some(tenant), &domains).err(),
        Some(OidcTokenError::WrongIssuer)
    );
    assert_eq!(
        verify_microsoft("microsoft_unverified", Some(tenant), &domains).err(),
        Some(OidcTokenError::EmailUnverified)
    );
    assert!(verify_microsoft("microsoft_verified_primary_email", Some(tenant), &domains).is_ok());
    assert_eq!(
        verify_microsoft("microsoft_unverified_primary_mismatch", Some(tenant), &domains).err(),
        Some(OidcTokenError::EmailUnverified)
    );
}

#[test]
fn spoof_and_invalid_tokens_are_rejected() {
    let domains = vec!["example.com".to_string()];
    assert_eq!(
        verify_google("google_unverified", &domains).err(),
        Some(OidcTokenError::EmailUnverified)
    );
    assert_eq!(
        verify_google("google_unverified_spoof", &domains).err(),
        Some(OidcTokenError::EmailUnverified)
    );
    assert_eq!(
        verify_google("google_missing_email", &domains).err(),
        Some(OidcTokenError::EmailUnverified)
    );
    assert_eq!(
        verify_google("google_wrong_nonce", &domains).err(),
        Some(OidcTokenError::WrongNonce)
    );
    assert_eq!(
        verify_google("google_wrong_audience", &domains).err(),
        Some(OidcTokenError::InvalidToken)
    );
    assert_eq!(
        verify_google("google_wrong_issuer", &domains).err(),
        Some(OidcTokenError::WrongIssuer)
    );
    assert_eq!(
        verify_google("google_expired", &domains).err(),
        Some(OidcTokenError::Expired)
    );
    assert_eq!(
        verify_google("google_bad_signature", &domains).err(),
        Some(OidcTokenError::InvalidToken)
    );
    assert!(matches!(
        verify_google("google_alg_none", &domains).err(),
        Some(OidcTokenError::UnsupportedAlgorithm) | Some(OidcTokenError::InvalidToken)
    ));
    assert_eq!(
        verify_google("google_disallowed_domain", &domains).err(),
        Some(OidcTokenError::DomainNotAllowed)
    );
}

#[test]
fn email_normalization_rejects_injection_and_invalid_addresses() {
    assert_eq!(
        normalize_oidc_email(" Alice@Example.COM ").as_deref(),
        Some("alice@example.com")
    );
    for bad in [
        "attacker@example.com\",\"email\":\"victim@example.com",
        "a<b@example.com",
        "a\\b@example.com",
        "a@exa mple.com",
        "no-at-sign",
        "two@at@example.com",
        "user@localhost",
    ] {
        assert_eq!(normalize_oidc_email(bad), None, "{bad}");
    }
}

#[test]
fn authorization_url_carries_state_nonce_pkce_and_exact_redirect() {
    let state = "signed-state";
    let nonce = "flow-nonce";
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = pkce_s256_challenge(verifier);
    let redirect_uri = "https://login.generalbots.org/api/cloud/auth/oauth/google/callback";
    let url = build_authorization_url(
        OidcProvider::Google,
        "client-google",
        redirect_uri,
        None,
        state,
        nonce,
        &challenge,
    )
    .expect("authorization url");
    let parsed = url::Url::parse(&url).expect("valid url");
    assert_eq!(parsed.host_str(), Some("accounts.google.com"));
    let params: std::collections::HashMap<String, String> = parsed
        .query_pairs()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    assert_eq!(params.get("state").map(String::as_str), Some(state));
    assert_eq!(params.get("nonce").map(String::as_str), Some(nonce));
    assert_eq!(params.get("code_challenge").map(String::as_str), Some("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
    assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
    assert_eq!(params.get("redirect_uri").map(String::as_str), Some(redirect_uri));
    assert_eq!(params.get("response_type").map(String::as_str), Some("code"));
    assert!(!url.contains("client_secret"));

    let microsoft = build_authorization_url(
        OidcProvider::Microsoft,
        "client-microsoft",
        "https://login.generalbots.org/api/cloud/auth/oauth/microsoft/callback",
        Some("common"),
        state,
        nonce,
        &challenge,
    )
    .expect("microsoft authorization url");
    assert!(microsoft.starts_with(
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"
    ));
    assert_eq!(
        build_authorization_url(
            OidcProvider::Microsoft,
            "client",
            "https://login.example/callback",
            Some("bad-tenant"),
            state,
            nonce,
            &challenge,
        )
        .err(),
        Some(OidcProviderError::InvalidTenant)
    );
}

#[test]
fn pkce_challenge_matches_rfc7636_vector() {
    assert_eq!(
        pkce_s256_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn signed_state_round_trips_and_rejects_forgery_or_expiry() {
    let signer = FlowSigner::from_secret(&derive_signing_key("unit-test-jwt-secret"))
        .expect("signer");
    let state = OidcFlowState::new(
        "google",
        Some("/suite/desktop.html".to_string()),
        vec![
            ("offer".to_string(), "offer-1".to_string()),
            ("plan".to_string(), "free".to_string()),
        ],
    );
    let signed = signer.sign(&state).expect("sign");
    let verified = signer.verify(&signed).expect("verify");
    assert_eq!(verified, state);
    assert_eq!(verified.provider, "google");
    assert_eq!(verified.public_query.len(), 2);
    assert_eq!(verified.pkce_verifier.len(), 64);

    let forged = FlowSigner::from_secret(&derive_signing_key("other-secret"))
        .expect("other signer")
        .sign(&state)
        .expect("sign forged");
    assert_eq!(signer.verify(&forged).err(), Some(FlowStateError::BadSignature));

    let mut parts: Vec<String> = signed.split('.').map(str::to_string).collect();
    let mut payload: serde_json::Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&parts[1])
            .expect("payload"),
    )
    .expect("json");
    payload["redirect_after"] = serde_json::Value::String("https://evil.example".to_string());
    parts[1] = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&payload).expect("json"),
    );
    assert_eq!(
        signer.verify(&parts.join(".")).err(),
        Some(FlowStateError::BadSignature)
    );

    let now = state.created_at;
    let mut expired = state.clone();
    expired.created_at = now - OIDC_FLOW_TTL_SECS - 1;
    let expired_token = signer.sign(&expired).expect("sign expired");
    assert_eq!(
        signer.verify_at(&expired_token, now).err(),
        Some(FlowStateError::Expired)
    );
    assert!(FlowSigner::from_secret(b"").is_err());
}

#[test]
fn nonce_is_browser_bound_single_use_and_cookie_is_httponly() {
    let state = OidcFlowState::new("google", None, Vec::new());
    let now = state.created_at;
    register_nonce(&state.nonce, now);
    assert!(is_nonce_pending(&state.nonce, now));

    let mut wrong = HeaderMap::new();
    wrong.insert(
        COOKIE,
        HeaderValue::from_static("gb_oidc_nonce=another-browser-nonce"),
    );
    assert_eq!(
        verify_browser_nonce(&HeaderMap::new(), &state.nonce, now),
        Err(FlowBindingError::MissingCookie)
    );
    assert_eq!(
        verify_browser_nonce(&wrong, &state.nonce, now),
        Err(FlowBindingError::CookieMismatch)
    );
    assert!(is_nonce_pending(&state.nonce, now));

    let cookie = nonce_cookie(&state.nonce).expect("nonce cookie");
    let cookie_text = cookie.to_str().expect("ascii");
    assert!(cookie_text.contains("HttpOnly"));
    assert!(cookie_text.contains("Secure"));
    assert!(cookie_text.contains("SameSite=Lax"));
    assert!(cookie_text.contains("Path=/api/cloud/auth/oauth"));
    assert!(cookie_text.contains("Max-Age=600"));

    let mut headers = HeaderMap::new();
    headers.insert(
        COOKIE,
        HeaderValue::from_str(&format!(
            "theme=dark; {}={}; trailing=1",
            FLOW_COOKIE,
            state.nonce
        ))
        .expect("cookie header"),
    );
    assert_eq!(verify_browser_nonce(&headers, &state.nonce, now), Ok(()));
    assert_eq!(
        verify_browser_nonce(&headers, &state.nonce, now),
        Err(FlowBindingError::Replay)
    );
    assert!(!is_nonce_pending(&state.nonce, now));
    assert_eq!(cookie_value(&headers, "absent"), None);
    let clear = clear_nonce_cookie().expect("clear cookie");
    assert!(clear.to_str().expect("ascii").contains("Max-Age=0"));
}

#[test]
fn expired_nonce_is_rejected() {
    let nonce = "expired-nonce-4593";
    let now = 1_700_000_000;
    register_nonce(nonce, now - OIDC_FLOW_TTL_SECS - 1);
    assert!(!consume_flow_nonce(nonce, now));
    register_nonce(nonce, now);
    assert!(consume_flow_nonce(nonce, now));
    assert!(!consume_flow_nonce("", now));
}
