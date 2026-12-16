//! #3327 — legacy XRM → GB capability parity and the pre-rename `/api/crm/*`
//! shims.
//!
//! #3329 renamed the application (and its API) from CRM to XRM. Two things
//! outlive the rename and both are handled here:
//!
//! 1. **Old callers.** Clients and saved scripts still address the surface as
//!    `/api/crm/...`. Every retired path answers `410 Gone` with the canonical
//!    `/api/xrm/...` path — the same contract `/api/sales/*` uses (#2540,
//!    [`crate::routes_sales`]). A legacy caller never gets a bare `404`, and the
//!    replacement is one field away.
//! 2. **Parity.** [`CAPABILITIES`] records, for every capability the legacy XRM
//!    offered, the GB module that ships it today and the route that proves it.
//!    The tests pin the table to [`SHIPPED_ROUTES`], so a rename, a removal or
//!    an omission fails the build instead of surfacing as a missing screen.
//!
//! The database-side parity (legacy tables, archive-only decisions) lives with
//! the migration connector: `main_module::migration::xrm::map`.

mod capabilities;

pub use capabilities::{Capability, Coverage, CAPABILITIES, SHIPPED_ROUTES};

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::any,
    Json, Router,
};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::CrateState;

/// The retired API prefix.
pub const LEGACY_PREFIX: &str = "/api/crm";
/// The canonical API prefix the same capability ships under today.
pub const CANONICAL_PREFIX: &str = "/api/xrm";

/// Map a retired `/api/crm...` path to its canonical `/api/xrm...` equivalent.
///
/// Only the exact prefix or its `/`-separated children are rewritten:
/// `/api/crmx/...` and `/api/crmfoo` belong to no XRM surface and stay `None`.
pub fn canonical_for(path: &str) -> Option<String> {
    if path == LEGACY_PREFIX {
        return Some(CANONICAL_PREFIX.to_string());
    }
    let suffix = path.strip_prefix(LEGACY_PREFIX)?;
    if !suffix.starts_with('/') {
        return None;
    }
    Some(format!("{CANONICAL_PREFIX}{suffix}"))
}

fn gone_body(canonical: &str) -> Value {
    json!({
        "error": "gone",
        "status": 410,
        "canonical": canonical,
        "message": format!(
            "This /api/crm/* endpoint is retired. Use {canonical} instead."
        ),
    })
}

fn gone_response(canonical: &str) -> Response {
    (StatusCode::GONE, Json(gone_body(canonical))).into_response()
}

/// `410 Gone` with the canonical path for any retired `/api/crm/*` request.
async fn legacy_gone(uri: axum::http::Uri) -> Response {
    let canonical = canonical_for(uri.path()).unwrap_or_else(|| CANONICAL_PREFIX.to_string());
    gone_response(&canonical)
}

/// Mount the pre-#3329 `/api/crm/*` surface as hint-bearing tombstones.
pub fn configure_legacy_routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route(LEGACY_PREFIX, any(legacy_gone))
        .route("/api/crm/*path", any(legacy_gone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_crm_paths_map_to_the_canonical_xrm_path() {
        assert_eq!(
            canonical_for("/api/crm/accounts").as_deref(),
            Some("/api/xrm/accounts")
        );
        assert_eq!(
            canonical_for("/api/crm/accounts/search").as_deref(),
            Some("/api/xrm/accounts/search")
        );
        assert_eq!(canonical_for("/api/crm").as_deref(), Some("/api/xrm"));
    }

    /// #3329 — the tombstone is generic on purpose: every child of the retired
    /// prefix keeps its suffix below `/api/xrm`, including nested paths and
    /// children no XRM screen exposes today (`tickets`). The rewrite is a prefix
    /// map, not a per-path allow-list, so an unknown child still gets a hint
    /// that never points back at the retired prefix.
    #[test]
    fn every_retired_crm_child_maps_to_its_xrm_sibling() {
        // Top-level children observed on the pre-#3329 surface.
        const CHILDREN: &[&str] = &[
            "accounts",
            "activities",
            "ai",
            "audit",
            "campaigns",
            "contact",
            "contacts",
            "count",
            "deals",
            "email",
            "leads",
            "lists",
            "metrics",
            "opportunities",
            "orders",
            "pipeline",
            "quotes",
            "revenue",
            "search",
            "segments",
            "stats",
            "templates",
            "whatsapp",
        ];
        for child in CHILDREN {
            let retired = format!("/api/crm/{child}");
            assert_eq!(
                canonical_for(&retired),
                Some(format!("/api/xrm/{child}")),
                "{retired} must map to /api/xrm/{child}"
            );
        }
        // Nested children and static leaves keep the same shape.
        for retired in [
            "/api/crm/campaigns/42/send",
            "/api/crm/lists/7/members",
            "/api/crm/pipeline/stages",
            "/api/crm/contact/by-email/a@example.com",
            "/api/crm/tickets",
        ] {
            assert_eq!(
                canonical_for(retired),
                Some(retired.replacen(LEGACY_PREFIX, CANONICAL_PREFIX, 1)),
                "{retired} must map to its /api/xrm sibling"
            );
        }
    }

    #[test]
    fn lookalike_prefixes_are_not_rewritten() {
        assert_eq!(canonical_for("/api/crmx/accounts"), None);
        assert_eq!(canonical_for("/api/crmfoo"), None);
        assert_eq!(canonical_for("/api/xrm/accounts"), None);
        assert_eq!(canonical_for("/apicrm"), None);
    }

    #[test]
    fn retired_prefix_answers_410_with_the_canonical_hint() {
        let response = gone_response("/api/xrm/accounts");
        assert_eq!(response.status(), StatusCode::GONE);
        let body = gone_body("/api/xrm/accounts");
        assert_eq!(body["error"], "gone");
        assert_eq!(body["status"], 410);
        assert_eq!(body["canonical"], "/api/xrm/accounts");
        assert!(body["message"]
            .as_str()
            .is_some_and(|message| message.contains("/api/xrm/accounts")));
    }

    #[test]
    fn shipped_capabilities_name_a_known_route() {
        for capability in CAPABILITIES
            .iter()
            .filter(|capability| capability.coverage == Coverage::Shipped)
        {
            assert!(
                SHIPPED_ROUTES.contains(&capability.route),
                "{} names {}, which is not in SHIPPED_ROUTES",
                capability.legacy,
                capability.route
            );
        }
    }

    #[test]
    fn non_shipped_capabilities_carry_no_route() {
        for capability in CAPABILITIES.iter().filter(|capability| {
            matches!(capability.coverage, Coverage::Gap | Coverage::ArchiveOnly)
        }) {
            assert_eq!(
                capability.route, "—",
                "{} must not name a route",
                capability.legacy
            );
        }
    }

    #[test]
    fn the_gap_list_is_explicit_and_limited() {
        let gaps: Vec<&str> = CAPABILITIES
            .iter()
            .filter(|capability| capability.coverage == Coverage::Gap)
            .map(|capability| capability.legacy)
            .collect();
        assert_eq!(gaps, ["free_notes"]);
    }

    #[test]
    fn every_legacy_capability_has_one_owner() {
        let mut legacy: Vec<&str> = CAPABILITIES
            .iter()
            .map(|capability| capability.legacy)
            .collect();
        legacy.sort_unstable();
        legacy.dedup();
        assert_eq!(
            legacy.len(),
            CAPABILITIES.len(),
            "duplicate legacy capability"
        );
        assert!(
            SHIPPED_ROUTES
                .iter()
                .all(|route| route.starts_with("/api/")),
            "every shipped route must be an /api path"
        );
        for capability in CAPABILITIES {
            assert!(!capability.owner.trim().is_empty());
        }
    }

    #[test]
    fn legacy_router_builds_offline() {
        let _router = configure_legacy_routes();
    }
}
