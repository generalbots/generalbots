//! #4512 — result types for confirmed VM cleanup.

use super::cleanup_jobs::CleanupTarget;
use super::*;

/// Safe, stable phase labels exposed to callers when cleanup cannot complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmCleanupPhase {
    Check,
    Stop,
    Delete,
    Confirm,
    Record,
    Ownership,
}

impl VmCleanupPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Stop => "stop",
            Self::Delete => "delete",
            Self::Confirm => "confirm",
            Self::Record => "record",
            Self::Ownership => "ownership",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmCleanupFailure {
    pub vm_id: Uuid,
    pub container_name: String,
    pub phase: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VmDeleteReport {
    pub confirmed_removed: usize,
    pub verified_absent: usize,
    pub never_provisioned: usize,
    pub pending: Vec<VmCleanupFailure>,
}

impl VmDeleteReport {
    /// Instances settled by provider confirmation, verified absence or proven
    /// non-provisioning. A failed or unavailable provider is never counted.
    pub fn settled(&self) -> usize {
        self.confirmed_removed + self.verified_absent + self.never_provisioned
    }

    pub fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn first_phase(&self) -> Option<&'static str> {
        self.pending.first().map(|failure| failure.phase)
    }

    pub fn error_message(&self) -> Option<String> {
        let failure = self.pending.first()?;
        Some(format!(
            "VM cleanup pending at {}: {} ({} confirmed cleaned, {} outstanding)",
            failure.phase,
            failure.message,
            self.settled(),
            self.pending.len()
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CleanupOutcome {
    ConfirmedRemoved,
    VerifiedAbsent,
}

impl CleanupOutcome {
    pub(super) fn record(self, report: &mut VmDeleteReport) {
        match self {
            Self::ConfirmedRemoved => report.confirmed_removed += 1,
            Self::VerifiedAbsent => report.verified_absent += 1,
        }
    }
}

pub(super) fn safe_error(message: &str) -> String {
    botsecurity_core::error_sanitizer::ErrorSanitizer::production().sanitize_message(message)
}

pub(super) fn failure_for(
    target: &CleanupTarget,
    phase: VmCleanupPhase,
    error: &str,
) -> VmCleanupFailure {
    VmCleanupFailure {
        vm_id: target.vm_id,
        container_name: target.container_name.clone(),
        phase: phase.as_str(),
        message: safe_error(error),
    }
}
