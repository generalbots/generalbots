use super::saas_provider_db::{
    actor_email, platform_admin_email_from_request, platform_forbidden,
    verified_platform_admin_email,
};
use super::saas_provider_projection::provider_json;
use crate::saas_provider_policy::{
    requires_impact_confirmation, BranchRef, DomainRecord, OfferReadinessInput, OrgRef,
    ProviderRecord, ProviderRegistrySnapshot,
};
use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use base64::Engine;
use botbilling::commercial::ProviderStatus;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use uuid::Uuid;

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn bearer(email: &str) -> String {
    let secret = botsecurity::botsecurity_core::verified_jwt::resolve_saas_jwt_secret()
        .expect("saas jwt secret");
    let header = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = b64url(
        serde_json::json!({
            "sub": Uuid::from_u128(7).to_string(),
            "email": email,
            "exp": chrono::Utc::now().timestamp() + 300,
        })
        .to_string()
        .as_bytes(),
    );
    let input = format!("{header}.{payload}");
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac");
    mac.update(input.as_bytes());
    format!("{input}.{}", b64url(&mac.finalize().into_bytes()))
}

fn headers_with_bearer(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "authorization",
        format!("Bearer {token}").parse().expect("header"),
    );
    headers
}

fn snapshot() -> ProviderRegistrySnapshot {
    let org = Uuid::from_u128(100);
    let branch = Uuid::from_u128(200);
    ProviderRegistrySnapshot {
        installation_id: Uuid::from_u128(1),
        default_provider_id: None,
        revision: 1,
        organizations: vec![OrgRef {
            id: org,
            slug: "acme".to_string(),
            name: "Acme".to_string(),
            is_active: true,
        }],
        branches: vec![BranchRef {
            id: branch,
            org_id: org,
            name: "Main".to_string(),
            slug: "main".to_string(),
            is_active: true,
        }],
        providers: vec![ProviderRecord {
            id: Uuid::from_u128(10),
            installation_id: Uuid::from_u128(1),
            operating_org_id: org,
            commercial_branch_id: branch,
            slug: "alpha".to_string(),
            display_name: "Alpha".to_string(),
            status: ProviderStatus::Active,
            revision: 3,
            settlement_status: "configured".to_string(),
            offers_published: false,
        }],
        domains: vec![DomainRecord {
            provider_id: Uuid::from_u128(10),
            normalized_host: "shop.example.com".to_string(),
            verified: true,
            revoked: false,
        }],
    }
}

fn offer(status: &str, price: i64, host: Option<&str>) -> OfferReadinessInput {
    OfferReadinessInput {
        id: Uuid::from_u128(50),
        provider_id: Uuid::from_u128(10),
        slug: "starter".to_string(),
        display_name: "Starter".to_string(),
        status: status.to_string(),
        price_cents: price,
        currency: "USD".to_string(),
        delivery_host: host.map(str::to_string),
        revision: 1,
    }
}

#[test]
fn missing_or_forged_headers_never_resolve_a_platform_admin() {
    assert_eq!(verified_platform_admin_email(&HeaderMap::new()), None);
    assert_eq!(
        verified_platform_admin_email(&headers_with_bearer("not-a-jwt")),
        None
    );
    let forged = "eyJhbGciOiJub25lIn0.eyJlbWFpbCI6ImFkbWluQGxvY2FsIn0.";
    assert_eq!(
        verified_platform_admin_email(&headers_with_bearer(forged)),
        None
    );
    assert_eq!(actor_email(&HeaderMap::new()), "unknown");
}

#[test]
fn verified_bearer_exposes_only_its_signed_email() {
    let headers = headers_with_bearer(&bearer("root@example.com"));
    assert_eq!(
        verified_platform_admin_email(&headers).as_deref(),
        Some("root@example.com")
    );
    assert_eq!(actor_email(&headers), "root@example.com");
}

#[test]
fn fragment_admin_email_prefers_verified_bearer_and_accepts_verified_session_extension() {
    let mut user = AuthenticatedUser::new(Uuid::from_u128(7), "root".to_string());
    user.email = Some("root@example.com".to_string());
    assert_eq!(
        platform_admin_email_from_request(&HeaderMap::new(), Some(&user)).as_deref(),
        Some("root@example.com")
    );
    let headers = headers_with_bearer(&bearer("signed@example.com"));
    assert_eq!(
        platform_admin_email_from_request(&headers, Some(&user)).as_deref(),
        Some("signed@example.com")
    );
    let mut no_email = AuthenticatedUser::new(Uuid::from_u128(7), "root".to_string());
    no_email.email = None;
    assert_eq!(platform_admin_email_from_request(&HeaderMap::new(), Some(&no_email)), None);
}

#[test]
fn platform_admin_denial_is_forbidden_json() {
    let (status, body) = platform_forbidden();
    assert_eq!(status, StatusCode::FORBIDDEN);
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(parsed["error"].as_str(), Some("forbidden"));
    assert_eq!(
        parsed["message"].as_str(),
        Some("Platform superadmin access is required.")
    );
}

#[test]
fn provider_projection_derives_readiness_from_real_offers_and_domains() {
    let snapshot = snapshot();
    let provider = snapshot.provider(Uuid::from_u128(10)).expect("provider");
    let json = provider_json(
        &snapshot,
        provider,
        &[offer("published", 1500, Some("shop.example.com"))],
    );
    assert_eq!(json["offer_ready"].as_bool(), Some(true));
    assert_eq!(json["offers_published"].as_bool(), Some(true));
    assert_eq!(json["readiness"]["ready"].as_bool(), Some(true));
    assert_eq!(json["offers"][0]["sale_ready"].as_bool(), Some(true));
    assert_eq!(
        json["domains"][0]["host"].as_str(),
        Some("shop.example.com")
    );
    assert_eq!(
        json["verified_domains"][0].as_str(),
        Some("shop.example.com")
    );
}

#[test]
fn provider_projection_exposes_missing_readiness_reasons() {
    let snapshot = snapshot();
    let provider = snapshot.provider(Uuid::from_u128(10)).expect("provider");
    let json = provider_json(&snapshot, provider, &[offer("draft", 0, None)]);
    assert_eq!(json["offer_ready"].as_bool(), Some(false));
    assert_eq!(json["offers_published"].as_bool(), Some(false));
    let missing = json["readiness"]["missing"].as_array().expect("missing");
    assert!(missing.iter().any(|value| value.as_str() == Some("offer_not_published")));

    let unverified = provider_json(&snapshot, provider, &[offer("published", 0, Some("other.example.com"))]);
    assert_eq!(unverified["offer_ready"].as_bool(), Some(false));
    let missing = unverified["readiness"]["missing"].as_array().expect("missing");
    assert!(missing.iter().any(|value| value.as_str() == Some("domain_unverified")));
}

#[test]
fn impact_confirmation_only_triggers_on_entering_paused_or_retired() {
    assert!(requires_impact_confirmation(
        ProviderStatus::Active,
        ProviderStatus::Paused,
        false
    ));
    assert!(requires_impact_confirmation(
        ProviderStatus::Active,
        ProviderStatus::Retired,
        false
    ));
    assert!(!requires_impact_confirmation(
        ProviderStatus::Active,
        ProviderStatus::Paused,
        true
    ));
    assert!(!requires_impact_confirmation(
        ProviderStatus::Paused,
        ProviderStatus::Paused,
        false
    ));
    assert!(!requires_impact_confirmation(
        ProviderStatus::Draft,
        ProviderStatus::Active,
        false
    ));
}
