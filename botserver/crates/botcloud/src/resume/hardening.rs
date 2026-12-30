//! Pure signup and free-plan quota hardening rules (#4653).
//!
//! No database, network or filesystem access so deterministic offline fixtures
//! can exercise the exact policy used by the HTTP handlers and cleanup jobs.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use super::model::{SignupStatus, VerificationState};
use super::rules::effective_status;

/// Admission decision for the public signup `plan` field (#4650/#4653).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignupPlanAdmission {
    Free,
    PrivateCloud,
    TrialRequiresCheckout,
}

impl SignupPlanAdmission {
    /// Canonical catalog plan id used by the signup attempt row.
    pub fn canonical_plan(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::PrivateCloud => "private-cloud",
            Self::TrialRequiresCheckout => "shared",
        }
    }
}

/// Maps the public signup `plan` value to its admission decision.
///
/// Only Free and Private Cloud can be created directly from public signup.
/// Standard and every trial alias require a trial voucher or paid checkout, so
/// they are never silently downgraded to a free account either: the handler
/// returns an explicit `402 trial_requires_checkout`. Empty or unknown values
/// fail closed to Free, preserving the historical contract.
pub fn admit_signup_plan(raw: Option<&str>) -> SignupPlanAdmission {
    let normalized = raw
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let key = normalized.replace('_', "-").replace(' ', "-");
    match key.as_str() {
        "shared"
        | "shared-trial"
        | "standard"
        | "standard-plan"
        | "standard-trial"
        | "trial"
        | "free-trial"
        | "start-trial"
        | "14-day-trial"
        | "14-day-free-trial" => SignupPlanAdmission::TrialRequiresCheckout,
        "private-cloud" | "private" | "private-server" | "private-cloud-vps" => {
            SignupPlanAdmission::PrivateCloud
        }
        _ => SignupPlanAdmission::Free,
    }
}

/// Canonical catalog plan id for a public signup request.
pub fn normalize_signup_plan(raw: Option<&str>) -> String {
    admit_signup_plan(raw).canonical_plan().to_string()
}

/// One organization/contract fixture row for offline capacity accounting.
///
/// Mirrors the contract columns read by `resume/allocation.rs`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CapacityPlanRow {
    pub org_id: Uuid,
    #[serde(default)]
    pub plan_key: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CapacityPlanCounts {
    pub free_accounts: u32,
    pub shared_accounts: u32,
}

fn is_paid_plan_key(plan_key: &str) -> bool {
    let key = plan_key.trim().to_ascii_lowercase();
    matches!(
        key.as_str(),
        "shared"
            | "shared-trial"
            | "standard"
            | "standard-plan"
            | "standard-trial"
            | "private-cloud"
            | "private_cloud"
            | "private"
            | "private-server"
    )
}

fn is_active_contract(row: &CapacityPlanRow) -> bool {
    row.status
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .is_some_and(|status| status == "active" || status == "trialing")
}

/// Counts organizations that consume a free or shared capacity slot.
///
/// Every real organization counts as Free unless it holds an active/trialing
/// paid contract, so organizations without any recurring contract (legacy or
/// fallback Free) are included instead of being invisible to the signup gate.
/// Duplicate rows for the same organization collapse to one slot and the nil
/// default organization is ignored.
pub fn summarize_capacity_plan_rows(rows: &[CapacityPlanRow]) -> CapacityPlanCounts {
    let nil = Uuid::nil();
    let mut orgs = std::collections::BTreeSet::new();
    let mut paid_orgs = std::collections::BTreeSet::new();
    let mut shared_orgs = std::collections::BTreeSet::new();
    for row in rows {
        if row.org_id == nil {
            continue;
        }
        orgs.insert(row.org_id);
        if !is_active_contract(row) {
            continue;
        }
        let Some(plan_key) = row.plan_key.as_deref() else {
            continue;
        };
        if is_paid_plan_key(plan_key) {
            paid_orgs.insert(row.org_id);
        }
        let key = plan_key.trim().to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "shared" | "shared-trial" | "standard" | "standard-plan" | "standard-trial"
        ) {
            shared_orgs.insert(row.org_id);
        }
    }
    let free_accounts = orgs
        .iter()
        .filter(|org| !paid_orgs.contains(org))
        .count() as u32;
    CapacityPlanCounts {
        free_accounts,
        shared_accounts: shared_orgs.len() as u32,
    }
}

/// True when an unverified attempt's owned directory identity should be
/// deleted after expiry or explicit cancellation.
///
/// Verified identities, attempts that still await verification, and attempts
/// whose identity is not owned by the signup flow are never touched.
pub fn unverified_directory_cleanup_due(
    verification: VerificationState,
    directory_identity_owned: bool,
    directory_user_id: Option<&str>,
    status: SignupStatus,
    completed_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    if verification == VerificationState::Verified
        || !directory_identity_owned
        || directory_user_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        return false;
    }
    matches!(
        effective_status(status, completed_at, expires_at, now),
        SignupStatus::Expired | SignupStatus::Cancelled
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_aliases_require_checkout_and_unknown_plans_fail_closed_to_free() {
        for raw in [
            "shared",
            "Shared",
            "standard",
            "Standard Plan",
            "standard_trial",
            "trial",
            "free-trial",
            "start-trial",
            "14-day-trial",
            " 14 Day Free Trial ",
            " SHARED_TRIAL ",
        ] {
            assert_eq!(
                admit_signup_plan(Some(raw)),
                SignupPlanAdmission::TrialRequiresCheckout,
                "{raw} must not self-start a trial"
            );
            assert_eq!(normalize_signup_plan(Some(raw)), "shared");
        }
        assert_eq!(normalize_signup_plan(Some("private_cloud")), "private-cloud");
        assert_eq!(normalize_signup_plan(Some("Private Server")), "private-cloud");
        assert_eq!(normalize_signup_plan(Some("free")), "free");
        assert_eq!(normalize_signup_plan(None), "free");
        assert_eq!(normalize_signup_plan(Some("mystery")), "free");
    }

    #[test]
    fn expired_unverified_owned_identity_is_due_but_pending_or_verified_is_not() {
        let now = Utc::now();
        let future = now + chrono::Duration::hours(1);
        let past = now - chrono::Duration::seconds(1);
        assert!(unverified_directory_cleanup_due(
            VerificationState::Unverified,
            true,
            Some("dir-1"),
            SignupStatus::AwaitingVerification,
            None,
            past,
            now
        ));
        assert!(unverified_directory_cleanup_due(
            VerificationState::Unknown,
            true,
            Some("dir-1"),
            SignupStatus::Cancelled,
            Some(now),
            future,
            now
        ));
        assert!(!unverified_directory_cleanup_due(
            VerificationState::Unverified,
            true,
            Some("dir-1"),
            SignupStatus::AwaitingVerification,
            None,
            future,
            now
        ));
        assert!(!unverified_directory_cleanup_due(
            VerificationState::Verified,
            true,
            Some("dir-1"),
            SignupStatus::Cancelled,
            Some(now),
            past,
            now
        ));
        assert!(!unverified_directory_cleanup_due(
            VerificationState::Unverified,
            false,
            Some("dir-1"),
            SignupStatus::Expired,
            None,
            past,
            now
        ));
        assert!(!unverified_directory_cleanup_due(
            VerificationState::Unverified,
            true,
            None,
            SignupStatus::Expired,
            None,
            past,
            now
        ));
    }
}
