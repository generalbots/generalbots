//! #3313 — `GET /api/security/protection/status` must answer an authenticated
//! caller, not only an admin.
//!
//! The Settings › Security panel polls it for every signed-in operator and the
//! payload is read-only host diagnostics (tool name, version, signature age,
//! last scan, running state). Before the explicit rules in
//! `routes_user::rest_routes`, the broad `/api/security/**` Admin/SuperAdmin
//! entry matched first, so a non-admin got a 403 that was reported as part of
//! the "cookie-only sessions are half-accepted" symptom. Everything that
//! mutates the host or lists quarantined files must stay admin-only.

use super::*;

fn user() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "operator@example.com".to_string()).with_role(Role::User)
}

fn admin() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "admin@example.com".to_string()).with_role(Role::Admin)
}

async fn manager() -> RbacManager {
    let manager = RbacManager::with_defaults();
    manager.register_routes(build_default_route_permissions()).await;
    manager
}

#[tokio::test]
async fn protection_status_is_readable_by_any_authenticated_caller() {
    let manager = manager().await;
    for path in [
        "/api/security/protection/status",
        "/api/security/protection/clamav/status",
    ] {
        let decision = manager.check_route_access(path, "GET", &user()).await;
        assert!(
            decision.is_allowed(),
            "GET {path} must be allowed for an authenticated user: {}",
            decision.reason
        );
        assert!(
            manager
                .check_route_access(path, "GET", &admin())
                .await
                .is_allowed(),
            "GET {path} must stay allowed for an admin"
        );
    }
}

#[tokio::test]
async fn protection_status_still_requires_an_identity() {
    let manager = manager().await;
    let anonymous = AuthenticatedUser::anonymous();
    for path in [
        "/api/security/protection/status",
        "/api/security/protection/clamav/status",
    ] {
        let decision = manager.check_route_access(path, "GET", &anonymous).await;
        assert!(
            !decision.is_allowed(),
            "GET {path} must not be anonymous: {}",
            decision.reason
        );
    }
}

#[tokio::test]
async fn protection_mutations_and_quarantine_stay_admin_only() {
    let manager = manager().await;
    for (path, method) in [
        ("/api/security/protection/clamav/install", "POST"),
        ("/api/security/protection/clamav/run", "POST"),
        ("/api/security/protection/clamav/update", "POST"),
        ("/api/security/protection/clamav/enable", "POST"),
        ("/api/security/protection/clamav/quarantine", "GET"),
        ("/api/security/protection/lmd/quarantine", "GET"),
        ("/api/security/fix", "POST"),
    ] {
        let decision = manager.check_route_access(path, method, &user()).await;
        assert!(
            !decision.is_allowed(),
            "{method} {path} must stay admin-only: {}",
            decision.reason
        );
        assert!(
            manager
                .check_route_access(path, method, &admin())
                .await
                .is_allowed(),
            "{method} {path} must stay available to an admin"
        );
    }
}
