//! #4280 — versioned approved commitments for engineering key results.
//!
//! Draft key results stay quick to edit. Approving a commitment freezes the
//! baseline, target, unit, measurement method, direction, tolerance, weight,
//! deadline, owner, evidence source and linked project revision; later changes
//! are proposed with reason/evidence, previewed under both definitions and
//! accepted or rejected as a specific revision. Check-ins keep the revision
//! that produced their measurement definition, and historical reports/manual
//! overrides are preserved in `previous_grade`.

mod decisions;
mod draft;
mod handlers;
mod model;
mod preview;
mod review_events;
mod state;
mod store;
mod types;
mod validate;

pub use decisions::{approve_commitment_revision, reject_commitment_revision};
pub use handlers::{approve_commitment, get_commitment, propose_commitment_change};
pub use types::{
    ApproveCommitmentRequest, CommitmentDefinition, CommitmentDirection, CommitmentPreview,
    CommitmentState, CommitDecisionRequest, ProposeCommitmentRequest, RevisionView,
    TargetChangeEvent,
};
pub(crate) use review_events::load_target_change_events;
pub(crate) use store::active_commitment_revision;
