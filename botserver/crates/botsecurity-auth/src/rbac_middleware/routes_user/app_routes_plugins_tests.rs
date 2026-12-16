//! #3383 — the Plugin Manager page is administrator-only.
//!
//! Split from `app_routes.rs` to respect the 450-line file limit. The specific
//! `/suite/plugins` rules must be evaluated before the broad `/suite/**` grant,
//! because `check_route_access` returns on the first matching entry.

use crate::rbac_middleware::{build_default_route_permissions, RbacManager};
use crate::{AuthenticatedUser, Role};
use uuid::Uuid;

#[test]
fn plugin_suite_rules_precede_the_generic_suite_wildcard() {
    let routes = build_default_route_permissions();
    let specific = routes
        .iter()
        .position(|r| r.path_pattern == "/suite/plugins/**" && r.method == "GET")
        .expect("GET /suite/plugins/** must be in the RBAC catalogue");
    let wildcard = routes
        .iter()
        .position(|r| r.path_pattern == "/suite/**" && r.method == "GET")
        .expect("GET /suite/** must be in the RBAC catalogue");
    assert!(
        specific < wildcard,
        "the plugin-only rule must precede /suite/** or the wildcard shadows it"
    );

    for pattern in ["/suite/plugins", "/suite/plugins/**"] {
        let route = routes
            .iter()
            .find(|r| r.path_pattern == pattern && r.method == "GET")
            .unwrap_or_else(|| panic!("GET {pattern} must be in the RBAC catalogue"));
        assert!(
            route.required_roles.iter().any(|role| role == "Admin"),
            "GET {pattern} must require Admin"
        );
        assert!(
            route.required_roles.iter().any(|role| role == "SuperAdmin"),
            "GET {pattern} must require SuperAdmin"
        );
        assert!(
            !route.allow_anonymous,
            "GET {pattern} must require a session"
        );
    }
}

#[tokio::test]
async fn plugin_suite_page_denies_non_admin_before_the_wildcard() {
    let manager = RbacManager::with_defaults();
    manager
        .register_routes(build_default_route_permissions())
        .await;

    let admin = AuthenticatedUser::new(Uuid::new_v4(), "admin@example.com".to_string())
        .with_role(Role::Admin);
    let super_admin = AuthenticatedUser::new(Uuid::new_v4(), "root@example.com".to_string())
        .with_role(Role::SuperAdmin);
    let user = AuthenticatedUser::new(Uuid::new_v4(), "user@example.com".to_string())
        .with_role(Role::User);
    let anonymous = AuthenticatedUser::anonymous();

    for (path, expected_rule) in [
        ("/suite/plugins", "/suite/plugins"),
        ("/suite/plugins/plugins.html", "/suite/plugins/**"),
        ("/suite/plugins/plugins-workflow.js", "/suite/plugins/**"),
    ] {
        for privileged in [&admin, &super_admin] {
            let allowed = manager.check_route_access(path, "GET", privileged).await;
            assert!(
                allowed.is_allowed(),
                "GET {path} must be allowed for an admin: {}",
                allowed.reason
            );
            assert_eq!(
                allowed.matched_rule.as_deref(),
                Some(expected_rule),
                "GET {path} must hit the plugin rule, not /suite/**"
            );
        }
        let denied = manager.check_route_access(path, "GET", &user).await;
        assert!(
            !denied.is_allowed(),
            "GET {path} must be denied for a signed-in non-admin: {}",
            denied.reason
        );
        assert!(
            denied.reason.to_lowercase().contains("role"),
            "GET {path} must be denied by the role gate, got: {}",
            denied.reason
        );
        let anonymous_denied = manager.check_route_access(path, "GET", &anonymous).await;
        assert!(
            !anonymous_denied.is_allowed(),
            "GET {path} must stay closed to anonymous callers"
        );
    }

    // The generic suite wildcard must still admit an ordinary user elsewhere,
    // otherwise the admin rule made every app administrator-only.
    let docs = manager
        .check_route_access("/suite/docs/docs.html", "GET", &user)
        .await;
    assert!(
        docs.is_allowed(),
        "GET /suite/docs/docs.html must stay available: {}",
        docs.reason
    );
    assert_eq!(docs.matched_rule.as_deref(), Some("/suite/**"));
}
