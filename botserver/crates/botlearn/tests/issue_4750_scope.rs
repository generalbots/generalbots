//! The cache hook is process-wide. Keep this test in its own integration binary.
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use botlearn::routes_learn_auth::require_user;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::{canonical_identity::canonical_user_id, tenant, SessionCacheEntry};
use uuid::Uuid;

#[test]
fn opaque_cookie_and_bearer_keep_learner_and_organization_together() -> Result<(), String> {
    let org = Uuid::new_v4();
    let subject = "123456789";
    let alice = canonical_user_id(subject).ok_or("missing test identity")?;
    let bob = Uuid::new_v4();
    let session = format!("gb_{}", Uuid::new_v4());
    let mut cookie = HeaderMap::new();
    cookie.insert("cookie", HeaderValue::from_str(&format!("gb-access-token={session}"))
        .map_err(|_| "invalid test cookie")?);
    let mut bearer = HeaderMap::new();
    bearer.insert("authorization", HeaderValue::from_str(&format!("Bearer {session}"))
        .map_err(|_| "invalid test bearer")?);
    botsecurity_core::set_session_cache_lookup(Box::new(move |key| {
        (key == session.as_str()).then(|| SessionCacheEntry {
            user_id: subject.into(),
            email: String::new(),
            roles: Vec::new(),
            organization_id: Some(org),
            is_api_key: false,
        })
    }));
    let learner = AuthenticatedUser::new(alice, String::new()).with_organization(org);
    let different_account = AuthenticatedUser::new(bob, String::new()).with_organization(org);
    let different_org = AuthenticatedUser::new(alice, String::new()).with_organization(Uuid::new_v4());
    for mut request in [cookie, bearer] {
        request.insert("x-branch-id", HeaderValue::from_static("untrusted"));
        request.insert("x-user-id", HeaderValue::from_static("untrusted"));
        assert_eq!(tenant::branch_from_claims(&request), None);
        assert_eq!(tenant::org_from_request(&request), Some(org));
        assert_eq!(require_user(&request, &AuthenticatedUser::anonymous()), Ok(alice));
        assert_eq!(require_user(&request, &learner), Ok(alice));
        for mismatch in [&different_account, &different_org] {
            assert!(matches!(require_user(&request, mismatch), Err((StatusCode::UNAUTHORIZED, _))));
        }
    }
    Ok(())
}
