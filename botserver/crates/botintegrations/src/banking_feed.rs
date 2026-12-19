//! Read-only banking connector policy shared by the Banking category
//! (#4385/#4386/#4387/#4388/#4391/#4392/#4393).
//!
//! This module is deliberately data- and policy-only: it never reads Vault,
//! never calls a provider and never accepts bank credentials. The catalog and
//! UI use the same vocabulary so a read-only bank-feed connection can never
//! inherit a transfer, payment-initiation or mandate action.

/// Stable provider ids presented once under Explore -> Banking.
pub const BANKING_PROVIDER_IDS: [&str; 4] = ["wise", "pluggy", "plaid", "truelayer"];

/// Read-only actions a bank feed may advertise. Anything outside this list
/// (notably `transfers.create` and any payment/Pix/mandate verb) is refused.
pub const READ_ONLY_FEED_ACTIONS: [&str; 5] = [
    "accounts.list",
    "balances.get",
    "transactions.list",
    "transactions.search",
    "statements.list",
];

/// Actions that must never be reachable through a read-only bank feed, even
/// when a legacy adapter still implements them for another product surface.
pub const FORBIDDEN_FEED_MARKERS: [&str; 10] = [
    "transfer",
    "payment",
    "pix",
    "mandate",
    "payout",
    "refund",
    "withdraw",
    "deposit_initiate",
    "beneficiary",
    "credential",
];

pub fn is_banking_provider(provider_id: &str) -> bool {
    let id = provider_id.trim().to_ascii_lowercase();
    BANKING_PROVIDER_IDS.contains(&id.as_str())
}

/// True only for the explicit read actions above. The check runs on both the
/// provider id and the action tail so `wise.transfers.create` and a future
/// alias can never slip through.
pub fn is_read_only_feed_action(provider_id: &str, action: &str) -> bool {
    if !is_banking_provider(provider_id) {
        return false;
    }
    let normalized = action.trim().to_ascii_lowercase();
    if FORBIDDEN_FEED_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return false;
    }
    let prefix = format!("{}.", provider_id.trim().to_ascii_lowercase());
    let short = normalized.strip_prefix(&prefix).unwrap_or(&normalized);
    READ_ONLY_FEED_ACTIONS.contains(&short)
}

/// Normalized consent condition shown by the connection detail UI. Text is
/// always rendered next to the badge, never color alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentState {
    Active,
    Pending,
    Expired,
    Revoked,
    Denied,
    Unknown,
}

impl ConsentState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Pending => "pending",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Denied => "denied",
            Self::Unknown => "unknown",
        }
    }
}

pub fn consent_state(status: Option<&str>, revoked: bool, expired: bool) -> ConsentState {
    if revoked {
        return ConsentState::Revoked;
    }
    let raw = status.unwrap_or("").trim().to_ascii_lowercase();
    let state = match raw.as_str() {
        "active" | "connected" | "granted" | "authorized" | "ok" | "ready" => {
            ConsentState::Active
        }
        "pending" | "awaiting_approval" | "awaiting-authorization" | "authorizing" => {
            ConsentState::Pending
        }
        "expired" => ConsentState::Expired,
        "revoked" | "disconnected" => ConsentState::Revoked,
        "denied" | "failed" | "error" | "rejected" => ConsentState::Denied,
        _ => ConsentState::Unknown,
    };
    if expired && state == ConsentState::Active {
        ConsentState::Expired
    } else {
        state
    }
}

/// Per-run transaction import counters surfaced in the connection detail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportCounts {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
    pub failed: u32,
    pub quarantined: u32,
}

impl ImportCounts {
    pub const fn is_success(self) -> bool {
        self.failed == 0 && self.quarantined == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportRunState {
    Pending,
    Running,
    Verified,
    Partial,
    Failed,
    Revoked,
    Unknown,
}

impl ImportRunState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Verified => "verified",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Revoked => "revoked",
            Self::Unknown => "unknown",
        }
    }
}

/// Only a finished run with zero failures and zero quarantined rows may say
/// "verified". A revoked grant can never advance to success or pending success.
pub fn import_run_state(
    status: Option<&str>,
    counts: ImportCounts,
    consent: ConsentState,
) -> ImportRunState {
    if consent == ConsentState::Revoked || consent == ConsentState::Denied {
        return ImportRunState::Revoked;
    }
    let raw = status.unwrap_or("").trim().to_ascii_lowercase();
    match raw.as_str() {
        "verified" | "success" | "succeeded" | "complete" | "completed" | "ready" => {
            if counts.is_success() {
                ImportRunState::Verified
            } else {
                ImportRunState::Partial
            }
        }
        "partial" | "incomplete" | "paused" => ImportRunState::Partial,
        "failed" | "error" | "errored" => ImportRunState::Failed,
        "running" | "in_progress" | "syncing" => ImportRunState::Running,
        "pending" | "queued" | "scheduled" => ImportRunState::Pending,
        "revoked" | "cancelled" | "canceled" => ImportRunState::Revoked,
        _ => {
            if counts.added + counts.updated + counts.skipped + counts.failed + counts.quarantined
                > 0
            {
                if counts.is_success() {
                    ImportRunState::Verified
                } else {
                    ImportRunState::Partial
                }
            } else {
                ImportRunState::Unknown
            }
        }
    }
}

/// Actionable, sanitized failure label for a bank-feed refresh request.
pub fn import_error_code(http_status: u16) -> &'static str {
    match http_status {
        401 => "session_expired",
        403 => "consent_or_role_denied",
        404 => "connection_or_provider_unavailable",
        409 => "sync_already_running",
        410 => "consent_expired",
        429 => "provider_rate_limited",
        503 => "vault_or_provider_unavailable",
        0 => "network_unreachable",
        _ if http_status >= 500 => "provider_unavailable",
        _ => "import_failed",
    }
}

/// Masked account label with no raw account number path. Only the final four
/// characters may be shown, and only when supplied by the server as masked
/// metadata; a raw account number field is never accepted here.
pub fn masked_account_label(masked: Option<&str>, last4: Option<&str>) -> String {
    if let Some(label) = masked.map(str::trim).filter(|value| !value.is_empty()) {
        return label.chars().take(48).collect();
    }
    if let Some(tail) = last4.map(str::trim).filter(|value| value.len() == 4) {
        return format!("••••{tail}");
    }
    "Masked account not reported".to_string()
}
