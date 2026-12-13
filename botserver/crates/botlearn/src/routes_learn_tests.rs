use super::*;
use axum::http::HeaderValue;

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
    assert_eq!(
        identity(&HeaderMap::new(), &AuthenticatedUser::anonymous())
            .unwrap_err()
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[test]
fn forged_sub_claim_is_denied() {
    // `alg:none` payload naming a UUID `sub`; the old decoder enrolled the
    // caller as that user (#2773).
    let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjQxMDI0NDQ4MDB9.";
    assert_eq!(
        identity(
            &headers(&format!("Bearer {forged}")),
            &AuthenticatedUser::anonymous()
        )
        .unwrap_err()
        .0,
        StatusCode::UNAUTHORIZED
    );
}

#[test]
fn opaque_token_needs_a_verified_session() {
    assert!(identity(
        &headers("Bearer gb_unverified"),
        &AuthenticatedUser::anonymous()
    )
    .is_err());
}

#[test]
fn cookie_session_uses_verified_user_and_tenant() {
    let mut user = AuthenticatedUser::new(Uuid::new_v4(), "learner".into());
    user.organization_id = Some(Uuid::new_v4());
    assert_eq!(
        identity(&HeaderMap::new(), &user),
        Ok((user.user_id, user.organization_id))
    );
}

#[test]
fn opaque_session_token_keeps_its_verified_id() {
    let user = AuthenticatedUser::new(Uuid::new_v4(), "learner".into());
    let opaque = headers("Bearer gb_opaque_session");
    assert_eq!(identity(&opaque, &user), Ok((user.user_id, user.organization_id)));
    assert!(identity(&opaque, &AuthenticatedUser::anonymous()).is_err());
}
