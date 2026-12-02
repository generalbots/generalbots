//! #3104 — the migration importer surface as the chat catalog declares it.
//!
//! `crate::main_module::migration` (#3092) exports `command_catalog()`, but
//! nothing merged it, so the guided importer was reachable only from the
//! browser: `api.find` had no entry to propose and a chat turn had no route to
//! name. This module is that merge — the importer routes with the parameters
//! they take and the JSON they answer — and the guarded test that fails if the
//! importer ever declares a route this table loses.

pub(super) mod catalog;

pub(super) use catalog::{
    migration_catalog, migration_matches, render_endpoint, MigrationEndpoint, MIGRATION_ENDPOINTS,
};
