//! Typed migration refusals. Every refusal is serializable and carries a
//! stable machine-readable `code` for callers and audit records.

use super::model::{ApprovalKind, MigrationPhase, MigrationStep};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum MigrationRefusal {
    Unauthorized,
    Malformed { field: String },
    NeighborIncluded { item: String },
    CapacityInsufficient { needed: u64, available: u64 },
    CapacityUnknown,
    RegionNotApproved { region: String },
    CompatibilityBlocked { expected: String, actual: String },
    OwnershipUnverified,
    SellerApprovalRequired,
    SecretInBundle { key: String },
    UnsupportedData { count: usize },
    PreflightBlocked { checks: Vec<String> },
    InvalidState { phase: MigrationPhase, action: String, reason: String },
    StaleApproval { kind: ApprovalKind, expected: String, actual: String },
    ApprovalRequired { kind: ApprovalKind },
    WindowNotOpen { now: String },
    WindowInvalid { reason: String },
    Paused,
    PlanChanged { previous: String, current: String },
    Drift { item_key: String, expected: String, actual: String },
    SnapshotDrift { expected: String, actual: String },
    StepInputChanged { step: MigrationStep },
    VerificationFailed { reasons: Vec<String> },
    DestinationWritesDetected { count: usize },
    LedgerIncomplete { side: String, owner: String },
    ComparisonStale { age_secs: i64 },
    ComparisonRevisionMismatch { expected: String, actual: String },
    ConflictUndisposed { keys: Vec<String> },
    DoubleBillingWithoutAgreement,
    RetentionActive { until: String },
    AlreadySwitched,
    NotSwitched,
    DecommissionNotAuthorized,
    NotFound,
}

impl MigrationRefusal {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Malformed { .. } => "malformed",
            Self::NeighborIncluded { .. } => "neighbor_included",
            Self::CapacityInsufficient { .. } => "capacity_insufficient",
            Self::CapacityUnknown => "capacity_unknown",
            Self::RegionNotApproved { .. } => "region_not_approved",
            Self::CompatibilityBlocked { .. } => "compatibility_blocked",
            Self::OwnershipUnverified => "ownership_unverified",
            Self::SellerApprovalRequired => "seller_approval_required",
            Self::SecretInBundle { .. } => "secret_in_bundle",
            Self::UnsupportedData { .. } => "unsupported_data",
            Self::PreflightBlocked { .. } => "preflight_blocked",
            Self::InvalidState { .. } => "invalid_state",
            Self::StaleApproval { .. } => "stale_approval",
            Self::ApprovalRequired { .. } => "approval_required",
            Self::WindowNotOpen { .. } => "window_not_open",
            Self::WindowInvalid { .. } => "window_invalid",
            Self::Paused => "paused",
            Self::PlanChanged { .. } => "plan_changed",
            Self::Drift { .. } => "drift",
            Self::SnapshotDrift { .. } => "snapshot_drift",
            Self::StepInputChanged { .. } => "step_input_changed",
            Self::VerificationFailed { .. } => "verification_failed",
            Self::DestinationWritesDetected { .. } => "destination_writes_detected",
            Self::LedgerIncomplete { .. } => "ledger_incomplete",
            Self::ComparisonStale { .. } => "comparison_stale",
            Self::ComparisonRevisionMismatch { .. } => "comparison_revision_mismatch",
            Self::ConflictUndisposed { .. } => "conflict_undisposed",
            Self::DoubleBillingWithoutAgreement => "double_billing_without_agreement",
            Self::RetentionActive { .. } => "retention_active",
            Self::AlreadySwitched => "already_switched",
            Self::NotSwitched => "not_switched",
            Self::DecommissionNotAuthorized => "decommission_not_authorized",
            Self::NotFound => "not_found",
        }
    }
}

impl fmt::Display for MigrationRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl std::error::Error for MigrationRefusal {}
