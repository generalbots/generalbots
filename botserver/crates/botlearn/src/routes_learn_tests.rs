use super::*;
use crate::routes_learn_auth::{enroll_target_user, user_id_from_headers, user_id_from_verified};
use axum::http::HeaderValue;
use botsecurity_core::verified_jwt::VerifiedJwt;

fn headers(auth: &str) -> HeaderMap {
    let mut map = HeaderMap::new();
    map.insert(
        "authorization",
        HeaderValue::from_str(auth).expect("header"),
    );
    map
}

fn verified(sub: &str) -> VerifiedJwt {
    VerifiedJwt {
        sub: sub.to_string(),
        email: None,
        org_id: None,
        branch_id: None,
        bot_id: None,
        roles: Vec::new(),
        exp: chrono::Utc::now().timestamp() + 3600,
        jti: None,
    }
}

#[test]
fn verified_subject_maps_to_a_user_id() {
    let id = "00000000-0000-0000-0000-000000000001";
    assert_eq!(
        user_id_from_verified(&verified(id)),
        Some(Uuid::parse_str(id).expect("uuid"))
    );
    assert_eq!(
        user_id_from_verified(&verified("123456789")),
        Some(Uuid::new_v5(&Uuid::NAMESPACE_DNS, b"zitadel:123456789"))
    );
}

#[test]
fn missing_token_is_anonymous() {
    assert_eq!(user_id_from_headers(&HeaderMap::new()), Uuid::nil());
}

#[test]
fn forged_sub_claim_is_denied() {
    // `alg:none` payload naming a UUID `sub`; the old decoder enrolled the
    // caller as that user (#2773).
    let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjQxMDI0NDQ4MDB9.";
    assert_eq!(
        user_id_from_headers(&headers(&format!("Bearer {forged}"))),
        Uuid::nil()
    );
}

#[test]
fn opaque_session_token_keeps_its_stable_id() {
    let token = "gb_0123456789abcdef_1234567890";
    assert_eq!(
        user_id_from_headers(&headers(&format!("Bearer {token}"))),
        Uuid::new_v5(&Uuid::NAMESPACE_OID, token.as_bytes())
    );
}

#[test]
fn legacy_enroll_accepts_a_matching_body_user() {
    let caller = Uuid::new_v4();
    assert_eq!(enroll_target_user(caller, Some(caller)), Ok(caller));
}

#[test]
fn legacy_enroll_rejects_another_user_in_the_body() {
    // The legacy POST /api/learn/enroll trusted payload.user_id, so a caller
    // could enroll someone else (#911 class). The body must never override the
    // authenticated identity.
    let caller = Uuid::new_v4();
    let victim = Uuid::new_v4();
    let error = enroll_target_user(caller, Some(victim)).expect_err("must reject");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
}

#[test]
fn legacy_enroll_without_a_body_user_uses_the_caller() {
    let caller = Uuid::new_v4();
    assert_eq!(enroll_target_user(caller, None), Ok(caller));
}

#[test]
fn legacy_enroll_ignores_a_nil_body_user() {
    // `#[serde(default)]` turns an omitted `user_id` into the nil UUID.
    let caller = Uuid::new_v4();
    assert_eq!(enroll_target_user(caller, Some(Uuid::nil())), Ok(caller));
}
