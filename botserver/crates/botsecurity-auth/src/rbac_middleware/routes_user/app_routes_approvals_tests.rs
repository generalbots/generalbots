use crate::rbac_middleware::{build_default_route_permissions, RbacManager};
use crate::{AuthenticatedUser, Role};
use uuid::Uuid;

/// #2501 — the approvals prefix must carry every verb in the authenticated
/// catalogue with anonymous access disabled; otherwise default-deny 403s
/// the botconsent approvals router before its handler runs.
#[test]
fn approvals_prefix_is_in_authenticated_catalogue_with_all_verbs() {
    let routes = super::routes();
    for method in ["GET", "POST", "PUT", "DELETE"] {
        assert!(
            routes.iter().any(|r| {
                r.path_pattern == "/api/approvals/**"
                    && r.method == method
                    && !r.allow_anonymous
            }),
            "/api/approvals/** {method} must be in the authenticated catalogue with anonymous disabled"
        );
    }
}

#[tokio::test]
async fn approvals_routes_admit_authenticated_and_deny_anonymous() {
    let manager = RbacManager::with_defaults();
    manager
        .register_routes(build_default_route_permissions())
        .await;
    let user = AuthenticatedUser::new(Uuid::new_v4(), "approver@example.com".to_string())
        .with_role(Role::User);
    let anonymous = AuthenticatedUser::anonymous();

    // Covers all mounted approvals route/method pairs and catalogue-only verbs.
    let cases = [
        ("GET", "/api/approvals"),
        ("POST", "/api/approvals"),
        ("POST", "/api/approvals/sla-sweep"),
        ("GET", "/api/approvals/a1"),
        ("POST", "/api/approvals/a1/route"),
        ("POST", "/api/approvals/a1/delegate"),
        ("POST", "/api/approvals/a1/decide"),
        ("POST", "/api/approvals/a1/sign"),
        ("POST", "/api/approvals/a1/update-content"),
        ("POST", "/api/approvals/a1/check-sla"),
        ("POST", "/api/approvals/a1/publish"),
        ("GET", "/api/approvals/a1/verify"),
        ("PUT", "/api/approvals/a1/decide"),
        ("DELETE", "/api/approvals/a1"),
    ];

    for (method, path) in cases {
        let allowed = manager.check_route_access(path, method, &user).await;
        assert!(
            allowed.is_allowed(),
            "{method} {path} must be allowed for an authenticated user: {}",
            allowed.reason
        );
        let denied = manager.check_route_access(path, method, &anonymous).await;
        assert!(
            !denied.is_allowed(),
            "{method} {path} must be denied for an anonymous caller: {}",
            denied.reason
        );
    }
}
