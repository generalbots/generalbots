// Server-authoritative operation log with Lamport clocks and version vectors.
//
// This replaces last-write-wins for concurrent collaborative editing. Editors
// submit operations tagged with the version they observed (`base_version`);
// when that base is behind the resource's converged version, the op is a
// concurrent conflict that must be resolved (accept-server / accept-client).
//
// Every op carries an `actor_type` (`human` | `llm`) so a concurrent AI agent's
// edits are ordered, filtered and visualized separately from a person's.
//
// # One durable revision (#3716)
// The resource's `current_version` and the Lamport stamp of a new op are read
// and written inside a per-resource advisory lock (`read_current_version`), so
// replicas sharing the database cannot hand two operations the same revision or
// move the converged revision backwards. A caller may send a `client_op_id`;
// retrying it returns the committed operation instead of appending a duplicate.
// A reconnect uses `GET /api/collab/ops/sync`, which states whether the cursor
// is still replayable (`resume`) or the client must reload the body
// (`resync_required`). The collaboration transports in `botsheet`, `botdocs`
// and `botslides` keep their presence, undo and broadcast state in process
// memory; only this log is shared between server processes.

pub(crate) use super::collab_routes::{
    collab_user_id, collab_user_name, has_collab_access, sanitize_resource,
};
pub(crate) use crate::security::auth_api::types::AuthenticatedUser;
pub(crate) use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Extension, Router,
};
pub(crate) use botcore::shared::state::AppState;
pub(crate) use diesel::prelude::*;
pub(crate) use diesel::sql_types::{BigInt, Bool, Integer, Text, Timestamptz, Uuid as SqlUuid};
pub(crate) use diesel::PgConnection;
pub(crate) use log::warn;
pub(crate) use serde::Deserialize;
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;

#[derive(Deserialize)]
pub struct SubmitOpBody {
    pub resource_type: String,
    pub resource_id: String,
    pub op_type: String,
    pub base_version: i64,
    #[serde(default)]
    pub actor_type: String,
    #[serde(default)]
    pub payload: serde_json::Value,
    /// Idempotency key for a submission that may be retried. Empty means the
    /// caller does not want duplicate suppression.
    #[serde(default)]
    pub client_op_id: String,
}

#[derive(Deserialize)]
pub struct OpsQuery {
    pub resource_type: String,
    pub resource_id: String,
    /// Exclusive Lamport cursor. Pass the `lamport` of the last item of the
    /// previous page to fetch the next one.
    #[serde(default)]
    pub since: Option<i64>,
    /// Requested page size. The server clamps this to `OPS_PAGE_LIMIT`, so a
    /// caller can ask for fewer rows but never force an unbounded read.
    #[serde(default)]
    pub limit: Option<i64>,
}

/// Query of the reconnect endpoint: the same cursor and page bounds as
/// [`OpsQuery`], answered with a replay verdict instead of a bare page.
pub type SyncQuery = OpsQuery;

#[derive(Deserialize)]
pub struct ConflictQuery {
    pub resource_type: String,
    pub resource_id: String,
}

#[derive(Deserialize)]
pub struct ResolveBody {
    /// "accept-server" keeps the newer server state; "accept-client" rebases
    /// the conflicting op on top of it.
    pub resolution: String,
}

// ---------------------------------------------------------------------------
// DB helpers (all return diesel::result::Error so they compose in a txn)
// ---------------------------------------------------------------------------

mod err;
mod list_conflicts;
mod read_current_version;
mod submit;
mod sync;

use err::*;
pub use list_conflicts::*;
pub(crate) use read_current_version::*;
pub use submit::*;
pub use sync::*;

#[cfg(test)]
mod durable_revision_tests;
#[cfg(test)]
mod guards;
