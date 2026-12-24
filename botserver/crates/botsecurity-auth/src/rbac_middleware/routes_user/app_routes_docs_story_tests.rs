//! #4681/#4792 — RBAC/default-route parity for the Docs story-patch endpoint.

use crate::rbac_middleware::{build_default_route_permissions, RbacManager};
use crate::{AuthenticatedUser, Role};
use uuid::Uuid;

const STORY_PATH: &str = "/api/docs/docx/story-patch";

#[test]
fn story_patch_is_in_the_authenticated_docs_post_catalogue() {
    let routes = build_default_route_permissions();
    let rule = routes
        .iter()
        .find(|route| {
            route.path_pattern == "/api/docs/**"
                && route.method == "POST"
                && !route.allow_anonymous
        })
        .expect("POST /api/docs/** must be in the authenticated RBAC catalogue");
    assert!(
        rule.matches_path(STORY_PATH),
        "the Docs POST wildcard must cover {STORY_PATH}"
    );
    assert!(
        rule.required_roles.is_empty(),
        "story-patch is owner/tenant-scoped in the handler, not admin-only"
    );
}

#[tokio::test]
async fn story_patch_admits_authenticated_users_and_denies_anonymous() {
    let manager = RbacManager::with_defaults();
    manager
        .register_routes(build_default_route_permissions())
        .await;
    let user = AuthenticatedUser::new(Uuid::new_v4(), "member@example.com".to_string())
        .with_role(Role::User);

    let allowed = manager.check_route_access(STORY_PATH, "POST", &user).await;
    assert!(
        allowed.is_allowed(),
        "POST {STORY_PATH} must reach the handler for an authenticated user: {}",
        allowed.reason
    );
    let denied = manager
        .check_route_access(STORY_PATH, "POST", &AuthenticatedUser::anonymous())
        .await;
    assert!(
        !denied.is_allowed(),
        "POST {STORY_PATH} must stay closed to anonymous callers"
    );
}
