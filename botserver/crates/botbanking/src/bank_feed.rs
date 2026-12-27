//! Read-only bank-feed architecture scaffolding (#4380).
//!
//! Banking is a category in Integrations; a provider connection only ever
//! reads statements. No transfer, Pix initiation, payment mandate or currency
//! conversion capability belongs to this contract. The sync decision helper
//! keeps "last attempt" separate from "last verified success" so a local row
//! update can never be reported as a successful import.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub const REASON_NO_PROVIDER: &str = "no_provider_configured";
pub const REASON_CONNECTOR_UNAVAILABLE: &str = "connector_unavailable";
pub const REASON_DISCONNECTED: &str = "account_disconnected";
pub const REASON_REVOKED: &str = "provider_access_revoked";
pub const REASON_CANCELLED: &str = "provider_cancelled";
pub const REASON_TIMEOUT: &str = "provider_timeout";
pub const REASON_UNAVAILABLE: &str = "provider_unavailable";
pub const REASON_INCOMPLETE: &str = "import_incomplete";
pub const REASON_IMPORT_FAILED: &str = "import_failed";
pub const REASON_IN_PROGRESS: &str = "sync_in_progress";
pub const REASON_PROBE_ONLY: &str = "probe_not_import";
pub const REASON_LOCAL_ONLY: &str = "local_update_not_verified";

/// Persisted/exposed sync state for an account or platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOutcome {
    NeverSynced,
    InProgress,
    Succeeded,
    Failed,
    Disconnected,
    Unsupported,
}

impl SyncOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeverSynced => "never_synced",
            Self::InProgress => "in_progress",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Disconnected => "disconnected",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "in_progress" => Self::InProgress,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "disconnected" => Self::Disconnected,
            "unsupported" => Self::Unsupported,
            _ => Self::NeverSynced,
        }
    }
}

/// Facts observed during one sync attempt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncAttempt {
    pub provider_configured: bool,
    pub disconnected: bool,
    pub revoked: bool,
    pub cancelled: bool,
    pub timed_out: bool,
    pub provider_response: bool,
    pub complete_response: bool,
    pub interrupted: bool,
    pub durable_import: bool,
    pub in_progress: bool,
    pub probe_only: bool,
    pub local_update_only: bool,
    pub fetched_rows: i64,
    pub fetched_balance: Option<Decimal>,
}

/// Truthful result of evaluating a sync attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncDecision {
    pub outcome: SyncOutcome,
    pub reason: Option<&'static str>,
    pub advanced_verified_success: bool,
    pub fetched_rows: i64,
    pub balance: Option<Decimal>,
}

impl SyncDecision {
    fn failed(outcome: SyncOutcome, reason: &'static str) -> Self {
        Self {
            outcome,
            reason: Some(reason),
            advanced_verified_success: false,
            fetched_rows: 0,
            balance: None,
        }
    }
}

/// Only a provider response plus a complete, durable import advances success.
/// An authenticated empty page is a valid success; a queued job, probe, local
/// timestamp write, interrupted page or failed import is not.
pub fn evaluate_sync_attempt(attempt: &SyncAttempt) -> SyncDecision {
    if attempt.disconnected {
        return SyncDecision::failed(SyncOutcome::Disconnected, REASON_DISCONNECTED);
    }
    if !attempt.provider_configured {
        return SyncDecision::failed(SyncOutcome::Unsupported, REASON_NO_PROVIDER);
    }
    if attempt.revoked {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_REVOKED);
    }
    if attempt.cancelled {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_CANCELLED);
    }
    if attempt.timed_out {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_TIMEOUT);
    }
    if attempt.in_progress {
        return SyncDecision::failed(SyncOutcome::InProgress, REASON_IN_PROGRESS);
    }
    if !attempt.provider_response {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_UNAVAILABLE);
    }
    if attempt.interrupted || !attempt.complete_response {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_INCOMPLETE);
    }
    if attempt.probe_only {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_PROBE_ONLY);
    }
    if attempt.local_update_only {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_LOCAL_ONLY);
    }
    if !attempt.durable_import {
        return SyncDecision::failed(SyncOutcome::Failed, REASON_IMPORT_FAILED);
    }
    SyncDecision {
        outcome: SyncOutcome::Succeeded,
        reason: None,
        advanced_verified_success: true,
        fetched_rows: attempt.fetched_rows,
        balance: attempt.fetched_balance,
    }
}

/// Decision for a stored account when no provider adapter is registered yet.
pub fn account_sync_decision(
    provider_id: Option<&str>,
    status: &str,
    adapter_registered: bool,
) -> SyncDecision {
    let normalized_status = status.trim().to_ascii_lowercase();
    let attempt = SyncAttempt {
        provider_configured: provider_id
            .map(str::trim)
            .map(|value| !value.is_empty())
            .unwrap_or(false),
        disconnected: normalized_status == "disconnected",
        revoked: normalized_status == "revoked" || normalized_status == "revoked_access",
        ..SyncAttempt::default()
    };
    if attempt.disconnected || !attempt.provider_configured {
        return evaluate_sync_attempt(&attempt);
    }
    // Revocation is a known account state even when the connector is not
    // registered in this build. Preserve the actionable reason instead of
    // disguising it as an unavailable adapter.
    if attempt.revoked {
        return evaluate_sync_attempt(&attempt);
    }
    if !adapter_registered {
        return SyncDecision::failed(SyncOutcome::Unsupported, REASON_CONNECTOR_UNAVAILABLE);
    }
    evaluate_sync_attempt(&attempt)
}

/// Decision for a stored platform row. Platforms do not carry a provider id,
/// so until a connector is registered they stay explicitly unsupported.
pub fn platform_sync_decision(status: &str, adapter_registered: bool) -> SyncDecision {
    let normalized_status = status.trim().to_ascii_lowercase();
    let attempt = SyncAttempt {
        provider_configured: adapter_registered,
        disconnected: normalized_status == "disconnected",
        revoked: normalized_status == "revoked" || normalized_status == "revoked_access",
        ..SyncAttempt::default()
    };
    if attempt.disconnected {
        return evaluate_sync_attempt(&attempt);
    }
    if attempt.revoked {
        return evaluate_sync_attempt(&attempt);
    }
    if !adapter_registered {
        return SyncDecision::failed(SyncOutcome::Unsupported, REASON_CONNECTOR_UNAVAILABLE);
    }
    evaluate_sync_attempt(&attempt)
}

/// Per-branch bulk summary. Unsupported and failed/disconnected/in-progress
/// attempts never count as successes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BulkSyncSummary {
    pub total: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub unsupported: i64,
}

impl BulkSyncSummary {
    pub fn success(&self) -> bool {
        self.total > 0 && self.succeeded == self.total
    }
}

pub fn summarize_sync_outcomes(outcomes: &[SyncOutcome]) -> BulkSyncSummary {
    let mut summary = BulkSyncSummary {
        total: outcomes.len() as i64,
        ..BulkSyncSummary::default()
    };
    for outcome in outcomes {
        match outcome {
            SyncOutcome::Succeeded => summary.succeeded += 1,
            SyncOutcome::Unsupported => summary.unsupported += 1,
            _ => summary.failed += 1,
        }
    }
    summary
}

/// Read-only capabilities advertised by a bank-feed provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadOnlyFeedCapabilities {
    pub provider_id: String,
    pub display_name: String,
    pub countries: Vec<String>,
    pub account_types: Vec<String>,
    pub scopes: Vec<String>,
}

impl ReadOnlyFeedCapabilities {
    pub fn supports(&self, country: &str, account_type: &str) -> bool {
        let country_match = self
            .countries
            .iter()
            .any(|value| value.eq_ignore_ascii_case(country.trim()));
        let type_match = self
            .account_types
            .iter()
            .any(|value| value.eq_ignore_ascii_case(account_type.trim()));
        country_match && type_match && self.is_read_only_scope()
    }

    pub fn is_read_only_scope(&self) -> bool {
        !self.scopes.is_empty()
            && self.scopes.iter().all(|scope| {
                matches!(
                    scope.as_str(),
                    "accounts_read" | "statements_read" | "transactions_read"
                )
            })
    }
}

/// Provider connector contract. Deliberately read-only: implementations only
/// expose capabilities and imported statement data, never money movement.
pub trait ReadOnlyBankFeed: Send + Sync {
    fn capabilities(&self) -> &ReadOnlyFeedCapabilities;

    fn provider_id(&self) -> &str {
        &self.capabilities().provider_id
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn can_serve(&self, country: &str, account_type: &str) -> bool {
        self.is_read_only() && self.capabilities().supports(country, account_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn no_provider_is_unsupported_and_never_advances_success() {
        let decision = account_sync_decision(None, "active", false);
        assert_eq!(decision.outcome, SyncOutcome::Unsupported);
        assert_eq!(decision.reason, Some(REASON_NO_PROVIDER));
        assert!(!decision.advanced_verified_success);
    }

    #[test]
    fn disconnected_account_preserves_last_success() {
        let decision = account_sync_decision(Some("pluggy"), "disconnected", true);
        assert_eq!(decision.outcome, SyncOutcome::Disconnected);
        assert_eq!(decision.reason, Some(REASON_DISCONNECTED));
        assert!(!decision.advanced_verified_success);
    }

    #[test]
    fn revoked_status_is_reported_without_a_registered_adapter() {
        let account = account_sync_decision(Some("pluggy"), "revoked", false);
        assert_eq!(account.outcome, SyncOutcome::Failed);
        assert_eq!(account.reason, Some(REASON_REVOKED));
        assert!(!account.advanced_verified_success);

        let platform = platform_sync_decision("revoked", false);
        assert_eq!(platform.outcome, SyncOutcome::Failed);
        assert_eq!(platform.reason, Some(REASON_REVOKED));
        assert!(!platform.advanced_verified_success);
    }

    #[test]
    fn complete_empty_response_is_a_verified_success() {
        let decision = evaluate_sync_attempt(&SyncAttempt {
            provider_configured: true,
            provider_response: true,
            complete_response: true,
            durable_import: true,
            fetched_rows: 0,
            fetched_balance: Some(dec!(100.00)),
            ..SyncAttempt::default()
        });
        assert_eq!(decision.outcome, SyncOutcome::Succeeded);
        assert!(decision.reason.is_none());
        assert!(decision.advanced_verified_success);
        assert_eq!(decision.fetched_rows, 0);
    }

    #[test]
    fn interrupted_page_and_timeout_do_not_report_success() {
        let interrupted = evaluate_sync_attempt(&SyncAttempt {
            provider_configured: true,
            provider_response: true,
            complete_response: false,
            interrupted: true,
            durable_import: true,
            ..SyncAttempt::default()
        });
        assert_eq!(interrupted.outcome, SyncOutcome::Failed);
        assert_eq!(interrupted.reason, Some(REASON_INCOMPLETE));
        assert!(!interrupted.advanced_verified_success);

        let timeout = evaluate_sync_attempt(&SyncAttempt {
            provider_configured: true,
            timed_out: true,
            ..SyncAttempt::default()
        });
        assert_eq!(timeout.reason, Some(REASON_TIMEOUT));
    }

    #[test]
    fn read_only_capabilities_reject_write_scopes() {
        let caps = ReadOnlyFeedCapabilities {
            provider_id: "pluggy".to_string(),
            display_name: "Pluggy".to_string(),
            countries: vec!["BR".to_string()],
            account_types: vec!["checking".to_string()],
            scopes: vec!["statements_read".to_string()],
        };
        assert!(caps.supports("br", "checking"));
        let write_caps = ReadOnlyFeedCapabilities {
            scopes: vec!["payments_write".to_string()],
            ..caps
        };
        assert!(!write_caps.supports("BR", "checking"));
    }
}
