//! #2671 — regression tests for the billing/store/voucher/organization/product
//! surfaces added to the default-deny RBAC matrix.

use super::*;
use uuid::Uuid;

fn user() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "tenant-user@example.com".to_string()).with_role(Role::User)
}

fn admin() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "admin@example.com".to_string()).with_role(Role::Admin)
}

#[tokio::test]
async fn billing_store_state_changes_are_admin_only() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;

    // Only methods that are real state-changing endpoints are registered in
    // the matrix. Unregistered methods are default-denied for *everyone*,
    // which is safe but must not be asserted as "admin allowed".
    let cases: [(&str, &[&str]); 7] = [
        ("/api/billing/invoices", &["POST", "PUT", "DELETE"]),
        ("/api/billing/payments", &["POST", "PUT", "DELETE"]),
        ("/api/products/items", &["POST", "PUT", "DELETE"]),
        ("/api/cloud/store/purchase", &["POST"]),
        ("/api/cloud/vouchers/redeem", &["POST", "PUT", "DELETE"]),
        ("/api/cloud/organizations", &["POST", "PUT", "DELETE"]),
        ("/api/ui/billing/subscription/upgrade", &["POST", "PUT"]),
    ];
    for (path, methods) in cases {
        for method in methods {
            assert!(
                !manager.check_route_access(path, method, &user()).await.is_allowed(),
                "{method} {path} must be denied for a non-admin tenant user"
            );
            assert!(
                manager.check_route_access(path, method, &admin()).await.is_allowed(),
                "{method} {path} must stay allowed for an admin"
            );
        }
    }
}

#[tokio::test]
async fn billing_reads_stay_available_to_tenant_users() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;

    for path in ["/api/billing/invoices", "/api/products/items"] {
        assert!(
            manager.check_route_access(path, "GET", &user()).await.is_allowed(),
            "GET {path} must stay readable for an authenticated tenant user"
        );
    }
}

/// #4233 — the authenticated quote checkout contract must be reachable, while
/// order confirmation and legacy checkout stay admin-scoped and anonymous
/// callers remain denied.
#[tokio::test]
async fn quote_checkout_routes_are_registered_and_scoped() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    let anonymous = AuthenticatedUser::anonymous();
    let quote_id = Uuid::new_v4();
    let get_path = format!("/api/cloud/quotes/{quote_id}");
    let confirm_path = format!("/api/cloud/quotes/{quote_id}/confirm");

    for path in [
        "/api/cloud/offers",
        "/api/cloud/provider/offers",
        get_path.as_str(),
    ] {
        assert!(
            manager.check_route_access(path, "GET", &user()).await.is_allowed(),
            "GET {path} must be reachable by an authenticated tenant user"
        );
        assert!(
            !manager.check_route_access(path, "GET", &anonymous).await.is_allowed(),
            "GET {path} must deny anonymous callers"
        );
    }

    assert!(
        manager
            .check_route_access("/api/cloud/quotes", "POST", &user())
            .await
            .is_allowed(),
        "authenticated buyers may request a server quote"
    );
    assert!(
        !manager
            .check_route_access("/api/cloud/quotes", "POST", &anonymous)
            .await
            .is_allowed(),
        "anonymous callers may not create quotes"
    );

    for path in [confirm_path.as_str(), "/api/cloud/checkout"] {
        assert!(
            !manager.check_route_access(path, "POST", &user()).await.is_allowed(),
            "POST {path} must be denied for a non-admin tenant user"
        );
        assert!(
            manager.check_route_access(path, "POST", &admin()).await.is_allowed(),
            "POST {path} must stay allowed for an admin"
        );
    }
    assert!(
        manager
            .check_route_access("/api/cloud/checkout/success", "GET", &user())
            .await
            .is_allowed(),
        "the verified return page endpoint stays readable for signed-in buyers"
    );
}

/// #4239 — delegated provider workspace routes were mounted without RBAC
/// entries, so every provider staff request hit "No matching route permission
/// found" before the grant check ran. RBAC admits authenticated callers; the
/// handlers still enforce provider grants/scopes and deny anonymous requests.
#[tokio::test]
async fn provider_workspace_routes_are_registered_for_authenticated_staff() {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    let anonymous = AuthenticatedUser::anonymous();
    let provider_id = Uuid::new_v4();
    let reads = [
        "/api/cloud/provider/workspaces".to_string(),
        format!("/api/cloud/provider/workspaces/{provider_id}/overview"),
        format!("/api/cloud/provider/workspaces/{provider_id}/onboarding"),
        format!("/api/cloud/provider/workspaces/{provider_id}/customers"),
        format!("/api/cloud/provider/workspaces/{provider_id}/grants"),
        format!("/api/cloud/provider/workspaces/{provider_id}/products"),
        format!("/api/cloud/provider/workspaces/{provider_id}/billing/invoices"),
    ];
    for path in &reads {
        assert!(
            manager.check_route_access(path, "GET", &user()).await.is_allowed(),
            "GET {path} must reach the provider grant check for an authenticated user"
        );
        assert!(
            !manager.check_route_access(path, "GET", &anonymous).await.is_allowed(),
            "GET {path} must deny anonymous callers"
        );
    }
    let writes = [
        format!("/api/cloud/provider/workspaces/{provider_id}/grants"),
        format!("/api/cloud/provider/workspaces/{provider_id}/offers"),
        format!("/api/cloud/provider/workspaces/{provider_id}/quotes"),
        format!("/api/cloud/provider/workspaces/{provider_id}/financial-actions"),
        format!("/api/cloud/provider/workspaces/{provider_id}/customers/{}/retry", Uuid::new_v4()),
    ];
    for path in &writes {
        assert!(
            manager.check_route_access(path, "POST", &user()).await.is_allowed(),
            "POST {path} must reach provider scope enforcement for an authenticated user"
        );
        assert!(
            !manager.check_route_access(path, "POST", &anonymous).await.is_allowed(),
            "POST {path} must deny anonymous callers"
        );
    }
}
