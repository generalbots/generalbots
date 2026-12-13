//! Joiner, mover and leaver (JML) access lifecycle evidence (#3584).
//!
//! ISO 27001 readiness asks for more than a permission model: an assessor
//! needs to see who authorized each role class, which evidence supports the
//! approval, how often access is reviewed, and what is removed when a person
//! changes duties or leaves. This module keeps that policy map and checks a
//! *synthetic* JML sample against it.
//!
//! Privacy boundary: every value here is an opaque reference. The assessment
//! report carries references, role labels and counts only, never a person's
//! name, e-mail address or the contents of an access grant.

mod assess;
mod policy;
mod types;

pub use assess::{assess_pack, assess_sample};
pub use policy::{default_control_map, LifecycleControlMap, RoleClassPolicy};
pub use types::{
    AccessRemoval, ApprovedAccess, AuthorizingFunction, EffectiveAccess, EvidenceStatus,
    IdentityKind, LifecycleEvidencePack, LifecycleEvidenceReport, LifecycleException,
    LifecycleFinding, LifecycleSample, LifecycleStage, RemovalTarget, ReviewEvidence, RightKind,
    RoleClass, SessionClosure,
};

use uuid::Uuid;

/// A synthetic reference helper for tests and dry runs. It returns an opaque
/// value so no personal identifier can enter an evidence record.
pub fn synthetic_reference(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
