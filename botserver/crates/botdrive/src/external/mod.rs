//! External drives: OneDrive and Google Drive as first-class file backends.
//!
//! Before this module, both providers existed only as declarations: a read-only
//! `GenericAdapter` spec with two actions each, and a `botm365` surface whose
//! "connect" and "sync" handlers stamped timestamps without ever calling a
//! provider. Nothing was fetched, nothing was listed, nothing was visible.
//!
//! What lives here is the missing middle:
//!
//! * [`onedrive`] / [`gdrive`] — native change-feed clients (Graph `delta`,
//!   Drive `changes.list`), so a steady-state sync costs a few API calls
//!   instead of a full listing.
//! * [`db`] — one connection row per (branch, provider), every query bounded
//!   by `branch_id`.
//! * [`files`] — the mirrored listing the Drive app reads.
//! * [`crypto`] — tokens encrypted with the platform master key, and the
//!   signed OAuth `state` that binds a callback to the branch that started it.
//! * [`engine`] — one pass per connection plus the background scheduler.
//! * [`routes`] — the `/api/external-drives/*` HTTP surface the Drive app's
//!   External tab consumes.
//! * [`transfer_rules`] — the questions every provider transfer answers the same
//!   way (destination safety, idempotency, conflict policy), so the Google Drive
//!   surface (#3142), the OneDrive surface (#3143) and the SharePoint list
//!   surface (#3144) share one contract.
//!
//! Mirroring is deliberately **metadata-only**: rows carry name, path, size,
//! type and revision, and the bytes are streamed from the provider on demand.
//! Duplicating whole accounts into OtterIO would double the storage and re-create
//! the sync conflicts the native change feeds exist to avoid.

pub mod access;
pub mod config;
pub mod crypto;
pub mod db;
pub mod engine;
pub mod files;
pub mod gdrive;
pub mod gdrive_export;
pub mod gdrive_fetch;
pub mod gdrive_import;
pub mod gdrive_upload;
pub mod onedrive;
pub mod onedrive_export;
pub mod onedrive_fetch;
pub mod onedrive_import;
pub mod onedrive_upload;
pub mod routes;
pub mod routes_files;
pub mod routes_gdrive;
pub mod routes_onedrive;
pub mod routes_sharepoint;
pub mod routes_sharepoint_transfers;
pub mod routes_transfer_jobs;
pub mod routes_transfers;
pub mod routes_upload;
pub mod sharepoint;
pub mod sharepoint_export;
pub mod sharepoint_import;
pub mod surface;
pub mod transfer_control;
pub mod transfer_rules;
pub mod transfer_store;
pub mod types;
pub mod upload;

pub use types::{Connection, DeltaPage, ExternalFile, Provider, SyncError, SyncReport};

/// Create the tables if they are missing. Called at boot so the first request
/// does not have to, and safe to call again because every statement is
/// `IF NOT EXISTS`.
pub fn ensure_schema(conn: &mut diesel::PgConnection) -> Result<(), String> {
    db::ensure_schema(conn)?;
    // #3142 — transfer jobs and the import idempotency ledger.
    transfer_store::ensure_schema(conn)
}
