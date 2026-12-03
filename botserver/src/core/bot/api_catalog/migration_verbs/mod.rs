//! #3104 — the migration importer surface as the chat catalog declares it.
//!
//! `crate::main_module::migration` (#3092) exports `command_catalog()`, but
//! nothing merged it, so the guided importer was reachable only from the
//! browser: `api.find` had no entry to propose and a chat turn had no route to
//! name. This module is that merge — the importer routes with the parameters
//! they take and the JSON they answer — and the guarded test that fails if the
//! importer ever declares a route this table loses.

pub(super) mod catalog;

pub(super) use catalog::{migration_declared_routes, migration_matches};

/// Every importer route as `api.find` and `commands.list` render it (#3104).
/// The table stays private to `catalog`; this projection is the only read.
pub(super) fn migration_catalog() -> Vec<serde_json::Value> {
    catalog::MIGRATION_ENDPOINTS
        .iter()
        .map(catalog::render_endpoint)
        .collect()
}
