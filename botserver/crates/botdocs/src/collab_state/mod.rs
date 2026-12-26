//! #3209 — server-side persistence for Docs co-editing.
//!
//! The structured document model, the review state (status, reviewer, comment)
//! and the per-role permissions matrix used to live only in the browser
//! (`localStorage` keys `docs2423:*`/`docs2425:*` and a static JS constant).
//! This module owns them on the server, one JSON sidecar per document in the
//! tenant bucket, and exposes the rules as pure functions over a small store
//! trait so they are testable without a database or a running server.
//!
//! Layout:
//!
//! * [`model`] — the key, the record, its versions and the error vocabulary.
//! * [`permissions`] — the matrix and the capability checks.
//! * [`review`] — the status enum and the allowed-transition table.
//! * [`operations`] — read / authorize / version-check / write.
//! * [`replay`] — the offline merge: a queued review decision rebased onto the
//!   current status instead of overwriting it (#3210).
//! * [`store`] — Drive sidecar (production) and an in-memory double (tests).
//! * [`handlers`] — the HTTP endpoints and their status mapping.

mod handlers;
mod model;
mod operations;
mod permissions;
mod replay;
mod review;
mod store;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use handlers::{
    PutModelBody, PutPermissionsBody, ReplaceBlockBody, ReviewReplayBody, ReviewTransitionBody, handle_get_collab,
    handle_get_model, handle_get_permissions, handle_get_review, handle_post_replay,
    handle_post_review, handle_put_model, handle_put_permissions, handle_replace_block, review_statuses,
};
pub use model::{
    COLLAB_SCHEMA_VERSION, CollabError, CollabKey, CollabRecord, MAX_MODEL_BYTES, ModelState,
    is_valid_document_id, timestamp,
};
pub use operations::{put_model, put_permissions, replace_block, transition_review};
pub use permissions::{
    Capability, PermissionsMatrix, PermissionsState, RolePermissions, role_key,
};
pub use replay::{ReplayCode, ReplayOutcome, replay_review};
pub use review::{ALLOWED, ReviewState, ReviewStatus, Transition, required_capability};
pub use store::{
    CollabStateStore, DriveCollabStateStore, MemoryCollabStateStore, read_record, record_path,
};
