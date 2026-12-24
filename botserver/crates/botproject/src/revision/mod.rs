//! #4275 — contractor schedule revision identity, preview and atomic apply.
//!
//! Source plan lineage and typed source UIDs are kept beside internal UUIDs.
//! A revision is previewed by verified lineage + UID (never by row position or
//! task name), conflicts require explicit decisions, and apply records a
//! rollback snapshot for the single revision it writes.

mod apply;
mod apply_entities;
mod identity;
mod preview;
mod preview_entities;
mod preview_helpers;
mod schedule_impact;
mod types;

pub use apply::apply_import;
pub use identity::{plan_fingerprint, preview_approval_token, revision_apply_key};
pub use preview::preview_import;
pub use types::{
    AffectedTask, ImportPreview, LineageStatus, PendingDecision, RevisionApplyOutput,
    RevisionApplyResult, RevisionChangeSummary, RevisionDecision, RevisionError, RevisionIssue,
    RevisionRow,
};

#[cfg(test)]
#[path = "revision_4275_fixture_tests.rs"]
mod revision_4275_fixture_tests;
#[cfg(test)]
mod revision_4275_roundtrip_tests;
#[cfg(test)]
mod revision_4275_apply_tests;
#[cfg(test)]
mod project_revision_guard_tests;
#[cfg(test)]
mod revision_source_binding_tests;
#[cfg(test)]
mod project_p06_p05_fix_tests;
