//! #3104 — how the platform-depth catalogs meet the executor.
//!
//! The migration importer (#3092) and the translation workspace (#3096) are
//! mounted next to the app routers, but neither prefix existed in the endpoint
//! inventory, so `api.exec` refused every call with "not a registered route"
//! even after `api.find` proposed it. The inventory now declares both prefixes;
//! this module ties that registration to the rich tables so three things agree:
//!
//! * `api.find` keeps the rich entry (parameters + returned JSON) as the only
//!   description of a platform route instead of also listing the bare inventory
//!   row or a derived command name for the same path;
//! * the executor enforces the catalog's admin flag before the loopback hop,
//!   so the two importer writes stay administrator-only even on a deployment
//!   whose `rbac_api_permissions` has no row for `/api/migration` yet;
//! * the guard test fails if a route the catalogs advertise is not registered,
//!   because that is exactly the state in which the model is told about a route
//!   it cannot call.

use super::{canonical_path, migration_verbs, translation_verbs};

/// Every declared platform route as `(method, path, admin_only)`.
fn declared_routes() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    migration_verbs::migration_declared_routes()
        .chain(translation_verbs::translation_declared_routes())
}

/// `Some(admin_only)` when either platform table declares the route, `None`
/// when it belongs to another surface. The path is canonicalised so `:job_id`
/// and `{job_id}` are the same route.
pub(super) fn platform_route_admin(method: &str, path: &str) -> Option<bool> {
    // The executor upper-cases the method after this gate; a lowercase "post"
    // must not slip past the admin classification.
    let method = method.to_ascii_uppercase();
    let path = canonical_path(path);
    declared_routes()
        .find(|(declared_method, declared_path, _)| {
            declared_method.eq_ignore_ascii_case(&method) && canonical_path(declared_path) == path
        })
        .map(|(_, _, admin_only)| admin_only)
}

/// True when a platform table owns the route, regardless of its admin flag.
pub(super) fn platform_route_known(method: &str, path: &str) -> bool {
    platform_route_admin(method, path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The registered-route gate in `api.exec` reads this iterator; a route the
    /// catalogs advertise but the inventory lacks can be found and not run.
    #[test]
    fn every_advertised_route_is_executable_from_chat() {
        let registered: Vec<(&str, &str)> = crate::core::bot::endpoint_inventory::all_routes()
            .map(|route| (route.method, route.path))
            .collect();
        for (method, path, _) in declared_routes() {
            assert!(
                registered
                    .iter()
                    .any(|(m, p)| *m == method && canonical_path(p) == canonical_path(path)),
                "{method} {path} is advertised but not registered, so api.exec rejects it"
            );
        }
    }

    /// `api.find` and `api.exec` are the pair a chat turn uses to reach a
    /// declarative route; if either stopped being chat-executable the catalog
    /// entries would be unreachable even when registered.
    #[test]
    fn the_discovery_and_execution_verbs_are_chat_executable() {
        assert!(super::super::chat_executable::is_chat_executable(
            "api.find"
        ));
        assert!(super::super::chat_executable::is_chat_executable(
            "api.exec"
        ));
    }

    /// Only the two importer writes are administrator-only; every translation
    /// route and every importer read belongs to the caller.
    #[test]
    fn the_catalog_admin_flag_matches_the_routes() {
        assert_eq!(
            platform_route_admin("POST", "/api/migration/import"),
            Some(true)
        );
        assert_eq!(
            platform_route_admin("POST", "/api/migration/import/{import_id}/apply"),
            Some(true)
        );
        // The gate runs before the executor normalises the method, so a
        // lowercase verb must still be classified as a write.
        assert_eq!(
            platform_route_admin("post", "/api/migration/import"),
            Some(true)
        );
        assert_eq!(
            platform_route_admin("GET", "/api/migration/imports"),
            Some(false)
        );
        assert_eq!(
            platform_route_admin("POST", "/api/translation/jobs"),
            Some(false)
        );
        assert_eq!(platform_route_admin("GET", "/api/docs"), None);
    }

    /// A derived command and the rich entry describe the same path; `api.find`
    /// uses this to keep only the rich one.
    #[test]
    fn platform_routes_are_recognised_whatever_the_param_style() {
        // A concrete id is resolved by the executor from the template, so only
        // the template shape matches the table.
        assert!(!platform_route_known(
            "GET",
            "/api/translation/jobs/abc/versions/2"
        ));
        assert!(platform_route_known(
            "GET",
            "/api/translation/jobs/{job_id}"
        ));
        assert!(platform_route_known("GET", "/api/translation/jobs/:job_id"));
        assert!(!platform_route_known("GET", "/api/translation/unknown"));
    }
}
