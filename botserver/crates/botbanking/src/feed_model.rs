//! Pure normalized bank-feed model (#4387).
//!
//! Shared by the provider contract, the staged importer and the durable
//! persistence layer. Kept standard-library only so the offline `botcheck`
//! harness can compile and exercise the acceptance scenarios directly.

use std::collections::BTreeSet;

/// Lifecycle of a provider transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedStatus {
    Pending,
    Posted,
    Removed,
    Reversed,
}

impl FeedStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Posted => "posted",
            Self::Removed => "removed",
            Self::Reversed => "reversed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "posted" | "completed" => Some(Self::Posted),
            "removed" | "deleted" | "cancelled" | "canceled" => Some(Self::Removed),
            "reversed" => Some(Self::Reversed),
            _ => None,
        }
    }

    pub fn lifecycle_rank(self) -> u8 {
        match self {
            Self::Pending => 0,
            Self::Posted => 1,
            Self::Removed | Self::Reversed => 2,
        }
    }
}

/// One normalized provider transaction. Amounts are signed exact minor units
/// of the original currency; positive means money received into the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedTransaction {
    pub branch_id: String,
    pub provider_slug: String,
    pub environment: String,
    pub connection_id: String,
    pub source_account_id: String,
    pub external_id: Option<String>,
    pub revision: u64,
    pub status: FeedStatus,
    pub amount_minor: i64,
    pub currency: String,
    pub booking_date: String,
    pub value_date: Option<String>,
    pub source_reference: Option<String>,
    pub reversal_of: Option<String>,
    pub description_masked: Option<String>,
}

/// Stable identity of a provider transaction. Deliberately excludes the
/// connection id so reconnecting the same account keeps the same identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceKey {
    pub branch_id: String,
    pub provider_slug: String,
    pub environment: String,
    pub source_account_id: String,
    pub currency: String,
    pub external_transaction_id: String,
}

impl SourceKey {
    pub fn from_transaction(transaction: &FeedTransaction) -> Option<Self> {
        let external = transaction
            .external_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())?;
        Some(Self {
            branch_id: transaction.branch_id.trim().to_string(),
            provider_slug: transaction.provider_slug.trim().to_ascii_lowercase(),
            environment: normalized_environment(&transaction.environment),
            source_account_id: transaction.source_account_id.trim().to_string(),
            currency: transaction.currency.trim().to_ascii_uppercase(),
            external_transaction_id: external.to_string(),
        })
    }
}

pub fn normalized_environment(value: &str) -> String {
    let trimmed = value.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        "sandbox".to_string()
    } else {
        trimmed
    }
}

/// Provider balance snapshot. Available and booked are distinct and never
/// collapsed; a missing side stays absent instead of becoming zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedBalance {
    pub branch_id: String,
    pub provider_slug: String,
    pub environment: String,
    pub source_account_id: String,
    pub currency: String,
    pub available_minor: Option<i64>,
    pub booked_minor: Option<i64>,
    pub as_of: Option<String>,
}

/// Previous evidence retained when a provider modifies a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionEvidence {
    pub import_run_id: String,
    pub revision: u64,
    pub status: FeedStatus,
    pub amount_minor: i64,
    pub booking_date: String,
    pub source_reference: Option<String>,
}

/// Persisted transaction with provenance and correction state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFeedTransaction {
    pub key: SourceKey,
    pub transaction: FeedTransaction,
    pub first_import_run: String,
    pub last_import_run: String,
    pub allocation_linked: bool,
    pub correction_review_required: bool,
    pub history: Vec<RevisionEvidence>,
}

/// Row that cannot be safely identified by the provider. It is quarantined
/// for review and never merged by amount/date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedRow {
    pub import_run_id: String,
    pub reason: String,
    pub branch_id: String,
    pub provider_slug: String,
    pub environment: String,
    pub source_account_id: String,
    pub amount_minor: i64,
    pub currency: String,
    pub booking_date: String,
}

/// Last successfully committed cursor for one connection/account feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportCheckpoint {
    pub connection_id: String,
    pub cursor: Option<String>,
    pub last_success_run: Option<String>,
    pub window_end: Option<String>,
}

/// Authoritative in-memory read model used for verification and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedLedger {
    pub checkpoint: ImportCheckpoint,
    pub transactions: Vec<StoredFeedTransaction>,
    pub committed_runs: Vec<String>,
    pub quarantine: Vec<QuarantinedRow>,
    pub balances: Vec<FeedBalance>,
    pub processed_events: BTreeSet<String>,
}

impl FeedLedger {
    pub fn new(connection_id: &str) -> Self {
        Self {
            checkpoint: ImportCheckpoint {
                connection_id: connection_id.to_string(),
                cursor: None,
                last_success_run: None,
                window_end: None,
            },
            transactions: Vec::new(),
            committed_runs: Vec::new(),
            quarantine: Vec::new(),
            balances: Vec::new(),
            processed_events: BTreeSet::new(),
        }
    }

    pub fn find(&self, key: &SourceKey) -> Option<&StoredFeedTransaction> {
        self.transactions.iter().find(|stored| stored.key == *key)
    }

    pub fn balance(&self, branch_id: &str, provider: &str, environment: &str, account_id: &str)
        -> Option<&FeedBalance>
    {
        let environment = normalized_environment(environment);
        self.balances.iter().find(|balance| {
            balance.branch_id == branch_id
                && balance.provider_slug.eq_ignore_ascii_case(provider)
                && balance.environment == environment
                && balance.source_account_id == account_id
        })
    }

    /// Mark an existing transaction as linked to a confirmed billing receipt
    /// so later provider corrections raise a reviewable discrepancy.
    pub fn mark_allocation_linked(&mut self, key: &SourceKey) -> bool {
        if let Some(stored) = self
            .transactions
            .iter_mut()
            .find(|stored| stored.key == *key)
        {
            stored.allocation_linked = true;
            true
        } else {
            false
        }
    }

    /// Posted positive credits eligible for receipt review. Pending, reversed,
    /// removed, non-positive, currency/branch mismatched and correction-flagged
    /// rows are never offered as new receipts.
    pub fn eligible_receipt_credits(
        &self,
        branch_id: &str,
        currency: &str,
    ) -> Vec<&StoredFeedTransaction> {
        self.transactions
            .iter()
            .filter(|stored| {
                stored.key.branch_id == branch_id
                    && stored.key.currency.eq_ignore_ascii_case(currency)
                    && stored.transaction.status == FeedStatus::Posted
                    && stored.transaction.amount_minor > 0
                    && !stored.correction_review_required
                    && !is_non_receipt_provider_movement(&stored.transaction)
            })
            .collect()
    }
}

/// Provider-specific non-customer movements that may still be positive or
/// paired with fees. Wise internal conversions/cross-balance transfers and
/// fee lines retain their evidence in the ledger but must never be offered as
/// customer receipt credits.
pub fn is_non_receipt_provider_movement(transaction: &FeedTransaction) -> bool {
    if !transaction.provider_slug.eq_ignore_ascii_case("wise") {
        return false;
    }
    transaction
        .source_reference
        .as_deref()
        .map(|reference| {
            reference.starts_with("wise:conversion:")
                || reference.starts_with("wise:cross-balance:")
                || reference.starts_with("wise:fee:")
        })
        .unwrap_or(false)
}
