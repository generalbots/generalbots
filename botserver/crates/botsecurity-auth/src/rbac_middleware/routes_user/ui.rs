//! HTMX UI fragment routes for authenticated users.

use super::super::RoutePermission;

pub(super) fn routes() -> Vec<RoutePermission> {
    vec![
        RoutePermission::new("/api/ui/tasks/**", "GET", "").with_anonymous(true),
        RoutePermission::new("/api/ui/tasks/**", "POST", ""),
        RoutePermission::new("/api/ui/tasks/**", "PUT", ""),
        RoutePermission::new("/api/ui/tasks/**", "PATCH", ""),
        RoutePermission::new("/api/ui/tasks/**", "DELETE", ""),
        RoutePermission::new("/api/ui/calendar/**", "GET", ""),
        RoutePermission::new("/api/ui/calendar/**", "POST", ""),
        RoutePermission::new("/api/ui/drive/**", "GET", ""),
        RoutePermission::new("/api/ui/drive/**", "POST", ""),
        RoutePermission::new("/api/ui/mail/**", "GET", ""),
        RoutePermission::new("/api/ui/mail/**", "POST", ""),
        RoutePermission::new("/api/ui/docs/**", "GET", ""),
        RoutePermission::new("/api/ui/docs/**", "POST", ""),
        RoutePermission::new("/api/ui/paper/**", "GET", ""),
        RoutePermission::new("/api/ui/paper/**", "POST", ""),
        RoutePermission::new("/api/ui/sheet/**", "GET", ""),
        RoutePermission::new("/api/ui/sheet/**", "POST", ""),
        RoutePermission::new("/api/ui/slides/**", "GET", ""),
        RoutePermission::new("/api/ui/slides/**", "POST", ""),
        RoutePermission::new("/api/ui/meet/**", "GET", ""),
        RoutePermission::new("/api/ui/meet/**", "POST", ""),
        RoutePermission::new("/api/ui/research/**", "GET", ""),
        RoutePermission::new("/api/ui/research/**", "POST", ""),
        RoutePermission::new("/api/ui/search", "GET", ""),
        RoutePermission::new("/api/ui/sources/**", "GET", ""),
        RoutePermission::new("/api/ui/sources/**", "POST", ""),
        RoutePermission::new("/api/ui/canvas/**", "GET", ""),
        RoutePermission::new("/api/ui/video/**", "GET", ""),
        RoutePermission::new("/api/ui/player/**", "GET", ""),
        RoutePermission::new("/api/ui/workspaces/**", "GET", ""),
        RoutePermission::new("/api/ui/projects/**", "GET", ""),
        // Project app UI fragments (singular `/api/ui/project/**` — must match
        // the routes registered in src/project/project_ui.rs; the plural
        // `/api/ui/projects/**` entry above does NOT cover these).
        RoutePermission::new("/api/ui/project/**", "GET", ""),
        RoutePermission::new("/api/ui/project/**", "POST", ""),
        RoutePermission::new("/api/ui/goals/**", "GET", ""),
        RoutePermission::new("/api/ui/designer/**", "GET", ""),
        RoutePermission::new("/api/ui/designer/**", "POST", ""),
        RoutePermission::new("/api/ui/designer/**", "DELETE", ""),
        // #2963 — Plugins app (`botdesigner::plugin_manifest::handlers`) mounts
        // GET /api/ui/plugins, POST .../upload, POST .../:id/toggle and
        // DELETE /api/ui/plugins/:id. The prefix was missing from the
        // default-deny matrix, so `handle_list_plugins` never ran and the app
        // opened with a 403.
        //
        // #3383 — installing a plugin changes what this server executes and
        // reaches Drive/signing secrets, so the app is administrator-only. The
        // launcher already hides it from non-admins; the server must not rely
        // on that. A signed-in ordinary user is denied here, before any
        // handler runs, with `Insufficient role` → HTTP 403.
        RoutePermission::new("/api/ui/plugins/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/plugins/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/plugins/**", "DELETE", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/dashboards/**", "GET", ""),
        RoutePermission::new("/api/ui/xrm/**", "GET", ""),
        RoutePermission::new("/api/ui/billing/**", "GET", ""),
        RoutePermission::new("/api/ui/products/**", "GET", ""),
        RoutePermission::new("/api/ui/tickets/**", "GET", ""),
        RoutePermission::new("/api/ui/learn/**", "GET", ""),
        RoutePermission::new("/api/ui/social/**", "GET", ""),
        RoutePermission::new("/api/ui/settings/**", "GET", ""),
        // #4555 — Settings → Model/Knowledge/Limits/Media save with PUT to
        // `/api/ui/settings/*`, but the default-deny catalogue only listed GET.
        // Every admin save was rejected with 403 "No matching route permission
        // found" before the handler (which itself calls require_admin) ran.
        RoutePermission::new("/api/ui/settings/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/ui/autotask/**", "GET", ""),
        // Task creation from the suite's quick-intent box POSTs here; without
        // this rule default-deny returned 403 before the handler ran.
        RoutePermission::new("/api/ui/autotask/**", "POST", ""),
        RoutePermission::new("/api/ui/email/**", "GET", ""),
        RoutePermission::new("/api/ui/email/**", "POST", ""),
        RoutePermission::new("/api/ui/email/**", "DELETE", ""),
        // Search (global FTS index) — any authenticated user
        RoutePermission::new("/api/search/**", "GET", ""),
        RoutePermission::new("/api/search/**", "POST", ""),
        // DNS records (infrastructure) — any authenticated user
        RoutePermission::new("/api/dns/**", "GET", ""),
        RoutePermission::new("/api/dns/**", "POST", ""),
        RoutePermission::new("/api/dns/**", "PUT", ""),
        // o365 (unified office integration) — any authenticated user
        RoutePermission::new("/api/o365/**", "GET", ""),
        RoutePermission::new("/api/o365/**", "POST", ""),
        RoutePermission::new("/api/o365/**", "PUT", ""),
        RoutePermission::new("/api/m365/**", "GET", ""),
        RoutePermission::new("/api/m365/**", "POST", ""),
        RoutePermission::new("/api/m365/**", "PUT", ""),
        RoutePermission::new("/api/meet/**", "GET", ""),
        RoutePermission::new("/api/meet/**", "POST", ""),
        RoutePermission::new("/api/voice/**", "POST", ""),
    ]
}

#[cfg(test)]
mod tests {
    use crate::rbac_middleware::{build_default_route_permissions, RbacManager};
    use crate::{AuthenticatedUser, Role};
    use uuid::Uuid;

    /// The catalogue must admit every verb mounted by
    /// `plugin_manifest::handlers::configure_plugin_routes` to an
    /// administrator and deny a signed-in ordinary user (#3383). Anonymous
    /// access stays closed; tenant scoping is owned by the handler's
    /// server-owned bucket, but role scoping is owned by this matrix.
    #[test]
    fn plugins_prefix_covers_mounted_verbs_with_admin_role() {
        let routes = build_default_route_permissions();
        for method in ["GET", "POST", "DELETE"] {
            let route = routes
                .iter()
                .find(|r| r.path_pattern == "/api/ui/plugins/**" && r.method == method);
            assert!(
                route.is_some(),
                "/api/ui/plugins/** {method} must be in the RBAC catalogue"
            );
            if let Some(route) = route {
                assert!(
                    route.required_roles.iter().any(|role| role == "Admin"),
                    "{method} must require Admin"
                );
                assert!(
                    route.required_roles.iter().any(|role| role == "SuperAdmin"),
                    "{method} must require SuperAdmin too"
                );
                assert!(
                    route.required_permission.is_empty(),
                    "{method} permission gate"
                );
                assert!(!route.allow_anonymous, "{method} must require a session");
            }
        }
    }

    /// Offline decision table: a signed-in admin reaches each endpoint the
    /// Plugins app polls or mutates; a signed-in ordinary user and an anonymous
    /// caller are both denied. The ordinary-user denial is the #3383 gap: the
    /// launcher hid the app, but the API itself accepted any session.
    #[tokio::test]
    async fn plugins_endpoints_allow_admin_and_deny_user_and_anonymous() {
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

        let cases = [
            ("GET", "/api/ui/plugins"),
            ("POST", "/api/ui/plugins/upload"),
            ("POST", "/api/ui/plugins/sample/toggle"),
            ("DELETE", "/api/ui/plugins/sample"),
            ("POST", "/api/ui/plugins/reload"),
        ];
        for (method, path) in cases {
            for privileged in [&admin, &super_admin] {
                let allowed = manager.check_route_access(path, method, privileged).await;
                assert!(
                    allowed.is_allowed(),
                    "{method} {path} must be allowed for an admin: {}",
                    allowed.reason
                );
            }
            let denied = manager.check_route_access(path, method, &user).await;
            assert!(
                !denied.is_allowed(),
                "{method} {path} must be denied for a signed-in non-admin: {}",
                denied.reason
            );
            assert!(
                denied.reason.to_lowercase().contains("role"),
                "{method} {path} must be denied by the role gate, got: {}",
                denied.reason
            );
            let anonymous_denied = manager.check_route_access(path, method, &anonymous).await;
            assert!(
                !anonymous_denied.is_allowed(),
                "{method} {path} must stay closed to anonymous callers"
            );
        }
    }

    /// The wildcard must match the bare list path and its sub-paths, but not a
    /// look-alike prefix that would widen the grant to unrelated endpoints.
    #[test]
    fn plugins_prefix_does_not_match_lookalikes() {
        let routes = build_default_route_permissions();
        let route = routes
            .iter()
            .find(|r| r.path_pattern == "/api/ui/plugins/**" && r.method == "GET");
        assert!(route.is_some(), "plugins GET catalogue entry");
        if let Some(route) = route {
            for path in [
                "/api/ui/plugins",
                "/api/ui/plugins/upload",
                "/api/ui/plugins/sample/toggle",
            ] {
                assert!(route.matches_path(path), "GET {path} must match");
            }
            assert!(!route.matches_path("/api/ui/pluginsx/upload"));
        }
    }

    /// #4722 — the MVP explicitly promises a signed-in user can open the
    /// executive dashboard and Operations view. These read-only paths must
    /// match before the legacy admin-only analytics wildcard; anonymous users
    /// still fail the session check.
    #[tokio::test]
    async fn analytics_mvp_reads_allow_members_and_deny_anonymous() {
        let manager = RbacManager::with_defaults();
        manager
            .register_routes(build_default_route_permissions())
            .await;
        let user = AuthenticatedUser::new(Uuid::new_v4(), "member@example.com".to_string())
            .with_role(Role::User);
        let anonymous = AuthenticatedUser::anonymous();

        for path in [
            "/api/analytics/executive",
            "/api/ui/analytics/executive",
            "/api/analytics/ops/slo",
            "/api/ui/analytics/ops/traffic",
            "/api/ui/analytics/ops/endpoints",
            "/api/ui/analytics/ops/queue",
            "/api/ui/analytics/ops/cost",
        ] {
            let allowed = manager.check_route_access(path, "GET", &user).await;
            assert!(
                allowed.is_allowed(),
                "GET {path} must be allowed for a signed-in member: {}",
                allowed.reason
            );
            let denied = manager.check_route_access(path, "GET", &anonymous).await;
            assert!(!denied.is_allowed(), "GET {path} must stay closed to anonymous callers");
        }
    }

    /// #4555 — signed-in admins must reach Settings saves; ordinary users and
    /// anonymous callers must remain denied by the role/session gate.
    #[tokio::test]
    async fn settings_put_routes_allow_admin_and_deny_user_and_anonymous() {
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

        for path in [
            "/api/ui/settings/model",
            "/api/ui/settings/knowledge",
            "/api/ui/settings/limits",
            "/api/ui/settings/media",
        ] {
            for privileged in [&admin, &super_admin] {
                let allowed = manager.check_route_access(path, "PUT", privileged).await;
                assert!(
                    allowed.is_allowed(),
                    "PUT {path} must be allowed for an admin: {}",
                    allowed.reason
                );
            }
            let denied = manager.check_route_access(path, "PUT", &user).await;
            assert!(!denied.is_allowed(), "PUT {path} must deny ordinary users");
            let anonymous_denied = manager.check_route_access(path, "PUT", &anonymous).await;
            assert!(
                !anonymous_denied.is_allowed(),
                "PUT {path} must stay closed to anonymous callers"
            );
        }
    }

    /// #4752 — Mail cleanup uses `DELETE /api/ui/email/:id/delete`, and the
    /// authenticated fixture endpoint uses `POST /api/ui/email/fixture`. Both
    /// must reach the handler for a signed-in member and stay closed to
    /// anonymous callers.
    #[tokio::test]
    async fn email_ui_fixture_and_delete_routes_match_member_and_deny_anonymous() {
        let manager = RbacManager::with_defaults();
        manager
            .register_routes(build_default_route_permissions())
            .await;
        let user = AuthenticatedUser::new(Uuid::new_v4(), "member@example.com".to_string())
            .with_role(Role::User);
        let anonymous = AuthenticatedUser::anonymous();

        for (method, path) in [
            ("POST", "/api/ui/email/fixture"),
            ("DELETE", "/api/ui/email/2d7f7642-29e1-44a6-995e-e329517cfa78/delete"),
        ] {
            let allowed = manager.check_route_access(path, method, &user).await;
            assert!(
                allowed.is_allowed(),
                "{method} {path} must be allowed for a signed-in member: {}",
                allowed.reason
            );
            let denied = manager.check_route_access(path, method, &anonymous).await;
            assert!(!denied.is_allowed(), "{method} {path} must deny anonymous callers");
        }
    }

}
