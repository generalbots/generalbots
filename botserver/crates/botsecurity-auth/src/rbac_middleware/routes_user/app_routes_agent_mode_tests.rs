//! #3246 — Settings → Agent Mode route catalogue tests.
use crate::rbac_middleware::{build_default_route_permissions, RbacManager};
use crate::{AuthenticatedUser, Role};
use uuid::Uuid;

/// The Agent Mode panel mounts GET/PUT /api/ui/agent-mode/settings behind
/// auth. Before #3246 the default-deny catalogue had no entry, so an org admin
/// got 403 "No matching route permission found" and the five runtime fields
/// never rendered. The handler still enforces require_admin.
#[test]
fn agent_mode_verbs_are_in_authenticated_catalogue_without_anonymous() {
    let routes = super::routes();
    for method in ["GET", "PUT"] {
        assert!(
            routes.iter().any(|r| {
                r.path_pattern == "/api/ui/agent-mode/**"
                    && r.method == method
                    && !r.allow_anonymous
            }),
            "/api/ui/agent-mode/** {method} must be in the authenticated catalogue with anonymous disabled"
        );
    }
}

#[tokio::test]
async fn agent_mode_catalogue_admits_authenticated_and_denies_anonymous() {
    let manager = RbacManager::with_defaults();
    manager
        .register_routes(build_default_route_permissions())
        .await;
    let admin = AuthenticatedUser::new(Uuid::new_v4(), "admin@example.com".to_string())
        .with_role(Role::Admin);
    let anonymous = AuthenticatedUser::anonymous();

    for method in ["GET", "PUT"] {
        let allowed = manager
            .check_route_access("/api/ui/agent-mode/settings", method, &admin)
            .await;
        assert!(
            allowed.is_allowed(),
            "{method} /api/ui/agent-mode/settings must be allowed for an authenticated admin: {}",
            allowed.reason
        );
        let denied = manager
            .check_route_access("/api/ui/agent-mode/settings", method, &anonymous)
            .await;
        assert!(
            !denied.is_allowed(),
            "{method} /api/ui/agent-mode/settings must be denied for an anonymous caller"
        );
    }
}
