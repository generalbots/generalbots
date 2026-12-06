//! #3104 — the migration importer surface as the catalog declares it.
//!
//! `crate::main_module::migration` (#3092) exports `command_catalog()`, but
//! nothing merged it, so the guided importer was reachable only from the
//! browser. This table is that merge: every importer route with the parameters
//! it takes and the JSON it answers, so `api.find` can propose a real route
//! instead of a plausible-looking one.
//!
//! The two writes are admin-only, the same class as a schema change or a
//! connector write: they add skills, memories and files to a bot. A regular
//! session sees a shorter manifest and is refused server-side when it tries one
//! (the executor applies the catalog's admin flag in `platform_routes.rs`). The
//! reads stay open, so any session can still list what an import did.

use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::core::bot::api_catalog::{score_tokens, tokens_of};

/// One importer route as the catalog advertises it.
pub struct MigrationEndpoint {
    pub(super) method: &'static str,
    pub(super) path: &'static str,
    pub(super) summary: &'static str,
    pub(super) params: &'static [(&'static str, &'static str)],
    pub(super) returns: &'static str,
    pub(super) admin_only: bool,
}

/// The importer REST surface: the inventory that documents the accepted shape,
/// one upload that only plans, one apply that writes, and the three reads that
/// report what happened.
pub const MIGRATION_ENDPOINTS: &[MigrationEndpoint] = &[
    MigrationEndpoint {
        method: "GET",
        path: "/api/migration/inventory",
        summary: "what a migration import can carry: accepted bundle shape, the four sections, their target and limit, the item statuses and the refusal codes",
        params: &[],
        returns: "{format, version, layout:[entry], sections:[{kind, entry, target, limit, description}], limits:{bundle_bytes, messages_per_conversation}, statuses:[{status, phase, meaning}], refusals:[{code, when}], reasons:[{code, when}], flow:[endpoint]}",
        admin_only: false,
    },
    MigrationEndpoint {
        method: "POST",
        path: "/api/migration/import",
        summary: "upload an external assistant export bundle and answer its dry-run plan; nothing is imported",
        params: &[
            ("bot_id", "target bot; omitted means the bot of the caller's most recent session"),
            ("bundle_base64", "the export bundle (.zip) as base64"),
            ("filename", "the bundle's file name, as the browser sent it"),
        ],
        returns: "{import_id, phase:\"dry-run\", dry_run:{phase, source, bundle_sha256, bundle_bytes, planned_at, items:[{kind, source_key, label, status, reason, reason_code, fingerprint, bytes, target}], counts, totals:{total, new, duplicate, rejected, imported, skipped, failed, bytes}}}",
        admin_only: true,
    },
    MigrationEndpoint {
        method: "POST",
        path: "/api/migration/import/:import_id/apply",
        summary: "apply a dry-run plan; idempotent, so a second apply creates no duplicates",
        params: &[
            ("import_id", "the id the upload answered with"),
            ("bot_id", "target bot when the caller addresses more than one"),
        ],
        returns: "{import_id, phase:\"verification\", dry_run:{...}, verification:{phase, import_id, source, bundle_sha256, bundle_bytes, started_at, finished_at, tenant:{org_id, branch_id, bot_id, bot_name}, items:[...], counts, totals, spot_checks:[{kind, source_key, label, source_bytes, target_bytes, owner, matches, detail}], isolation:{...}}, report_key, audit_key}",
        admin_only: true,
    },
    MigrationEndpoint {
        method: "GET",
        path: "/api/migration/import/:import_id/report",
        summary: "download the verification report of one import as JSON",
        params: &[
            ("import_id", "the import the report belongs to"),
            ("bot_id", "target bot when the caller addresses more than one"),
            ("phase", "dry-run or report; defaults to report"),
        ],
        returns: "the verification report as a JSON document",
        admin_only: false,
    },
    MigrationEndpoint {
        method: "GET",
        path: "/api/migration/import/:import_id/audit",
        summary: "every audit event of one import, oldest first",
        params: &[
            ("import_id", "the import to read"),
            ("bot_id", "target bot when the caller addresses more than one"),
        ],
        returns: "{import_id, events:[{import_id, event, requested_by, org_id, branch_id, bot_id, bot_name, bundle_sha256, bundle_bytes, source, totals, items, recorded_at}]}",
        admin_only: false,
    },
    MigrationEndpoint {
        method: "GET",
        path: "/api/migration/imports",
        summary: "this workspace's import history, newest first",
        params: &[("bot_id", "target bot when the caller addresses more than one")],
        returns: "{bot_id, branch_id, imports:[<one audit event per import run>]}",
        admin_only: false,
    },
];

/// Renders one route as the model reads it.
pub fn render_endpoint(endpoint: &MigrationEndpoint) -> Value {
    json!({
        "kind": "endpoint",
        "method": endpoint.method,
        "path": endpoint.path,
        "summary": endpoint.summary,
        "params": endpoint
            .params
            .iter()
            .map(|(name, description)| json!({"name": name, "description": description}))
            .collect::<Vec<_>>(),
        "returns": endpoint.returns,
        "admin_only": endpoint.admin_only,
    })
}

/// `(method, path, admin_only)` for every declared importer route. The fields
/// stay private to this module so no caller can ad-hoc compare them; the
/// platform guard and the executor read the same projection.
pub fn migration_declared_routes() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    MIGRATION_ENDPOINTS
        .iter()
        .map(|endpoint| (endpoint.method, endpoint.path, endpoint.admin_only))
}

/// Importer matches for an `api.find` query, RBAC-filtered like every other
/// entry: an admin-only route is never offered to a regular session, and a
/// deployment that gates a whole prefix in `rbac_api_permissions` hides the
/// route here too.
pub fn migration_matches(
    state: &Arc<AppState>,
    user_id: Uuid,
    role: &str,
    query: &str,
) -> Vec<Value> {
    let tokens = tokens_of(query);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Value> = Vec::new();
    for endpoint in MIGRATION_ENDPOINTS {
        if endpoint.admin_only && role != crate::security::user_role::ROLE_ADMIN {
            continue;
        }
        if crate::security::user_role::is_admin_only_endpoint(
            &state.conn,
            user_id,
            endpoint.method,
            endpoint.path,
        ) {
            continue;
        }
        let hay = format!(
            "{} {} {}",
            endpoint.method.to_lowercase(),
            endpoint.path.to_lowercase(),
            endpoint.summary.to_lowercase()
        );
        if score_tokens(&hay, &tokens) > 0 {
            out.push(render_endpoint(endpoint));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole importer surface is declared with its parameters and the JSON
    /// it answers, so a model can call a real route.
    #[test]
    fn the_importer_surface_is_declared_with_params_and_shape() {
        let catalog: Vec<Value> = MIGRATION_ENDPOINTS.iter().map(render_endpoint).collect();
        assert_eq!(catalog.len(), 6, "six importer routes");
        for entry in &catalog {
            assert!(entry["method"].is_string());
            assert!(entry["path"]
                .as_str()
                .is_some_and(|path| path.starts_with("/api/migration/")));
            let params = entry["params"].as_array().cloned().unwrap_or_default();
            assert!(entry["returns"].is_string());
            if entry["method"] == "POST" {
                assert!(!params.is_empty(), "a write declares its parameters");
            }
        }
    }

    /// `:import_id` and `{import_id}` are the same route, so the merge is
    /// compared with the param markers stripped.
    fn same_route(left: &str, right: &str) -> bool {
        left.replace([':', '{', '}'], "") == right.replace([':', '{', '}'], "")
    }

    /// #3092 — the module's own `command_catalog()` is merged here. A route it
    /// declares that this table loses would make the importer invisible to
    /// chat again, so the merge is guarded rather than assumed.
    #[test]
    fn the_module_declared_catalog_is_merged() {
        for declared in crate::main_module::migration::command_catalog() {
            let method = declared["method"].as_str().unwrap_or_default();
            let path = declared["path"].as_str().unwrap_or_default();
            assert!(
                MIGRATION_ENDPOINTS
                    .iter()
                    .any(|endpoint| endpoint.method == method && same_route(endpoint.path, path)),
                "{method} {path} is declared by the importer but missing from the catalog"
            );
        }
    }

    /// The two writes are admin-only, the two reads stay open: a regular
    /// session can always see what an import did.
    #[test]
    fn only_the_writes_are_admin_only() {
        let gated: Vec<&str> = MIGRATION_ENDPOINTS
            .iter()
            .filter(|endpoint| endpoint.admin_only)
            .map(|endpoint| endpoint.path)
            .collect();
        assert_eq!(
            gated,
            vec![
                "/api/migration/import",
                "/api/migration/import/:import_id/apply"
            ],
            "both writes are gated; the dry run and every read stay open"
        );
        for endpoint in MIGRATION_ENDPOINTS {
            if endpoint.method == "GET" {
                assert!(
                    !endpoint.admin_only,
                    "GET {} must stay open to every caller",
                    endpoint.path
                );
            }
        }
    }

    /// Domain words reach the routes: a user asking about an import must not
    /// need to know the route name.
    #[test]
    fn domain_words_reach_the_importer_routes() {
        assert!(
            score_tokens(
                "post /api/migration/import upload an external assistant export bundle and answer its dry-run plan; nothing is imported",
                &tokens_of("import my old assistant export")
            ) > 0
        );
        assert!(
            score_tokens(
                "get /api/migration/imports this workspace's import history, newest first",
                &tokens_of("what did we import")
            ) > 0
        );
    }
}
