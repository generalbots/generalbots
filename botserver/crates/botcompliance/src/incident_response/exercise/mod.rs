//! Offline tabletop exercise for the incident-response lifecycle.
//!
//! The service here models a *synthetic* exercise: a planned scenario, role
//! owners, ordered decisions, a private log and a sanitized projection. It does
//! not send notifications, contact a CSIRT, write to a customer system or move
//! real evidence. Every notification is a recorded hand-off with
//! [`NotificationMode::SyntheticTabletop`], and the public timeline only exposes
//! summaries that pass the leak guard.

mod service;
mod types;

pub use service::IncidentExerciseService;
pub use types::*;

use super::IncidentSeverity;

/// Failure modes of the tabletop state machine.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExerciseError {
    #[error("exercise not found")]
    NotFound,
    #[error("invalid exercise: {0}")]
    Validation(String),
    #[error("phase {current:?} does not allow {action}")]
    InvalidPhase {
        current: ExercisePhase,
        action: &'static str,
    },
    #[error("role '{actor}' is not the owner of '{action}'")]
    UnauthorizedActor {
        actor: String,
        action: &'static str,
    },
    #[error("synthetic event is classified as {} and cannot be escalated as a security incident", .classification.as_str())]
    NotSecurityIncident { classification: EventClassification },
    #[error("communication review must be approved before recovery authorization")]
    CommunicationNotApproved,
    #[error("recovery must be authorized before service verification")]
    RecoveryNotAuthorized,
    #[error("no corrective action has been recorded for this exercise")]
    NoLessons,
    #[error("every corrective action needs an effective recheck before closure")]
    EffectivenessRecheckPending,
    #[error("notification obligations must be handled synthetically before closure")]
    NotificationsPending,
}
