//! #4240 — AI offer discovery, provider workspace endpoints and the
//! customer usage read contract must be admitted by the default RBAC table
//! while the handlers enforce tenant/provider scopes.

use super::*;
use uuid::Uuid;

fn user() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "tenant-user@example.com".to_string())
        .with_role(Role::User)
}

#[tokio::test]
async fn ai_public_offers_are_browsable_without_a_session() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    let anonymous = AuthenticatedUser::anonymous();
    assert!(
        manager
            .check_route_access("/api/cloud/ai/offers", "GET", &anonymous)
            .await
            .is_allowed(),
        "public AI offers stay readable"
    );
    assert!(
        !manager
            .check_route_access("/api/cloud/ai/offers", "POST", &anonymous)
            .await
            .is_allowed(),
        "anonymous callers cannot publish AI offers"
    );
}

#[tokio::test]
async fn customer_ai_usage_reads_are_admitted_for_authenticated_callers() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    let anonymous = AuthenticatedUser::anonymous();
    let subscription_id = Uuid::new_v4();
    let usage_path = format!("/api/cloud/ai/subscriptions/{subscription_id}/usage");
    for path in [
        "/api/cloud/ai/subscriptions/mine",
        usage_path.as_str(),
        "/api/cloud/ai/provider/usage",
    ] {
        assert!(
            manager.check_route_access(path, "GET", &user()).await.is_allowed(),
            "GET {path} must reach the caller-scoped handler"
        );
        assert!(
            !manager.check_route_access(path, "GET", &anonymous).await.is_allowed(),
            "GET {path} must deny anonymous callers"
        );
    }
    assert!(
        !manager
            .check_route_access(&usage_path, "POST", &user())
            .await
            .is_allowed(),
        "usage reads have no write verb"
    );
}

#[tokio::test]
async fn provider_workspace_ai_offer_pack_and_usage_routes_are_admitted() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    let anonymous = AuthenticatedUser::anonymous();
    let provider = Uuid::new_v4();
    let cases = [
        ("GET", format!("/api/cloud/provider/workspaces/{provider}/ai/offers")),
        ("POST", format!("/api/cloud/provider/workspaces/{provider}/ai/offers")),
        ("POST", format!("/api/cloud/provider/workspaces/{provider}/ai/packs")),
        ("GET", format!("/api/cloud/provider/workspaces/{provider}/ai/usage")),
    ];
    for (method, path) in cases {
        assert!(
            manager.check_route_access(&path, method, &user()).await.is_allowed(),
            "{method} {path} must reach provider grant authorization"
        );
        assert!(
            !manager.check_route_access(&path, method, &anonymous).await.is_allowed(),
            "{method} {path} must deny anonymous callers"
        );
    }
}
