//! Pure bank-feed ingestion state machine (#4387, #4388, #4391, #4392,
//! #4393).
//!
//! Provider pages are staged and committed atomically against one immutable
//! source key per authorized account + external transaction id. The module is
//! standard-library only so the offline Rust `botcheck` harness can execute
//! the import, retry, correction and lifecycle scenarios without a database.

use std::collections::BTreeSet;
use std::fmt;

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

    fn lifecycle_rank(self) -> u8 {
        match self {
            Self::Pending => 0,
            Self::Posted => 1,
            Self::Removed => 2,
            Self::Reversed => 2,
        }
    }
}

/// One normalized provider transaction. Amounts are signed minor units of the
/// original currency; positive means money received into the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedTransaction {
    pub branch_id: String,
    pub provider_slug: String,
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
            source_account_id: transaction.source_account_id.trim().to_string(),
            currency: transaction.currency.trim().to_ascii_uppercase(),
            external_transaction_id: external.to_string(),
        })
    }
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
}

/// Authoritative in-memory read model used for verification and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedLedger {
    pub checkpoint: ImportCheckpoint,
    pub transactions: Vec<StoredFeedTransaction>,
    pub committed_runs: Vec<String>,
    pub quarantine: Vec<QuarantinedRow>,
}

impl FeedLedger {
    pub fn new(connection_id: &str) -> Self {
        Self {
            checkpoint: ImportCheckpoint {
                connection_id: connection_id.to_string(),
                cursor: None,
                last_success_run: None,
            },
            transactions: Vec::new(),
            committed_runs: Vec::new(),
            quarantine: Vec::new(),
        }
    }

    pub fn find(&self, key: &SourceKey) -> Option<&StoredFeedTransaction> {
        self.transactions.iter().find(|stored| stored.key == *key)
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

    /// Posted positive credits available for invoice review. Pending,
    /// reversed, removed, non-positive and correction-flagged rows are never
    /// offered as new receipts.
    pub fn eligible_receipt_credits(&self, branch_id: &str, currency: &str) -> Vec<&StoredFeedTransaction> {
        self.transactions
            .iter()
            .filter(|stored| {
                stored.key.branch_id == branch_id
                    && stored.key.currency.eq_ignore_ascii_case(currency)
                    && stored.transaction.status == FeedStatus::Posted
                    && stored.transaction.amount_minor > 0
                    && !stored.correction_review_required
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    ConsentRevoked,
    ConnectionMismatch,
    NoPagesStaged,
    InvalidPage(String),
}

impl fmt::Display for FeedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConsentRevoked => formatter.write_str("banking consent is no longer active"),
            Self::ConnectionMismatch => formatter.write_str("import belongs to another connection"),
            Self::NoPagesStaged => formatter.write_str("no transaction pages were staged"),
            Self::InvalidPage(reason) => write!(formatter, "invalid provider page: {reason}"),
        }
    }
}

impl std::error::Error for FeedError {}

/// Per-run counts shown on the connection detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub run_id: String,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub committed_cursor: Option<String>,
    pub committed: bool,
    pub correction_reviews: usize,
}

/// Pages buffered for one provider refresh. Nothing touches the ledger or the
/// checkpoint until [`StagedImport::commit`] succeeds with active consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedImport {
    pub run_id: String,
    pub connection_id: String,
    base_cursor: Option<String>,
    next_cursor: Option<String>,
    pages_staged: usize,
    rows: Vec<FeedTransaction>,
}

impl StagedImport {
    pub fn begin(run_id: &str, connection_id: &str, base_cursor: Option<String>) -> Self {
        Self {
            run_id: run_id.to_string(),
            connection_id: connection_id.to_string(),
            base_cursor,
            next_cursor: None,
            pages_staged: 0,
            rows: Vec::new(),
        }
    }

    pub fn stage_page(&mut self, next_cursor: Option<String>, rows: Vec<FeedTransaction>) {
        self.rows.extend(rows);
        if next_cursor.is_some() {
            self.next_cursor = next_cursor;
        }
        self.pages_staged += 1;
    }

    pub fn staged_rows(&self) -> usize {
        self.rows.len()
    }

    /// Commits all staged pages in one step. On consent loss, invalid input
    /// or any error the original ledger and checkpoint stay untouched.
    pub fn commit(self, ledger: &mut FeedLedger, consent_active: bool) -> Result<ImportSummary, FeedError> {
        if !consent_active {
            return Err(FeedError::ConsentRevoked);
        }
        if ledger.checkpoint.connection_id != self.connection_id {
            return Err(FeedError::ConnectionMismatch);
        }
        if self.pages_staged == 0 {
            return Err(FeedError::NoPagesStaged);
        }
        if ledger.committed_runs.iter().any(|run| *run == self.run_id) {
            return Ok(ImportSummary {
                run_id: self.run_id,
                added: 0,
                updated: 0,
                skipped: self.rows.len(),
                failed: 0,
                committed_cursor: ledger.checkpoint.cursor.clone(),
                committed: true,
                correction_reviews: 0,
            });
        }

        let mut staged = ledger.clone();
        let mut summary = ImportSummary {
            run_id: self.run_id.clone(),
            added: 0,
            updated: 0,
            skipped: 0,
            failed: 0,
            committed_cursor: None,
            committed: false,
            correction_reviews: 0,
        };
        let mut seen_in_run: BTreeSet<SourceKey> = BTreeSet::new();

        for transaction in self.rows {
            if transaction.currency.trim().is_empty() || transaction.booking_date.trim().is_empty() {
                return Err(FeedError::InvalidPage(
                    "currency and booking date are required".to_string(),
                ));
            }
            let normalized = normalize_transaction(transaction);
            let Some(key) = SourceKey::from_transaction(&normalized) else {
                staged.quarantine.push(QuarantinedRow {
                    import_run_id: self.run_id.clone(),
                    reason: "missing external transaction identifier".to_string(),
                    branch_id: normalized.branch_id.clone(),
                    source_account_id: normalized.source_account_id.clone(),
                    amount_minor: normalized.amount_minor,
                    currency: normalized.currency.clone(),
                    booking_date: normalized.booking_date.clone(),
                });
                summary.failed += 1;
                continue;
            };
            if !seen_in_run.insert(key.clone()) {
                summary.skipped += 1;
                continue;
            }
            match apply_one(&mut staged, &self.run_id, key, normalized) {
                ApplyResult::Added => summary.added += 1,
                ApplyResult::Updated { correction } => {
                    summary.updated += 1;
                    if correction {
                        summary.correction_reviews += 1;
                    }
                }
                ApplyResult::Skipped => summary.skipped += 1,
            }
        }

        staged.checkpoint.cursor = self
            .next_cursor
            .or(self.base_cursor)
            .or(staged.checkpoint.cursor);
        staged.checkpoint.last_success_run = Some(self.run_id.clone());
        staged.committed_runs.push(self.run_id);
        summary.committed_cursor = staged.checkpoint.cursor.clone();
        summary.committed = true;
        *ledger = staged;
        Ok(summary)
    }
}

/// Convenience one-page import built on the same staged commit path.
pub fn import_page(
    ledger: &mut FeedLedger,
    run_id: &str,
    cursor: Option<String>,
    rows: Vec<FeedTransaction>,
    consent_active: bool,
) -> Result<ImportSummary, FeedError> {
    let mut staged = StagedImport::begin(run_id, &ledger.checkpoint.connection_id, None);
    staged.stage_page(cursor, rows);
    staged.commit(ledger, consent_active)
}

fn normalize_transaction(mut transaction: FeedTransaction) -> FeedTransaction {
    transaction.branch_id = transaction.branch_id.trim().to_string();
    transaction.provider_slug = transaction.provider_slug.trim().to_ascii_lowercase();
    transaction.source_account_id = transaction.source_account_id.trim().to_string();
    transaction.currency = transaction.currency.trim().to_ascii_uppercase();
    transaction.booking_date = transaction.booking_date.trim().to_string();
    transaction.external_id = transaction
        .external_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    transaction
}

enum ApplyResult {
    Added,
    Updated { correction: bool },
    Skipped,
}

fn apply_one(
    ledger: &mut FeedLedger,
    run_id: &str,
    key: SourceKey,
    incoming: FeedTransaction,
) -> ApplyResult {
    let Some(index) = ledger.transactions.iter().position(|stored| stored.key == key) else {
        ledger.transactions.push(StoredFeedTransaction {
            key,
            transaction: incoming,
            first_import_run: run_id.to_string(),
            last_import_run: run_id.to_string(),
            allocation_linked: false,
            correction_review_required: false,
            history: Vec::new(),
        });
        return ApplyResult::Added;
    };

    let existing = &ledger.transactions[index];
    let current = &existing.transaction;
    if current == &incoming {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }

    // Never regress a posted entry back to pending or apply an older revision.
    if incoming.revision < current.revision {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }
    if current.status == FeedStatus::Posted && incoming.status == FeedStatus::Pending {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }
    if incoming.status.lifecycle_rank() < current.status.lifecycle_rank()
        && incoming.revision == current.revision
    {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }

    let previous_evidence = RevisionEvidence {
        import_run_id: existing.last_import_run.clone(),
        revision: current.revision,
        status: current.status,
        amount_minor: current.amount_minor,
        booking_date: current.booking_date.clone(),
        source_reference: current.source_reference.clone(),
    };
    let confirmed_credit = current.status == FeedStatus::Posted && current.amount_minor > 0;
    let correction = existing.allocation_linked && confirmed_credit;

    let stored = &mut ledger.transactions[index];
    stored.history.push(previous_evidence);
    stored.transaction = incoming;
    stored.last_import_run = run_id.to_string();
    if correction {
        stored.correction_review_required = true;
    }
    ApplyResult::Updated { correction }
}
