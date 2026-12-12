//! Platform-depth routes: sandbox backends, the translation workspace and the
//! migration importer.
//!
//! These families were mounted by the router and absent from the default-deny
//! catalogue, so every role — admin included — received 403 "No matching route
//! permission found" before the handler ran. Proven live on #3100: the sandbox
//! selector card rendered empty and `POST /api/translation/jobs` could not
//! create a draft; and on #3092: `GET /api/migration/inventory` answered 403.
//! The handlers keep their own ownership, tenant and admin checks; this table
//! only lets an authenticated caller reach them.

use super::super::RoutePermission;

pub(super) fn routes() -> Vec<RoutePermission> {
    vec![
        // #3100 — the suite Settings sandbox selector reads the backend list and
        // the conversation's current choice, and writes the choice back.
        RoutePermission::new("/api/sandbox/backends", "GET", ""),
        RoutePermission::new("/api/sandbox/selection", "GET", ""),
        RoutePermission::new("/api/sandbox/session", "PUT", ""),
        // #3100/#3096 — the translation workspace: detect, glossaries, drafts,
        // per-segment saves, translate stream, approve and restore a version.
        // A caller only ever reaches its own jobs; the handlers enforce that.
        RoutePermission::new("/api/translation/**", "GET", ""),
        RoutePermission::new("/api/translation/**", "POST", ""),
        RoutePermission::new("/api/translation/**", "PUT", ""),
        RoutePermission::new("/api/translation/**", "PATCH", ""),
        RoutePermission::new("/api/translation/**", "DELETE", ""),
        // #3092 — the migration importer. Reads (inventory, history, report,
        // audit) belong to the caller's tenant; the two writes are admin-only
        // in the handlers (`require_admin`) and idempotent per bundle.
        RoutePermission::new("/api/migration/**", "GET", ""),
        RoutePermission::new("/api/migration/**", "POST", ""),
        // #3325 — the migration console's job-scoped XRM surface
        // (`/api/migrations/:id/inventory|map|dry-run|cutover|manifest`). The
        // handlers repeat the admin and tenant-organization checks.
        RoutePermission::new("/api/migrations/**", "GET", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/migrations/**", "POST", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
        RoutePermission::new("/api/migrations/**", "PUT", "")
            .with_roles(vec!["Admin".into(), "SuperAdmin".into()]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The importer is reachable through the default-deny table for both verbs
    /// it mounts. Without these rows every role got 403 before the handler,
    /// even though the handlers repeat the tenant and admin checks.
    #[test]
    fn the_migration_importer_routes_are_reachable() {
        let routes = routes();
        let has = |method: &str, path: &str| {
            routes
                .iter()
                .any(|route| route.method == method && route.matches_path(path))
        };
        assert!(has("GET", "/api/migration/inventory"));
        assert!(has("GET", "/api/migration/imports"));
        assert!(has("GET", "/api/migration/import/abc/report"));
        assert!(has("GET", "/api/migration/import/abc/audit"));
        assert!(has("POST", "/api/migration/import"));
        assert!(has("POST", "/api/migration/import/abc/apply"));
        // #3325 — the XRM cutover console under the plural job namespace.
        assert!(has("GET", "/api/migrations/abc/inventory"));
        assert!(has("POST", "/api/migrations/abc/inventory"));
        assert!(has("PUT", "/api/migrations/abc/map"));
        assert!(has("POST", "/api/migrations/abc/dry-run"));
        assert!(has("GET", "/api/migrations/abc/cutover"));
        assert!(has("POST", "/api/migrations/abc/cutover/approve"));
        assert!(has("GET", "/api/migrations/abc/decommission/manifest"));
    }
}
