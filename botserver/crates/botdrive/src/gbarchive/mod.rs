//! #4545 — Mirrored `{branch}.gbarchive` Drive archive bucket.
//!
//! The active Drive tree stays in `{org}.gborg/{branch}.gbai/{bot}.gbdrive/`.
//! Archive operations copy the same relative key into the branch sibling
//! `{branch}.gbarchive` bucket, verify the copy (SHA-256, size and ETag when
//! comparable), write metadata and an audit event, and only then remove the
//! active object. Restore reverses the operation and refuses to overwrite a
//! newer active file unless the caller explicitly asks for overwrite.

mod handlers;
mod handlers_context;
mod listing;
mod location;
mod service;
mod service_move;
mod service_restore;
mod types;

#[cfg(test)]
pub(crate) mod fixture;
#[cfg(test)]
mod tests;

pub use handlers::*;
pub use listing::{list_archive_audit, list_archive_objects};
pub use location::{
    build_targets, fallback_archive_bucket, infer_bot_name_from_key, load_bot_location,
    normalize_archive_path, resolve_active_key, ArchiveTargets,
};
pub(crate) use location::ensure_archivable_key;
pub use service::read_archive_metadata;
pub(crate) use service::{metadata_object_key, sha256_hex};
pub use service_move::move_to_archive;
pub use service_restore::restore_from_archive;
pub use types::*;
