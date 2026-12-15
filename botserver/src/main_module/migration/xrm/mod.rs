//! #3325 — the legacy XRM connector and the hard cutover gate.
//!
//! This is the second half of the migration console: the bundle importer in the
//! parent module moves another assistant's export *into* GB; this module reads
//! the legacy XRM PostgreSQL database *out of* its freeze window and proves,
//! table by table, that nothing was lost before decommission.
//!
//! ```text
//! source   → connection, DSN resolution, read-only transaction, fixture mode
//! inventory→ information_schema scan, counts, checksums, archive-only reasons
//! map      → table → target decision, persisted with a version
//! dryrun   → repeatable counts/duplicates/rejects/checksums, writes nothing
//! cutover  → seven gates, two distinct approvers, freeze switch, audit trail
//! manifest → the decommission export (JSON/CSV) with counts and checksums
//! api      → the `/api/migrations/:id/...` surface the console calls
//! ```
//!
//! The connector refuses every run while `migration_cutover.source_writable`
//! is `false`; post-freeze steps (`final-delta`, `switch`) use the inverse gate
//! and fail with `source_not_frozen` until the freeze is recorded.

pub mod api;
pub mod api_cutover;
mod api_rollback;
pub mod cutover;
pub mod cutover_store;
pub mod dryrun;
pub mod inventory;
pub mod manifest;
pub mod manifest_api;
pub mod map;
mod rollback_connectors;
mod rollback_ledger;
pub mod routes;

// Sibling helpers are private to the migration module; re-export them for the
// XRM submodules (`super::ApiError`, `super::api_error_internal`).
pub(crate) use crate::main_module::migration::handlers::api_error_internal;
pub use crate::main_module::migration::ApiError;
pub mod source;
pub mod store;

#[cfg(test)]
mod tests;

pub use source::{TableSnapshot, XrmConnector, XrmError};
